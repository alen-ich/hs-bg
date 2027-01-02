use crate::recruit::RecruitCard;
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Copy)]
pub(crate) struct Delta {
    pub(crate) avg: f64,
    pub(crate) impact: f64,
    pub(crate) games: u32,
    comparison_games: u32,
}

impl Delta {
    pub(crate) fn new(avg: f64, impact: f64, games: u32, comparison_games: u32) -> Self {
        Self {
            avg,
            impact,
            games,
            comparison_games,
        }
    }

    pub(crate) fn weight(self) -> f64 {
        let sample = f64::from(self.games.min(self.comparison_games));
        // Aggregate impact is an observational signal. Keep it weaker than a triple.
        (self.impact * 4.0).clamp(-1.25, 1.25) * sample / (sample + 500.0)
    }
}

#[derive(Clone, Copy)]
pub(crate) enum MinionSignal {
    Community(Delta),
    External(Delta),
    Both(Delta, Delta),
}

impl MinionSignal {
    pub(crate) fn label(self) -> String {
        let avg = match self {
            Self::Community(d) | Self::External(d) => d.avg,
            Self::Both(a, b) => (a.avg + b.avg) / 2.,
        };
        crate::i18n::average_place(avg)
    }
    pub(crate) fn weight(self) -> f64 {
        match self {
            Self::Community(d) | Self::External(d) => d.weight(),
            Self::Both(tc, mc) => (tc.weight() + mc.weight()) / 2.,
        }
    }
}

pub(crate) type ByTurn = HashMap<String, (u8, HashMap<u32, Delta>)>;

#[derive(Default, Clone)]
pub(crate) struct MinionMeta {
    pub(crate) by_card: HashMap<String, (u8, Delta)>,
    pub(crate) manacost: Option<Arc<ByTurn>>,
}
impl MinionMeta {
    pub(crate) fn signal(&self, card: &RecruitCard, turn: u32) -> Option<MinionSignal> {
        let id = card.card_id.as_deref()?;
        let matches = |tier: u8| card.tavern_tier.is_none_or(|t| t == tier);
        let tc = self
            .by_card
            .get(id)
            .filter(|(tier, _)| matches(*tier))
            .map(|(_, d)| *d);
        let mc = self.manacost.as_ref().and_then(|rows| {
            let (tier, turns) = rows.get(id)?;
            turns.get(&turn).copied().filter(|_| matches(*tier))
        });
        match (tc, mc) {
            (Some(a), Some(b)) => Some(MinionSignal::Both(a, b)),
            (Some(d), None) => Some(MinionSignal::Community(d)),
            (None, Some(d)) => Some(MinionSignal::External(d)),
            _ => None,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        purchase::{PurchaseHint, recommend},
        recruit::RecruitSnapshot,
    };

    #[test]
    fn meta_breaks_a_local_tie_without_overriding_gold_or_a_triple() {
        let meta = MinionMeta {
            by_card: HashMap::from([("META".into(), (2, Delta::new(3.5, 1., 500, 500)))]),
            ..Default::default()
        };
        let offer = |id: &str, slot| RecruitCard {
            card_id: Some(id.into()),
            slot,
            tavern_tier: Some(2),
            attack: Some(2),
            health: Some(2),
            buy_cost: Some(3),
            ..RecruitCard::default()
        };
        let mut snapshot = RecruitSnapshot {
            turn: 3,
            tier: Some(2),
            gold: Some(3),
            effective_health: None,
            upgrade: None,
            roll_cost: None,
            hero_power: None,
            board: vec![],
            shop: vec![offer("BASE", 1), offer("META", 2), offer("THIN", 3)],
            excavation_ready: false,
            actions: Default::default(),
            hand_triples: vec![],
        };
        assert!(meta.signal(&snapshot.shop[2], snapshot.turn).is_none());
        assert!(
            matches!(recommend(&snapshot, None), PurchaseHint::Buy { card, .. } if card.slot == 1)
        );
        assert!(
            matches!(recommend(&snapshot, Some(&meta)), PurchaseHint::Buy { card, meta_signal: Some(_), .. } if card.slot == 2)
        );

        snapshot.shop[1].tavern_tier = Some(3);
        assert!(meta.signal(&snapshot.shop[1], snapshot.turn).is_none());
        snapshot.shop[1].tavern_tier = Some(2);
        snapshot.shop[1].buy_cost = Some(4);
        assert!(
            matches!(recommend(&snapshot, Some(&meta)), PurchaseHint::Buy { card, .. } if card.slot != 2)
        );

        snapshot.shop[1].buy_cost = Some(3);
        snapshot.shop[0].triple_id = Some(500);
        snapshot.hand_triples = vec![500, 500];
        assert!(
            matches!(recommend(&snapshot, Some(&meta)), PurchaseHint::Buy { card, reason, .. } if card.slot == 1 && reason.contains("triple"))
        );
    }
}
