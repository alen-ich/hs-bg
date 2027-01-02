//! A short power is an opportunity to fund, never an executable button.
use super::{
    BOARD_CAPACITY, BoardFit, Focus, PurchaseHint, RecruitCard, RecruitSnapshot, Role, Wallet, sale,
};
use crate::{recruit::PowerTargets, strength};

pub(super) const EMBRACE_YOUR_RAGE: &str = "TB_BaconShop_HP_103";
pub(super) const BLOODBOUND: &str = "BG20_HERO_103p";
#[cfg(test)]
use super::sale::SELLEMENTAL;

pub(super) fn hand_fits(id: &str, hand_size: usize) -> bool {
    let slots = if id == BLOODBOUND { 2 } else { 1 };
    hand_size <= 10 - slots
}

// Spend spare gold on a known pair of Gems even without hero usage statistics.
pub(super) fn bloodbound(s: &RecruitSnapshot) -> Option<PurchaseHint<'_>> {
    let p = s.hero_power.as_ref()?;
    if p.card_id != BLOODBOUND || s.gold? >= super::minion_price(s) || s.actions.power_uses >= 2 {
        return None;
    }
    let cost = super::power_cost(s, None)?;
    if cost != 1 {
        return None;
    }
    Some(PurchaseHint::HeroPower {
        name: &p.name,
        cost,
        gold_left: s.gold? - cost,
        reason: tr!("Получи 2 самоцвета крови", "Get 2 Blood Gems").into(),
    })
}

pub(super) fn activation<'a>(
    s: &'a RecruitSnapshot,
    hint: &PurchaseHint<'_>,
    focus: &Focus,
) -> Option<PurchaseHint<'a>> {
    let p = s.hero_power.as_ref()?;
    let cost = super::power_cost(s, None)?;
    let gold = s.gold?;
    let summon = p.card_id == EMBRACE_YOUR_RAGE;
    if cost <= 0 || !(s.actions.power_funded_by_sale || summon && gold == cost) {
        return None;
    }
    match hint {
        PurchaseHint::NoAffordableMinion | PurchaseHint::BoardFull | PurchaseHint::Roll { .. } => {}
        PurchaseHint::Buy { card, .. } if s.actions.power_funded_by_sale => {
            let fit = BoardFit::new(card, s);
            if fit.copies_on_board + fit.copies_in_hand >= 2 || focus.role(card) >= Role::Core {
                return None;
            }
        }
        _ => return None,
    }
    Some(PurchaseHint::HeroPower {
        name: &p.name,
        cost,
        gold_left: gold - cost,
        reason: if summon {
            tr!(
                "Оставь место на столе для призыва в начале боя",
                "Leave room for a start-of-combat summon"
            )
        } else {
            tr!(
                "После продажи хватает золота на силу героя",
                "Enough gold for Hero Power after sale"
            )
        }
        .into(),
    })
}

pub(super) fn sell_for_power<'a>(
    s: &'a RecruitSnapshot,
    focus: &Focus,
) -> Option<PurchaseHint<'a>> {
    funding(s, focus, None)
}

pub(super) fn funds_alone(s: &RecruitSnapshot, focus: &Focus, c: &RecruitCard) -> bool {
    funding(s, focus, Some(c.entity_id)).is_some()
}

fn funding<'a>(
    s: &'a RecruitSnapshot,
    focus: &Focus,
    only: Option<u32>,
) -> Option<PurchaseHint<'a>> {
    let power = s.actions.short_power.as_ref()?;
    let cost = power.cost?;
    let gold = s.gold?;
    if s.hero_power.is_some()
        || power.card_id.is_empty()
        || gold < 0
        || cost <= gold
        || !hand_fits(&power.card_id, s.actions.hand_size)
        || s.roll_cost == Some(0)
        || Wallet::from_hand(s).payment(cost - gold).is_some()
    {
        return None;
    }
    let summon = power.card_id == EMBRACE_YOUR_RAGE;
    let sales: Vec<_> = s
        .board
        .iter()
        .filter(|c| only.is_none_or(|id| id == c.entity_id))
        .filter_map(|c| sale::assess(s, c, focus).ok())
        .collect();
    let total = strength::total(&s.board);
    // Prefer a single sale. Sell right to left so the second slot stays stable.
    let mut best = None;
    for (i, first) in sales.iter().enumerate() {
        for second in std::iter::once(None).chain(sales[..i].iter().map(Some)) {
            let Some(after) = gold
                .checked_add(first.gold)
                .and_then(|a| a.checked_add(second.map_or(0, |b| b.gold)))
            else {
                continue;
            };
            if after < cost {
                continue;
            }
            let count = 1 + usize::from(second.is_some());
            let remaining = s.board.len() - count;
            let tokens = usize::from(first.token.is_some())
                + usize::from(second.is_some_and(|b| b.token.is_some()));
            if !hand_fits(&power.card_id, s.actions.hand_size + tokens)
                || remaining + tokens + usize::from(summon) > BOARD_CAPACITY
            {
                continue;
            }
            match &s.actions.power_targets {
                PowerTargets::Required(targets) => {
                    if !s.board.iter().chain(&s.shop).any(|c| {
                        targets.contains(&c.entity_id)
                            && c.entity_id != first.card.entity_id
                            && second.is_none_or(|b| c.entity_id != b.card.entity_id)
                    }) {
                        continue;
                    }
                }
                PowerTargets::Unknown if remaining == 0 && !summon => continue,
                _ => {}
            }
            let loss = first.loss + second.map_or(0.0, |b| b.loss);
            // A returning token keeps its slot. For other sales cap the
            // cost in visible strength, more tightly for a two-sale plan.
            let leaves_summon = count == 1
                && !s.actions.threatened
                && power.card_id == "BG32_HERO_001p"
                && s.turn <= 3
                && sale::token(first.card).is_some_and(|t| t.on_board(&s.board));
            if !leaves_summon && (tokens == 0 || count > 1 || (loss > 0. && s.actions.threatened)) {
                let limit = if count == 2 || s.actions.threatened {
                    0.12
                } else {
                    0.20
                };
                if remaining < 2 || total.is_none_or(|t| loss > t * limit) {
                    continue;
                }
            }
            let (sell, other) = match second {
                Some(b) if b.card.slot > first.card.slot => (b.card, Some(first.card)),
                _ => (first.card, second.map(|b| b.card)),
            };
            let price = first.cost(focus) + second.map_or(0., |v| v.cost(focus));
            let key = (count, price, loss, tokens == 0, sell.slot);
            if best.as_ref().is_none_or(|(k, _)| key < *k) {
                best = Some((
                    key,
                    PurchaseHint::SellForPower {
                        sell,
                        second: other,
                        name: &power.name,
                        cost,
                        left: after - cost,
                    },
                ));
            }
        }
    }
    best.map(|(_, hint)| hint)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        purchase::{balance, recommend_action},
        recruit::HeroPowerAction,
    };

    fn card(slot: u32, n: i32) -> RecruitCard {
        RecruitCard {
            slot,
            entity_id: slot,
            triple_id: Some(100 + slot),
            card_id: Some(format!("BODY_{slot}")),
            tavern_tier: Some(1),
            attack: Some(n),
            health: Some(n),
            ..Default::default()
        }
    }
    fn state(id: &str, cost: i32) -> RecruitSnapshot {
        let mut s = super::super::tests::snapshot();
        s.shop.clear();
        s.gold = Some(cost - 1);
        s.board = vec![card(1, 20), card(2, 1), card(3, 10), card(4, 2)];
        s.actions.sell = vec![1, 2, 3, 4];
        s.actions.short_power = Some(HeroPowerAction {
            name: "Ability".into(),
            card_id: id.into(),
            cost: Some(cost),
        });
        s
    }

    #[test]
    fn any_paid_power_uses_live_cost_and_waits_for_acceptance() {
        for (id, cost) in [
            ("TB_BaconShop_HP_053", 1),
            ("TB_BaconShop_HP_072", 2),
            ("SWAPPED", 3),
            ("FUTURE_POWER", 4),
        ] {
            let mut s = state(id, cost);
            let f = Focus::default();
            assert!(matches!(recommend_action(&s,None,None,&f),
                PurchaseHint::SellForPower{sell, second:None, cost:price, left:0,..} if sell.slot == 2 && price == cost));
            let power = s.actions.short_power.take();
            s.gold = Some(cost);
            s.board.remove(1);
            s.actions.power_funded_by_sale = true;
            assert!(!matches!(
                recommend_action(&s, None, None, &f),
                PurchaseHint::HeroPower { .. }
            ));
            s.hero_power = power;
            assert!(
                matches!(recommend_action(&s,None,None,&f),PurchaseHint::HeroPower{cost:price,gold_left:0,..} if price == cost)
            );
        }
    }

    #[test]
    fn offers_a_sale_as_an_alternative_to_an_ordinary_purchase() {
        let mut s = state("PAID", 4);
        let f = Focus::default();
        s.shop.push(RecruitCard {
            buy_cost: Some(3),
            ..card(8, 9)
        });
        let first = recommend_action(&s, None, None, &f);
        assert!(matches!(first, PurchaseHint::Buy { .. }));
        assert!(matches!(
            crate::purchase::alternative(&s, None, None, &f, &first),
            Some(PurchaseHint::SellForPower { cost: 4, .. })
        ));
        s.board.remove(1);
        s.actions.power_funded_by_sale = true;
        s.hero_power = s.actions.short_power.take();
        s.gold = Some(4);
        assert!(matches!(
            recommend_action(&s, None, None, &f),
            PurchaseHint::HeroPower { cost: 4, .. }
        ));
    }

    #[test]
    fn keeps_the_last_target_and_skips_expired_ones() {
        let mut s = state("TARGETED", 1);
        let f = Focus::default();
        s.actions.power_targets = PowerTargets::Required(vec![2]);
        assert!(
            matches!(sell_for_power(&s,&f),Some(PurchaseHint::SellForPower{sell,..}) if sell.slot == 4)
        );
        s.actions.sell = vec![2];
        assert!(sell_for_power(&s, &f).is_none());
        s.actions.power_targets = PowerTargets::Required(vec![90]);
        assert!(sell_for_power(&s, &f).is_none());
        s.shop.push(card(90, 1));
        assert!(sell_for_power(&s, &f).is_some());
    }

    #[test]
    fn two_small_sales_only_if_necessary_and_cheap() {
        let mut s = state("PAID", 2);
        s.gold = Some(0);
        let f = Focus::default();
        let hint = recommend_action(&s, None, None, &f);
        assert!(
            matches!(hint,PurchaseHint::SellForPower{sell,second:Some(b),left:0,..} if sell.slot==4 && b.slot==2)
        );
        assert_eq!(balance(&hint, &[]), Some(0));
        s.actions.power_targets = PowerTargets::Required(vec![4, 2]);
        assert!(sell_for_power(&s, &f).is_none());
        s.actions.power_targets = PowerTargets::Untargeted;
        s.board[0] = card(1, 6);
        assert!(sell_for_power(&s, &f).is_none());
        s.board[1].sell_value = Some(5);
        let one = sell_for_power(&s, &f).unwrap();
        assert!(matches!(
            one,
            PurchaseHint::SellForPower {
                second: None,
                left: 3,
                ..
            }
        ));
        assert_eq!(balance(&one, &[]), Some(3));
        s.board[1].sell_value = Some(0);
        assert!(sell_for_power(&s, &f).is_none());
    }

    #[test]
    fn skips_valuable_bodies_and_unnecessary_sales() {
        let mut s = state("PAID", 2);
        s.actions.sell = vec![2];
        for variant in 0..13 {
            let mut x = s.clone();
            let mut f = Focus::default();
            let c = &mut x.board[1];
            match variant {
                0 => f.consider_sale(c, true, Some("")),
                1 => f.consider_sale(c, false, None),
                2 => f.consider_sale(c, false, Some("At the end of your turn, gain +1/+1.")),
                3 => c.card_id = Some("X_G".into()),
                4 => c.combat.taunt = true,
                5 => x.board[3].triple_id = Some(102),
                6 => x.hand_triples.push(102),
                7 => x.roll_cost = Some(0),
                8 => x.gold = Some(2),
                9 => x.actions.playable.push(RecruitCard {
                    spell: true,
                    slot: 1,
                    entity_id: 90,
                    card_id: Some("BG28_810".into()),
                    ..Default::default()
                }),
                10 => x.actions.short_power.as_mut().unwrap().cost = Some(0),
                11 => x.actions.short_power.as_mut().unwrap().cost = None,
                _ => x.gold = None,
            }
            assert!(sell_for_power(&x, &f).is_none(), "variant {variant}");
        }
    }

    #[test]
    fn drop_and_combat_summon_each_need_a_slot() {
        let mut s = state(EMBRACE_YOUR_RAGE, 2);
        s.board.extend([card(5, 20), card(6, 20), card(7, 20)]);
        s.board[1].card_id = Some(SELLEMENTAL.into());
        s.actions.sell = vec![2];
        let f = Focus::default();
        assert!(sell_for_power(&s, &f).is_none());
        s.actions.short_power.as_mut().unwrap().card_id = "OTHER".into();
        assert!(sell_for_power(&s, &f).is_some());
        s.actions.hand_size = 9;
        assert!(sell_for_power(&s, &f).is_none());
    }
}
