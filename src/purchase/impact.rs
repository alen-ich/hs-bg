//! Immediate board changes. Do not price a future trigger as present stats.
use super::{
    BOARD_CAPACITY, BoardFit, Focus, RecruitCard, RecruitSnapshot, hand_summon, sale_candidate,
};

use crate::strength::{power, stats};

pub(super) fn gain(old: &RecruitCard, new: &RecruitCard) -> Option<f64> {
    let before = power(old)?;
    let delta = power(new)? - before;
    // Require a material improvement, not a lateral stat reshuffle.
    (delta >= 1.5_f64.max(before * 0.15)).then_some(delta)
}

pub(super) fn replacement<'a>(
    s: &'a RecruitSnapshot,
    target: &RecruitCard,
    focus: &Focus,
) -> Option<(&'a RecruitCard, f64)> {
    if hand_summon(target, s).is_some() || BoardFit::new(target, s).can_play_on_full_board() {
        return None;
    }
    let sell = super::sale::for_target(s, target, focus, 0, true)?;
    let lost = crate::strength::lost_growth(&s.board, sell, Some(target));
    Some((sell, gain(sell, target)? - f64::from(lost)))
}

pub(crate) fn change(old: &RecruitCard, new: &RecruitCard) -> Option<String> {
    let (a, h) = stats(old)?;
    let (b, k) = stats(new)?;
    let mut text = format!("{a}/{h} → {b}/{k}  ({:+}/{:+})", b - a, k - h);
    for (active, label) in [
        (new.combat.divine_shield, tr!("щит", "shield")),
        (new.combat.reborn, tr!("перерождение", "Reborn")),
        (new.combat.venomous, tr!("яд", "Venomous")),
        (new.combat.taunt, tr!("провокация", "Taunt")),
    ] {
        if active {
            text.push_str(" · ");
            text.push_str(label);
        }
    }
    Some(text)
}

pub(crate) fn preview(s: &RecruitSnapshot, c: &RecruitCard, focus: &Focus) -> Option<String> {
    let (a, h) = stats(c)?;
    let fit = BoardFit::new(c, s);
    if fit.copies_on_board + fit.copies_in_hand >= 2 {
        return Some(
            tr!(
                "Триплет · характеристики после объединения неизвестны",
                "Triple · combined stats unknown"
            )
            .into(),
        );
    }
    if hand_summon(c, s).is_some() {
        return Some(
            tr!(
                "Эффект из руки · не требует розыгрыша",
                "Hand effect · no need to play"
            )
            .into(),
        );
    }
    if fit.magnetic_target {
        return Some(tf!(
            "Магнетизм · +{a}/+{h} без продажи",
            "Magnetic · +{a}/+{h} without selling"
        ));
    }
    if s.board.len() < BOARD_CAPACITY {
        return Some(tf!(
            "Свободное место · +{a}/+{h} при розыгрыше",
            "Open slot · +{a}/+{h} on play"
        ));
    }
    if let Some((sell, _)) = replacement(s, c, focus) {
        return Some(tf!(
            "Замена №{} · {}",
            "Replace #{} · {}",
            sell.slot,
            change(sell, c)?
        ));
    }
    let Some(sell) = sale_candidate(s, c, focus) else {
        return Some(tr!("Нет безопасной замены на столе", "No safe swap on board").into());
    };
    Some(tf!(
        "Нет явного усиления вместо №{} · {}",
        "No clear upgrade over #{} · {}",
        sell.slot,
        change(sell, c)?
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::purchase::{PurchaseHint, offer_fit, recommend_action};

    fn card(id: u32, a: i32, h: i32) -> RecruitCard {
        RecruitCard {
            card_id: Some(format!("C{id}")),
            entity_id: id,
            slot: id,
            triple_id: Some(id),
            tavern_tier: Some(2),
            attack: Some(a),
            health: Some(h),
            ..Default::default()
        }
    }
    fn full() -> RecruitSnapshot {
        let mut s = super::super::tests::snapshot();
        s.upgrade = None;
        s.gold = Some(4);
        s.board = (1..=7).map(|id| card(id, 35, 29)).collect();
        s.actions.sell = (1..=7).collect();
        s.shop = vec![RecruitCard {
            slot: 1,
            buy_cost: Some(3),
            ..card(11, 6, 7)
        }];
        s
    }
    #[test]
    fn full_board_ignores_weak_tribe_offers_and_uses_real_sale_delta() {
        let mut s = full();
        let focus = Focus::default();
        for c in s.board.iter_mut().take(2).chain(s.shop.iter_mut()) {
            c.race = Some("DRAGON".into());
        }
        assert_eq!(offer_fit(&s.shop[0], &s, None, &focus), None);
        assert!(matches!(
            recommend_action(&s, None, None, &focus),
            PurchaseHint::Roll { .. }
        ));
        s.board[2] = card(3, 3, 2);
        assert!(matches!(recommend_action(&s,None,None,&focus),
            PurchaseHint::SellFor{sell,target,left:2,..} if sell.slot==3 && target.slot==1));
        assert_eq!(
            preview(&s, &s.shop[0], &focus).unwrap(),
            "Замена №3 · 3/2 → 6/7  (+3/+5)"
        );
        s.actions.sell.retain(|id| *id != 3);
        assert!(replacement(&s, &s.shop[0], &focus).is_none());
    }
    #[test]
    fn compares_every_offer_before_ranking_and_keeps_pairs_without_selling() {
        let mut s = full();
        s.board[0] = card(1, 4, 4);
        s.shop[0].attack = Some(2);
        s.shop[0].health = Some(2);
        s.hand_triples.push(11);
        let f = Focus::default();
        assert!(matches!(
            recommend_action(&s, None, None, &f),
            PurchaseHint::Buy {
                needs_slot: true,
                ..
            }
        ));
        s.shop.push(RecruitCard {
            slot: 2,
            buy_cost: Some(3),
            ..card(12, 7, 7)
        });
        assert!(
            matches!(recommend_action(&s,None,None,&f),PurchaseHint::SellFor{target,..} if target.slot==2)
        );
        s.shop[1].health = None;
        assert!(matches!(
            recommend_action(&s, None, None, &f),
            PurchaseHint::Buy {
                needs_slot: true,
                ..
            }
        ));
    }
    #[test]
    fn do_not_sell_for_magnet_or_triple_in_hand() {
        let mut s = full();
        s.board[0] = card(1, 1, 1);
        s.board[1].race = Some("MECHANICAL".into());
        s.shop[0].combat.magnetic = true;
        let f = Focus::default();
        assert!(replacement(&s, &s.shop[0], &f).is_none());
        assert!(preview(&s, &s.shop[0], &f).unwrap().contains("без продажи"));
        s.shop[0].combat.magnetic = false;
        s.hand_triples = vec![11, 11];
        assert!(matches!(
            recommend_action(&s, None, None, &f),
            PurchaseHint::Buy {
                needs_slot: false,
                ..
            }
        ));
    }
    #[test]
    fn same_stats_need_a_real_edge_and_missing_stats_are_not_zero() {
        let c = card(1, 4, 4);
        let mut other = card(2, 4, 4);
        assert!(gain(&c, &other).is_none());
        other.combat.divine_shield = true;
        assert!(gain(&c, &other).is_some());
        assert!(change(&c, &other).unwrap().contains("щит"));
        other.health = None;
        assert!(gain(&c, &other).is_none());
        assert!(crate::strength::total(&[c, other]).is_none());
    }
}
