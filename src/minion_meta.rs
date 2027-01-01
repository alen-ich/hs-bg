use crate::recruit::RecruitCard;
use std::collections::HashMap;
#[derive(Clone, Copy)]
pub(crate) struct MinionSignal {
    pub(crate) impact: f64,
    pub(crate) games: u32,
    comparison_games: u32,
}

impl MinionSignal {
    pub(crate) fn community(impact: f64, games: u32, comparison_games: u32) -> Self {
        Self {
            impact,
            games,
            comparison_games,
        }
    }

    pub(crate) fn label(self) -> String {
        let source = "TavernCompass Δ";
        format!("{source} {:+.2} · n={}", self.impact, self.games)
    }

    pub(crate) fn weight(self) -> f64 {
        let sample = f64::from(self.games.min(self.comparison_games));
        // Aggregate impact is an observational signal. Keep it weaker than a triple.
        (self.impact * 4.0).clamp(-1.25, 1.25) * sample / (sample + 500.0)
    }
}

pub(crate) struct MinionMeta {
    pub(crate) through: time::Date,
    pub(crate) by_card: HashMap<String, (u8, MinionSignal)>,
}
impl MinionMeta {
    pub(crate) fn source_label(&self) -> String {
        format!("TavernCompass · {}", self.through)
    }
    pub(crate) fn signal(&self, card: &RecruitCard) -> Option<MinionSignal> {
        let (tier, signal) = self.by_card.get(card.card_id.as_deref()?)?;
        card.tavern_tier
            .is_none_or(|t| t == *tier)
            .then_some(*signal)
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
            through: time::OffsetDateTime::UNIX_EPOCH.date(),
            by_card: HashMap::from([("META".into(), (2, MinionSignal::community(1., 500, 500)))]),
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
        assert!(meta.signal(&snapshot.shop[2]).is_none());
        assert!(
            matches!(recommend(&snapshot, None), PurchaseHint::Buy { card, .. } if card.slot == 1)
        );
        assert!(
            matches!(recommend(&snapshot, Some(&meta)), PurchaseHint::Buy { card, meta_signal: Some(_), .. } if card.slot == 2)
        );

        snapshot.shop[1].tavern_tier = Some(3);
        assert!(meta.signal(&snapshot.shop[1]).is_none());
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
