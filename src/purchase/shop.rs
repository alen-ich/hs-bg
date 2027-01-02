//! Shop inspection describes an offer without changing the turn planner's pick.
use super::*;
use crate::hero_stats::Aliases;

pub(crate) fn target<'a>(
    s: &'a RecruitSnapshot,
    c: &RecruitCard,
    focus: &Focus,
) -> Option<&'a RecruitCard> {
    if c.spell {
        return effects::spell_target(s, c, focus);
    }
    if c.combat.magnetic && copies(s, c) < 2 {
        return s
            .board
            .iter()
            .find(|b| b.slot > 0 && matches!(b.race.as_deref(), Some("MECHANICAL" | "ALL")));
    }
    None
}

fn copies(s: &RecruitSnapshot, c: &RecruitCard) -> usize {
    let fit = BoardFit::new(c, s);
    fit.copies_on_board + fit.copies_in_hand
}

pub(crate) fn freeze_reason(s: &RecruitSnapshot, c: &RecruitCard) -> String {
    let why = if copies(s, c) >= 2 {
        tr!("Третья копия для триплета", "Third copy for a triple")
    } else {
        tr!("Карта основы сборки", "Core build card")
    };
    if let Some((cost, gold)) = c
        .short_cost
        .zip(s.gold)
        .filter(|&(cost, gold)| gold >= 0 && cost > gold)
    {
        tf!(
            "{why} · не хватает {} зол.",
            "{why} · short {} gold",
            cost - gold
        )
    } else {
        why.into()
    }
}

pub(crate) struct Review<'a> {
    pub reason: Option<String>,
    pub linked: Vec<&'a RecruitCard>,
    pub room: Option<String>,
    pub target: bool,
}

pub(crate) fn review<'a>(
    s: &'a RecruitSnapshot,
    c: &RecruitCard,
    advice: Advice<'_>,
    db: Option<&Aliases>,
) -> Review<'a> {
    let focus = advice.focus;
    let mut r = Review {
        reason: None,
        linked: vec![],
        room: None,
        target: false,
    };
    if c.spell {
        let to = target(s, c, focus);
        r.target = to.is_some();
        r.linked.extend(to);
        r.reason = match currency(c) {
            gold @ 1.. => Some(tf!(
                "При розыгрыше вернёт {gold} зол.",
                "Grants {gold} gold when played."
            )),
            _ => c
                .buy_cost
                .or(c.short_cost)
                .and_then(|cost| rate_spell(c, cost, s, focus))
                .map(|rule| rule.reason.into()),
        };
        return r;
    }
    let fit = BoardFit::new(c, s);
    let n = fit.copies_on_board + fit.copies_in_hand;
    let hand = hand_summon(c, s);
    let magnetic = target(s, c, focus);
    if s.board.len() >= BOARD_CAPACITY
        && hand.is_none()
        && magnetic.is_none()
        && !(n >= 2 && fit.copies_on_board > 0)
    {
        r.room = Some(if n >= 2 {
            tr!(
                "Обе копии в руке. Для золотой нужно место.",
                "Both copies in hand. Make room for the golden minion."
            )
            .into()
        } else if let Some((old, _)) = impact::replacement(s, c, focus)
            && let Some(delta) = impact::change(old, c)
        {
            tf!(
                "Вместо №{} на столе · {delta}",
                "Replace board #{} · {delta}",
                old.slot
            )
        } else {
            tr!(
                "Стол полон. Безопасной замены не видно.",
                "Board full. No clear safe swap."
            )
            .into()
        });
    }
    if n > 0 {
        r.linked.extend(
            s.board
                .iter()
                .chain(&s.actions.hand_minions)
                .filter(|b| b.triple_id == c.triple_id),
        );
        r.reason = Some(
            if n >= 2 {
                tr!(
                    "Третья копия соберёт золотое существо.",
                    "The third copy makes a golden minion."
                )
            } else if fit.copies_in_hand == 1 {
                tr!(
                    "Получишь пару. Первая копия в руке.",
                    "Makes a pair with the copy in hand."
                )
            } else {
                tr!(
                    "Получишь пару. Первая копия на столе.",
                    "Makes a pair with the copy on board."
                )
            }
            .into(),
        );
    } else if let Some(to) = magnetic {
        r.target = true;
        r.linked.push(to);
        r.reason = impact::preview(s, c, focus);
    } else if let Some(why) = hand {
        r.reason = Some(
            if s.board.len() >= BOARD_CAPACITY
                && matches!(c.card_id.as_deref(), Some("BG32_330" | "BG32_330_G"))
            {
                tr!(
                    "Для призыва копии из руки нужно свободное место в начале боя.",
                    "A copy can only summon from hand with room at combat start."
                )
                .into()
            } else {
                why.into()
            },
        );
    } else if let Some((_, why)) = db.and_then(|d| effects::interaction(c, s, d, &mut r.linked)) {
        r.reason = Some(why);
    } else if let Some(tech) = focus.counter.as_ref().filter(|_| focus.counters_enemy(c)) {
        r.reason = Some(tf!(
            "Ход {} · {}. {}",
            "Turn {} · opponent showed {}. {}",
            tech.turn,
            tech.threat,
            tech.answer
        ));
    } else if let Some(why) = advice.hero.and_then(|h| h.minion_bonus(c, s).1) {
        r.reason = Some(why.into());
    } else if let Some((race, count)) = fit
        .matching_race
        .filter(|(_, n)| *n >= 2 && !focus.menagerie)
    {
        r.reason = Some(tf!(
            "Та же раса на столе · {} × {count}",
            "Same type on board · {} × {count}",
            crate::i18n::tribe(race_name(race))
        ));
    }
    r
}

pub(crate) fn quick_reason(s: &RecruitSnapshot, c: &RecruitCard, db: &Aliases) -> Option<String> {
    if c.spell || copies(s, c) > 0 || s.board.len() >= BOARD_CAPACITY {
        return None;
    }
    effects::interaction(c, s, db, &mut vec![]).map(|(_, why)| why)
}

pub(crate) fn roar_combo(
    s: &RecruitSnapshot,
    c: &RecruitCard,
    first: Option<&PurchaseHint<'_>>,
    db: &Aliases,
) -> Option<&'static str> {
    if !c.spell
        || c.card_id.as_deref() != Some("BG28_814")
        || db.faces.get("BG28_814")?.text
            != r#"Give a friendly minion "At the end of your turn, gain +3/+3.""#
        || db.faces.get("BG26_ICC_901")?.text != "Your end of turn effects trigger twice."
        || s.board
            .iter()
            .any(|b| b.card_id.as_deref() == Some("BG26_ICC_901_G"))
    {
        return None;
    }
    if s.board
        .iter()
        .any(|b| b.card_id.as_deref() == Some("BG26_ICC_901"))
    {
        return Some(tr!(
            "Чародейка на столе удвоит бонус до +6/+6 в конце хода.",
            "Drakkari doubles the bonus to +6/+6 at turn end."
        ));
    }
    if let Some(PurchaseHint::Buy { card, .. }) = first
        && card.card_id.as_deref() == Some("BG26_ICC_901")
        && copies(s, card) < 2
    {
        return Some(tr!(
            "В конце хода +3/+3. Если выставить Чародейку, бонус удвоится.",
            "+3/+3 at turn end. Playing Drakkari would double it."
        ));
    }
    None
}

/// Only compare two directly payable actions at their observed prices.
/// A sale, hand play or health payment has its own prerequisites.
pub(crate) fn budget(
    s: &RecruitSnapshot,
    c: &RecruitCard,
    hint: Option<&PurchaseHint<'_>>,
) -> (Option<String>, Option<String>) {
    if s.actions.hand_size >= 10 {
        return (Some(tr!("Рука полна", "Hand full").into()), None);
    }
    match hint {
        Some(PurchaseHint::SellFor {
            sell, target, left, ..
        }) if target.entity_id == c.entity_id => {
            return (
                Some(tf!(
                    "После продажи №{} и покупки останется {left} зол.",
                    "Sell #{} then buy · {left} gold left",
                    sell.slot
                )),
                None,
            );
        }
        Some(PurchaseHint::Coins { minion, left, .. }) if minion.entity_id == c.entity_id => {
            return (
                Some(tf!(
                    "С монетами останется {left} зол.",
                    "{left} gold left using Coins"
                )),
                None,
            );
        }
        Some(PurchaseHint::Excavate { minion, .. }) if minion.entity_id == c.entity_id => {
            return (
                Some(
                    tr!(
                        "После заклинания и покупки останется 0 зол.",
                        "Spell then purchase · 0 gold left"
                    )
                    .into(),
                ),
                None,
            );
        }
        _ => {}
    }
    if c.health_cost.is_some() {
        return (Some(tr!("Без затрат золота", "No gold spent").into()), None);
    }
    let Some(gold) = s.gold.filter(|&g| g >= 0) else {
        return (None, None);
    };
    let Some(cost) = c.buy_cost.or(c.short_cost).filter(|&p| p >= 0) else {
        return (None, None);
    };
    if cost > gold {
        return (
            Some(tf!("Не хватает {} зол.", "Short {} gold", cost - gold)),
            None,
        );
    }
    if c.buy_cost.is_none() {
        return (None, None);
    }
    let left = gold - cost;
    let text = Some(tf!("Останется {left} зол.", "{left} gold left"));
    let (goal, price) = match hint {
        Some(PurchaseHint::Buy { card, cost, .. } | PurchaseHint::BuySpell { card, cost, .. })
            if c.entity_id != card.entity_id && card.buy_cost == Some(*cost) =>
        {
            (tf!("на №{} в лавке", "for shop #{}", card.slot), *cost)
        }
        Some(PurchaseHint::Upgrade { cost, .. }) => {
            (tr!("на повышение таверны", "for the upgrade").into(), *cost)
        }
        Some(PurchaseHint::Roll { cost, .. }) => {
            (tr!("на обновление лавки", "for a refresh").into(), *cost)
        }
        Some(PurchaseHint::HeroPower { cost, .. }) => {
            (tr!("на силу героя", "for the Hero Power").into(), *cost)
        }
        _ => return (text, None),
    };
    if price <= 0
        || price > gold
        || currency(c) > 0
        || c.card_id.as_deref() == Some(crate::recruit::EXCAVATION)
    {
        return (text, None);
    }
    let note = if left < price {
        tf!(
            "Не хватит {} зол. {goal}.",
            "{} gold short {goal}.",
            price - left
        )
    } else {
        tf!("Золота хватит и {goal}.", "Enough gold left {goal}.")
    };
    (text, Some(note))
}
