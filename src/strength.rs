use crate::recruit::{OpponentBoard, RecruitCard};

pub(crate) fn stats(c: &RecruitCard) -> Option<(i32, i32)> {
    let (a, h) = c.attack.zip(c.health)?;
    (!c.spell && a >= 0 && h > 0).then_some((a, h))
}

// Balanced stats trade well. Discount very lopsided bodies. A shield gets a
// partial extra attack, and Reborn gets limited credit (base stats unknown).
// No fixed conversion for Venomous, summons or other matchup-dependent effects.
pub(crate) fn power(c: &RecruitCard) -> Option<f64> {
    let (a, h) = stats(c)?;
    let (a, h) = (f64::from(a), f64::from(h));
    let body = 0.5 * (a + h) + (a * h).sqrt();
    let shield = if c.combat.divine_shield {
        a.min(body * 0.6)
    } else {
        0.0
    };
    let reborn = if c.combat.reborn {
        (a.sqrt() + 1.0).min(body * 0.5)
    } else {
        0.0
    };
    Some(body + shield + reborn)
}

pub(crate) fn total(board: &[RecruitCard]) -> Option<f64> {
    board.iter().map(power).sum()
}

pub(crate) fn growing(
    board: &[RecruitCard],
    turn: u32,
    starts: &[(u32, Vec<RecruitCard>)],
) -> Vec<u32> {
    board
        .iter()
        .filter_map(|c| {
            let (a, h) = stats(c)?;
            let id = c.card_id.as_deref()?;
            let gained = starts
                .iter()
                .filter(|(t, _)| matches!(turn.checked_sub(*t), Some(0 | 1)))
                .flat_map(|(_, cards)| cards)
                .filter(|old| old.entity_id == c.entity_id && old.card_id.as_deref() == Some(id))
                .filter_map(stats)
                .any(|(atk, hp)| a >= atk && h >= hp && (a > atk || h > hp));
            (c.entity_id != 0 && gained).then_some(c.entity_id)
        })
        .collect()
}

// Extrapolate only the stat growth of a recognisable, recently seen board.
// Changes in board size and new mechanics are deliberately excluded.
pub(crate) fn rival_growth(history: &[OpponentBoard], turn: u32) -> Option<u8> {
    let [.., before, last] = history else {
        return None;
    };
    let age = turn.checked_sub(last.turn)?;
    let gap = last.turn.checked_sub(before.turn)?;
    if before.player != last.player
        || !(1..=3).contains(&age)
        || !(1..=8).contains(&gap)
        || before.cards.len() < 3
        || before.cards.len() != last.cards.len()
    {
        return None;
    }
    let mut left: Vec<_> = before
        .cards
        .iter()
        .filter_map(|c| c.card_id.as_deref())
        .map(|v| v.trim_end_matches("_G"))
        .collect();
    let mut matched = 0;
    for card in &last.cards {
        let id = card.card_id.as_deref()?.trim_end_matches("_G");
        if let Some(i) = left.iter().position(|&v| v == id) {
            left.swap_remove(i);
            matched += 1;
        }
    }
    if matched * 2 <= last.cards.len() {
        return None;
    }
    let old = total(&before.cards)?;
    let now = total(&last.cards)?;
    if old <= 0. || now <= old {
        return None;
    }
    // Dampen a single jump and avoid projecting more than 50% extra stats.
    let rate = (now / old).powf(f64::from(age) / f64::from(gap)) - 1.;
    let pct = (rate * 60.).round().clamp(0., 50.) as u8;
    (pct >= 3).then_some(pct)
}

pub(crate) fn summary(
    board: &[RecruitCard],
    turn: u32,
    enemy: Option<&OpponentBoard>,
) -> Option<String> {
    if board.is_empty() {
        return None;
    }
    let own = total(board)?;
    let a: i64 = board.iter().filter_map(|c| c.attack).map(i64::from).sum();
    let h: i64 = board.iter().filter_map(|c| c.health).map(i64::from).sum();
    let mut line = tf!(
        "Стол · {a} атаки · {h} здоровья",
        "Board · {a} Attack · {h} Health"
    );
    if let Some(o) =
        enemy.filter(|o| !o.cards.is_empty() && (1..=2).contains(&turn.saturating_sub(o.turn)))
        && let Some(power) = total(&o.cards)
    {
        let verdict = if power > own * 1.4 {
            tr!("сильно уступаем", "far behind")
        } else if power > own * 1.15 {
            tr!("уступаем", "behind")
        } else if own > power * 1.15 {
            tr!("выглядим сильнее", "ahead")
        } else {
            tr!("примерно равны", "roughly even")
        };
        line.push_str(&tf!(
            "\nПротив стола с хода {} · {verdict}",
            "\nAgainst turn {} board · {verdict}",
            o.turn
        ));
    }
    Some(line)
}

// Project only known end-of-turn effects on an unchanged board. Keep spell
// modifiers separate from minion stats and exclude future purchases and kills.
#[derive(Default, Debug, PartialEq, Eq)]
struct Growth {
    attack: i32,
    health: i32,
    spells: i32,
}

fn growth(board: &[RecruitCard]) -> Growth {
    projected_growth(board.iter())
}

// Only count known end-of-turn buffs that disappear if this body is removed.
// A replacement of the same tribe can preserve buffs from neighbouring engines.
pub(crate) fn lost_growth(
    board: &[RecruitCard],
    sold: &RecruitCard,
    replacement: Option<&RecruitCard>,
) -> i32 {
    let before = growth(board);
    let after = projected_growth(
        board
            .iter()
            .filter(|c| c.entity_id != sold.entity_id)
            .chain(replacement),
    );
    (before.attack - after.attack).max(0)
        + (before.health - after.health).max(0)
        + 2 * (before.spells - after.spells).max(0)
}

fn projected_growth<'a>(board: impl Iterator<Item = &'a RecruitCard> + Clone) -> Growth {
    let mut g = Growth::default();
    let mut repeat = 1;
    let count = board.clone().count() as i32;
    for c in board.clone() {
        let Some(id) = c.card_id.as_deref() else {
            continue;
        };
        let base = id.strip_suffix("_G").unwrap_or(id);
        let factor = if id.ends_with("_G") { 2 } else { 1 };
        let others = |race: &str| {
            board
                .clone()
                .filter(|b| {
                    !std::ptr::eq(*b, c)
                        && b.race.as_deref().is_some_and(|r| r == race || r == "ALL")
                })
                .count() as i32
        };
        let (a, h) = match base {
            "BG26_ICC_901" => {
                repeat = repeat.max(factor + 1);
                continue;
            }
            "BG32_821" => {
                g.spells += factor;
                continue;
            }
            "BG28_590" | "BG32_331" => (1, 1),
            "BG32_844" => (3 * (count - 1), 2 * (count - 1)),
            "BG34_Giant_310" => (2 * count, count),
            "BG26_146" => (0, 1),
            "BG32_171" => (others("MECHANICAL"), 0),
            "BGS_036" | "TB_BaconUps_106" => {
                let n = others("DRAGON") * if id == "TB_BaconUps_106" { 4 } else { 2 };
                (n, n)
            }
            "BG_ULD_217" if count > 1 => (1, 0),
            "TB_BaconUps_250" if count > 1 => (2, 0),
            "ICC_029" if count > 1 => (3, 0),
            _ => continue,
        };
        g.attack += factor * a;
        g.health += factor * h;
    }
    g.attack *= repeat;
    g.health *= repeat;
    g.spells *= repeat;
    g
}

pub(crate) fn two_turn_gain(
    board: &[RecruitCard],
    sold: Option<&RecruitCard>,
    card: &RecruitCard,
) -> i32 {
    let before = growth(board);
    let after = projected_growth(
        board
            .iter()
            .filter(|u| sold.is_none_or(|s| u.entity_id != s.entity_id))
            .chain(std::iter::once(card)),
    );
    2 * (after.attack + after.health - before.attack - before.health)
}

pub(crate) fn next_two(board: &[RecruitCard]) -> [i32; 2] {
    let g = growth(board);
    [2 * g.attack, 2 * g.health]
}

pub(crate) fn forecast(board: &[RecruitCard]) -> Option<String> {
    let Growth {
        attack: a,
        health: h,
        spells: s,
    } = growth(board);
    (a + h + s > 0).then(|| {
        let mut totals = Vec::new();
        if a + h > 0 {
            totals.push(tf!("стол +{}/+{}", "board +{}/+{}", a * 2, h * 2));
        }
        if s > 0 {
            totals.push(tf!(
                "бонус заклинаний +{}/+{}",
                "spell bonus +{}/+{}",
                s * 2,
                s * 2
            ));
        }
        tf!(
            "За 2 хода без замен · {}",
            "Over 2 turns without swaps · {}",
            totals.join(" · ")
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn c(id: &str) -> RecruitCard {
        RecruitCard {
            card_id: Some(id.into()),
            attack: Some(4),
            health: Some(4),
            ..Default::default()
        }
    }
    #[test]
    fn recent_growth_follows_the_same_minion_across_positions_and_turns() {
        let mut original = c("A");
        original.entity_id = 12;
        let starts = [(8, vec![original.clone()])];
        let mut next = original.clone();
        next.slot = 4;
        next.health = Some(10);
        let seen = |card: &RecruitCard, turn| growing(std::slice::from_ref(card), turn, &starts);
        assert_eq!(seen(&next, 8), [12]);
        assert_eq!(seen(&next, 9), [12]);
        assert!(seen(&next, 10).is_empty());
        assert!(seen(&original, 9).is_empty());
        next.entity_id = 15;
        assert!(seen(&next, 9).is_empty());
        next.entity_id = 12;
        next.card_id = Some("B".into());
        assert!(seen(&next, 9).is_empty());
        next.card_id = Some("A".into());
        next.attack = None;
        assert!(seen(&next, 9).is_empty());
    }
    #[test]
    fn avoid_stale_or_unknown_matchups() {
        let ours = [c("A")];
        let mut enemy = OpponentBoard {
            undead_bonus: 0,
            player: 3,
            turn: 4,
            cards: vec![c("A"), c("A")],
        };
        assert!(
            summary(&ours, 6, Some(&enemy))
                .unwrap()
                .contains("уступаем")
        );
        assert!(
            !summary(&ours, 7, Some(&enemy))
                .unwrap()
                .contains("уступаем")
        );
        enemy.cards[0].attack = None;
        assert!(
            !summary(&ours, 6, Some(&enemy))
                .unwrap()
                .contains("уступаем")
        );
    }
    #[test]
    fn golden_end_turn_effects_and_spell_scaling_are_separate() {
        let cards = [
            c("BG26_ICC_901_G"),
            c("BG26_ICC_901"),
            c("BG32_821"),
            c("BG32_821_G"),
            c("BG32_844_G"),
        ];
        assert_eq!(
            growth(&cards),
            Growth {
                attack: 72,
                health: 48,
                spells: 9
            }
        );
        assert!(forecast(&cards).unwrap().contains("+18/+18"));
        assert_eq!(forecast(&[c("unknown")]), None);
        assert_eq!(
            forecast(&[c("BG32_821"), c("BG32_821")]).unwrap(),
            "За 2 хода без замен · бонус заклинаний +4/+4"
        );
    }
}

#[cfg(test)]
mod trend_tests {
    use super::*;
    fn seen(turn: u32, n: i32) -> OpponentBoard {
        OpponentBoard {
            player: 4,
            turn,
            undead_bonus: 0,
            cards: ["A", "B", "C"]
                .iter()
                .map(|id| RecruitCard {
                    card_id: Some(id.to_string()),
                    attack: Some(n),
                    health: Some(n),
                    ..Default::default()
                })
                .collect(),
        }
    }
    #[test]
    fn projection_requires_two_recent_comparable_boards() {
        let mut h = [seen(5, 10), seen(7, 20)];
        assert_eq!(rival_growth(&h, 8), Some(25));
        assert_eq!(rival_growth(&h, 10), Some(50));
        assert_eq!(rival_growth(&h, 11), None);
        assert_eq!(rival_growth(&h[1..], 8), None);
        h[1].cards[0].card_id = Some("B_G".into());
        h[1].cards[2].card_id = Some("B".into());
        assert_eq!(rival_growth(&h, 8), None);
    }
}
