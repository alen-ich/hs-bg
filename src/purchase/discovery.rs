//! Discover is free. Keep the evidence for each option alongside the ranking.
use super::*;
use crate::hero_stats::Aliases;

pub(crate) struct Choice<'a> {
    pub card: &'a RecruitCard,
    pub tag: &'static str,
    pub reason: String,
    pub linked: Vec<&'a RecruitCard>,
    pub room: Option<String>,
    pub role: Role,
    pub copies: usize,
    rank: Option<(u8, f64)>,
}

pub(crate) struct Report<'a> {
    pub rows: Vec<Choice<'a>>,
    pub pick: Option<u32>,
}

impl<'a> Report<'a> {
    pub fn best(&self) -> Option<&Choice<'a>> {
        self.rows.iter().find(|r| Some(r.card.slot) == self.pick)
    }
}

pub(crate) fn analyze<'a>(
    offers: &'a [RecruitCard],
    s: &'a RecruitSnapshot,
    focus: &Focus,
    meta: Option<&MinionMeta>,
    hero: Option<&HeroContext<'_>>,
    db: Option<&Aliases>,
) -> Report<'a> {
    let mut rows = Vec::new();
    let mut best = None;
    let mut complete = offers.len() >= 2;
    for (i, c) in offers.iter().enumerate() {
        let row = evaluate(c, s, focus, meta, hero, db);
        complete &= c.slot == i as u32 + 1 && c.card_id.is_some() && row.rank.is_some();
        if let Some(rank) = row.rank
            && best.is_none_or(|(previous, _)| rank > previous)
        {
            best = Some((rank, c.slot));
        }
        rows.push(row);
    }
    Report {
        rows,
        pick: best
            .filter(|((p, _), _)| complete && *p > 0)
            .map(|(_, slot)| slot),
    }
}

fn evaluate<'a>(
    c: &'a RecruitCard,
    s: &'a RecruitSnapshot,
    focus: &Focus,
    meta: Option<&MinionMeta>,
    hero: Option<&HeroContext<'_>>,
    db: Option<&Aliases>,
) -> Choice<'a> {
    let role = focus.role(c);
    let mut row = Choice {
        card: c,
        tag: tr!("Нет оценки", "Unrated"),
        reason: tr!(
            "Недостаточно данных об эффекте.",
            "Too little information about the effect."
        )
        .into(),
        linked: vec![],
        room: None,
        role,
        copies: 0,
        rank: None,
    };
    if c.spell {
        if let Some(rule) = rate_spell(c, 0, s, focus) {
            let target = effects::spell_target(s, c, focus);
            row.linked.extend(target);
            row.tag = if rule.supports_plan {
                tr!("Для сборки", "Build fit")
            } else if target.is_some() {
                tr!("Есть цель", "Has target")
            } else if matches!(c.card_id.as_deref(), Some("BG28_810" | "BG33_815")) {
                tr!("Золото", "Gold")
            } else {
                tr!("Заклинание", "Spell")
            };
            row.reason = if let Some(target) = target {
                tf!(
                    "{} · цель №{} на столе",
                    "{} · target board #{}",
                    rule.reason,
                    target.slot
                )
            } else {
                rule.reason.into()
            };
            row.rank = Some((if rule.supports_plan { 6 } else { 2 }, rule.score));
        }
        return row;
    }
    let (Some(tier), Some((a, h))) = (c.tavern_tier, c.attack.zip(c.health)) else {
        return row;
    };
    let fit = BoardFit::for_plan(c, s, focus);
    let copies = fit.copies_in_hand + fit.copies_on_board;
    row.copies = copies;
    let engine = crate::planner::is_engine(c);
    let aligned = role >= Role::Tribe || fit.matching_race.is_some_and(|(_, n)| n >= 2);
    let magnetic = c
        .combat
        .magnetic
        .then(|| {
            s.board
                .iter()
                .find(|b| matches!(b.race.as_deref(), Some("MECHANICAL" | "ALL")))
        })
        .flatten();
    let hand = hand_summon(c, s);
    let full = s.board.len() >= BOARD_CAPACITY;
    let needs_space =
        full && magnetic.is_none() && hand.is_none() && !(copies >= 2 && fit.copies_on_board > 0);
    let replacement = if needs_space {
        impact::replacement(s, c, focus).filter(|(_, net)| *net > 0.)
    } else {
        None
    };
    if needs_space {
        row.room = Some(
            if let Some((old, _)) = replacement
                && let Some(change) = impact::change(old, c)
            {
                tf!(
                    "Вместо №{} на столе · {change}",
                    "Replace board #{} · {change}",
                    old.slot
                )
            } else {
                tr!(
                    "Стол полон. Для розыгрыша освободи место.",
                    "Board full. Make room before playing."
                )
                .into()
            },
        );
    }
    let combo = db
        .filter(|_| copies < 2)
        .and_then(|db| effects::interaction(c, s, db, &mut row.linked));
    let productive = combo.is_some();
    let (value, combat_reason) = fit.rate(c, 0);
    let (priority, tag, reason) = if copies >= 2 {
        let reward = s
            .tier
            .filter(|t| (1..=6).contains(t))
            .map(|t| (t + 1).min(6));
        let reason = reward.map_or_else(
            || {
                tr!(
                    "Третья копия даст золотое существо.",
                    "Third copy makes a golden minion."
                )
                .into()
            },
            |n| {
                tf!(
                    "Третья копия. При розыгрыше золотой на текущем уровне — раскопка {n}-го уровня.",
                    "Third copy. Playing the golden at your current Tavern tier gives a Tier {n} Discover."
                )
            },
        );
        // Only a missing core with an immediate interaction can outrank a
        // small off-plan triple with a low-tier reward.
        let low = role == Role::Other
            && !engine
            && !aligned
            && tier <= 2
            && a.saturating_add(h) <= 6
            && reward.is_some_and(|n| n <= 4)
            && !c.combat.venomous
            && !c.combat.divine_shield
            && !c.combat.reborn;
        (if low { 10 } else { 12 }, tr!("Триплет", "Triple"), reason)
    } else if let Some((tag, why)) = combo {
        (
            if role == Role::MissingCore && !needs_space {
                11
            } else if role >= Role::Core {
                9
            } else {
                7
            },
            tag,
            why,
        )
    } else if role == Role::MissingCore {
        (
            9,
            tr!("В основу", "Missing core"),
            tr!(
                "Этой карты не хватает в основе сборки.",
                "Missing from the core of your build."
            )
            .into(),
        )
    } else if copies == 1 {
        (
            if role == Role::Core {
                8
            } else if role == Role::Support {
                6
            } else {
                5
            },
            tr!("Пара", "Pair"),
            if fit.copies_in_hand == 1 {
                tr!(
                    "Вторая копия. Первая уже в руке.",
                    "Second copy. The first is in hand."
                )
            } else {
                tr!(
                    "Вторая копия. Первая уже на столе.",
                    "Second copy. The first is on board."
                )
            }
            .into(),
        )
    } else if let Some(target) = magnetic {
        row.linked.push(target);
        (
            if role == Role::Core {
                8
            } else if fit.magnetic_target {
                5
            } else {
                2
            },
            tr!("Магнетизм", "Magnetic"),
            tf!(
                "Можно присоединить к №{} на столе без продажи.",
                "Magnetize onto board #{} without selling.",
                target.slot
            ),
        )
    } else if let Some(why) = hand {
        (
            if role >= Role::Support { 6 } else { 4 },
            tr!("Из руки", "From hand"),
            why.into(),
        )
    } else if role == Role::Core {
        (
            8,
            tr!("Основа", "Core"),
            tr!("Усилит основу сборки.", "Strengthens your core.").into(),
        )
    } else if role == Role::Support {
        (
            6,
            tr!("Для сборки", "Build fit"),
            tr!(
                "Поддерживает выбранную сборку.",
                "Supports your chosen build."
            )
            .into(),
        )
    } else if aligned {
        let reason = if let Some((race, n)) = fit.matching_race {
            row.linked
                .extend(s.board.iter().filter(|b| b.race == c.race));
            tf!(
                "Та же раса на столе · {} × {n}",
                "Same type on board · {} × {n}",
                crate::i18n::tribe(race_name(race))
            )
        } else {
            tr!(
                "Подходит по расе к выбранной сборке.",
                "Matches your build’s minion type."
            )
            .into()
        };
        (
            if engine { 7 } else { 4 },
            tr!("По расе", "Type fit"),
            reason,
        )
    } else if c.combat.venomous {
        (
            3,
            tr!("Яд", "Venomous"),
            tr!(
                "Яд поможет убрать крупное существо.",
                "Venomous helps remove a big minion."
            )
            .into(),
        )
    } else if engine && !focus.active() {
        (
            3,
            tr!("Новый план", "New plan"),
            tr!(
                "Может стать основой новой сборки.",
                "Can start a new build."
            )
            .into(),
        )
    } else if c.combat.divine_shield || c.combat.reborn || fit.first_taunt {
        (1, tr!("Для боя", "Combat"), combat_reason)
    } else {
        (
            1,
            if focus.active() {
                tr!("Вне сборки", "Off plan")
            } else {
                tr!("Для боя", "Combat")
            },
            tf!(
                "Существо {a}/{h} · по характеристикам.",
                "A {a}/{h} minion based on stats."
            ),
        )
    };
    if copies > 0 && row.linked.is_empty() {
        row.linked.extend(
            s.board
                .iter()
                .chain(&s.actions.hand_minions)
                .filter(|b| b.triple_id == c.triple_id),
        );
    }
    let hero_bonus = if !focus.active() || aligned {
        hero.map_or(0., |h| h.minion_bonus(c, s).0)
    } else {
        0.
    };
    let signal = meta
        .and_then(|m| m.signal(c, s.turn))
        .map_or(0., MinionSignal::weight);
    let room_bonus = if needs_space {
        replacement.map_or(-4., |(_, net)| net.min(4.))
    } else {
        0.
    };
    let excluded =
        focus.menagerie && role == Role::Other && copies == 0 && !c.combat.venomous && !productive;
    row.rank = Some((
        if excluded { 0 } else { priority },
        value + hero_bonus + signal + room_bonus,
    ));
    row.tag = tag;
    row.reason = reason;
    row
}
