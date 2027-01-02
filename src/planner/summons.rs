use super::{RecruitCard, Tip, direction::base};

// A summon's recipient needs to survive the early trades. This is a combat
// role, independent of whether the meta feed lists the minion as core.
pub(super) fn backline(card: &RecruitCard) -> bool {
    matches!(
        base(card),
        "BG30_124" | "BG30_129" | "BG37_039" | "BG32_325" | "BG25_014" | "BG37_876"
    )
}

pub(super) fn wants_overflow(board: &[RecruitCard]) -> bool {
    board.iter().any(|c| {
        matches!(
            base(c),
            "BG30_124" | "BG30_129" | "BG37_039" | "BG34_Giant_618" | "BG21_025"
        )
    })
}

// Prefer an early multi-summon over a single token. Do not move a taunt
// or put a scaling piece in front to clear a slot.
pub(super) fn order(board: &[RecruitCard]) -> Option<Tip> {
    let anchor = board.iter().find(|c| {
        matches!(
            base(c),
            "BG30_124" | "BG30_129" | "BG37_039" | "BG32_325" | "BG37_876"
        )
    })?;
    let source = board
        .iter()
        .filter(|c| c.combat.deathrattle && c.attack.is_some_and(|a| a > 0))
        .filter_map(|c| {
            let priority = match base(c) {
                "BG28_300" | "BG30_125" | "BG34_Giant_618" => 2,
                "BG25_010" | "BG25_009" | "BG26_RLK_833" | "BG34_Giant_590" => 1,
                _ => return None,
            };
            Some(((priority, std::cmp::Reverse(c.slot)), c))
        })
        .max_by_key(|(key, _)| *key)?
        .1;
    if source.slot < anchor.slot || source.combat.taunt {
        return None;
    }
    Some(
        Tip::new(
            board,
            source.slot,
            anchor.slot,
            tr!(
                "Пусть хрип призовёт нежить до атаки карт, которые от этого растут",
                "Summon Undead via Deathrattle before minions that benefit attack"
            )
            .into(),
        )
        .with_ally(anchor.slot),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planner::{Focus, Role, arrange, position};
    use crate::recruit::{CombatTraits, OpponentBoard};

    fn row() -> Vec<RecruitCard> {
        [
            ("BG28_300", 42, 2),
            ("BG37_Giant_900", 65, 19),
            ("BG25_010", 62, 19),
            ("BG37_871", 56, 16),
            ("BG30_124", 274, 237),
            ("BG30_124", 119, 84),
            ("BG30_129", 55, 22),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (id, a, h))| RecruitCard {
            card_id: Some(id.into()),
            slot: i as u32 + 1,
            attack: Some(a),
            health: Some(h),
            combat: CombatTraits {
                deathrattle: i < 3,
                taunt: i == 1,
                divine_shield: i == 1,
                venomous: i == 1,
                ..Default::default()
            },
            ..Default::default()
        })
        .collect()
    }

    #[test]
    fn overflow_beats_generic_space_rule_with_or_without_meta() {
        let mut board = row();
        let mut focus = Focus::default();
        focus.roles.insert("BG37_871".into(), Role::Core);
        focus.roles.insert("BG30_129".into(), Role::Core);
        for id in ["BG30_124", "BG30_124_G"] {
            board[5].card_id = Some(id.into());
            board[5].combat.divine_shield = id.ends_with("_G");
            for f in [&focus, &Focus::default()] {
                assert_eq!(
                    arrange(&board, f, None, |c| if c.combat.deathrattle {
                        "Deathrattle: Summon"
                    } else {
                        ""
                    }),
                    None
                );
                assert_eq!(arrange(&board, f, None, |_| ""), None);
                assert_eq!(position(&board), None);
            }
        }
    }

    #[test]
    fn promote_bonehead_before_both_carries_then_stop() {
        let mut board = row();
        board.swap(0, 5);
        board[0].slot = 1;
        board[5].slot = 6;
        let tip = arrange(&board, &Focus::default(), None, |_| "").unwrap();
        assert_eq!((tip.from, tip.to), (6, 1));
        let fixed: Vec<_> = tip
            .order()
            .into_iter()
            .enumerate()
            .map(|(i, slot)| RecruitCard {
                slot: i as u32 + 1,
                ..board[slot as usize - 1].clone()
            })
            .collect();
        assert!(arrange(&fixed, &Focus::default(), None, |_| "").is_none());
        assert!(
            arrange(
                &board,
                &Focus::default(),
                None,
                |_| "Deathrattle: affects adjacent friendly minions"
            )
            .is_none()
        );
    }

    #[test]
    fn avoid_using_scaler_to_pop_an_enemy_shield() {
        let mut board = row();
        board[5].attack = Some(1);
        board[5].health = Some(1);
        let enemy = OpponentBoard {
            undead_bonus: 0,
            turn: 10,
            player: 4,
            cards: vec![board[1].clone()],
        };
        let tip = arrange(&board, &Focus::default(), Some(&enemy), |_| "");
        assert!(tip.is_none_or(|t| !backline(&board[t.from as usize - 1])));
    }

    #[test]
    fn ordinary_full_board_can_still_open_space() {
        let mut board = row();
        for c in &mut board[4..] {
            c.card_id = Some("OTHER".into());
        }
        let tip = arrange(&board, &Focus::default(), None, |c| {
            if c.combat.deathrattle {
                "Deathrattle: Summon"
            } else {
                ""
            }
        })
        .unwrap();
        assert_eq!((tip.from, tip.to), (4, 1));
    }
}
