use super::*;
use crate::{
    planner::{Focus, arrange},
    widgets,
};

pub(in crate::overlay) fn sample(cleave: bool) -> (Vec<RecruitCard>, Option<OpponentBoard>) {
    let mut board = [
        ("BGS_071", 24, 18),
        ("BG37_178", 6, 6),
        ("BG_BOT_911", 8, 10),
        ("BG25_354", 1, 7),
        ("BG29_611", 1, 1),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (id, a, h))| RecruitCard {
        entity_id: i as u32 + 10,
        slot: i as u32 + 1,
        card_id: Some(id.into()),
        attack: Some(a),
        health: Some(h),
        ..Default::default()
    })
    .collect::<Vec<_>>();
    for i in [0, 2, 4] {
        board[i].combat.divine_shield = true;
    }
    board[2].combat.taunt = true;
    board[4].combat.deathrattle = true;
    if !cleave {
        board = reorder(&board, &[5, 2, 4, 1, 3]);
    }
    (
        board,
        cleave.then(|| OpponentBoard {
            turn: 8,
            player: 3,
            undead_bonus: 0,
            cards: vec![RecruitCard {
                slot: 1,
                entity_id: 99,
                card_id: Some("BG26_817".into()),
                ..Default::default()
            }],
        }),
    )
}
fn reorder(before: &[RecruitCard], order: &[u32]) -> Vec<RecruitCard> {
    order
        .iter()
        .enumerate()
        .map(|(i, &slot)| RecruitCard {
            slot: i as u32 + 1,
            ..before[slot as usize - 1].clone()
        })
        .collect()
}

#[test]
fn cleave_and_shield_moves_match_the_preview_and_stop_after_dragging() {
    for cleave in [true, false] {
        let (board, enemy) = sample(cleave);
        let tip = arrange(&board, &Focus::default(), enemy.as_ref(), |_| "").unwrap();
        if cleave {
            assert_eq!(tip.order(), [1, 2, 4, 5, 3]);
            assert_eq!(tip.exposed, [2, 4]);
            assert_eq!(tip.opponent, Some((8, 1)));
        } else {
            assert_eq!(tip.order(), [4, 1, 2, 3, 5]);
            assert_eq!(tip.ally, Some(1));
        }
        let after = reorder(&board, &tip.order());
        assert_eq!(
            after[tip.to as usize - 1].entity_id,
            board[tip.from as usize - 1].entity_id
        );
        assert!(arrange(&after, &Focus::default(), enemy.as_ref(), |_| "").is_none());
        for (w, h) in [(800., 600.), (1920., 1080.), (3440., 1440.), (3840., 2160.)] {
            let game = Rect::from_min_size(Pos2::new(-w, 50.), Vec2::new(w, h));
            let marks = widgets::movement(game, &tip, |_| false);
            assert_eq!(marks.len(), 3);
            assert!(marks.iter().all(|m| m.valid()));
            let guide = &marks[2];
            let crate::native_markers::Kind::Guide {
                source,
                target,
                risks,
            } = guide.kind
            else {
                panic!()
            };
            assert_eq!(guide.x + source, marks[0].x + marks[0].width / 2);
            assert_eq!(guide.x + target, marks[1].x + marks[1].width / 2);
            assert_eq!(risks.into_iter().flatten().count(), tip.exposed.len());
            assert!(over_move(
                game,
                &tip,
                Pos2::new((guide.x + source) as f32, game.center().y + h * 0.08)
            ));
            assert!(!over_move(game, &tip, game.left_top()));
            assert!(widgets::movement(game, &tip, |_| true).is_empty());
        }
    }
}

#[test]
fn first_attacker_keeps_priority_over_an_early_summon() {
    let (mut board, enemy) = sample(true);
    let mut enemy = enemy.unwrap();
    let target = &mut enemy.cards[0];
    target.card_id = Some("BG_BOT_911".into());
    target.combat.taunt = true;
    target.health = Some(100);
    board[0].card_id = Some("OTHER".into());
    board[0].combat.divine_shield = false;
    board[0].combat.deathrattle = true;
    board[1].combat.divine_shield = true;
    board[4].combat.divine_shield = false;
    board[4].combat.deathrattle = false;
    for shield in [true, false] {
        enemy.cards[0].combat.divine_shield = shield;
        board[1].combat.venomous = !shield;
        let check = |row: &[RecruitCard]| {
            arrange(row, &Focus::default(), Some(&enemy), |c| {
                if c.combat.deathrattle {
                    "Deathrattle: Summon"
                } else {
                    ""
                }
            })
        };
        let tip = check(&board).unwrap();
        assert_eq!(tip.order(), [2, 1, 3, 4, 5]);
        assert!(check(&reorder(&board, &tip.order())).is_none());
    }
}

#[test]
#[ignore = "requires the local catalogue and portraits"]
fn export_position_advice() {
    use crate::{
        i18n::{self, Language},
        native_markers::preview,
    };
    let dir = PathBuf::from(std::env::var_os("HS_BG_TEST_PORTRAITS").unwrap());
    let db: crate::hero_stats::Aliases = serde_json::from_slice(
        &std::fs::read(std::env::var_os("HS_BG_TEST_NAMES").unwrap()).unwrap(),
    )
    .unwrap();
    let db = std::sync::Arc::new(db);
    i18n::catalogue(Some(&db));
    for lang in [Language::Russian, Language::English] {
        i18n::set(lang);
        let suffix = tr!("ru", "en");
        for cleave in [true, false] {
            let (board, enemy) = sample(cleave);
            let case = if cleave { "edge" } else { "shield" };
            let tip = arrange(&board, &Focus::default(), enemy.as_ref(), |c| {
                &db.faces[c.card_id.as_deref().unwrap()].text
            })
            .unwrap();
            let marks = widgets::movement(
                Rect::from_min_size(Pos2::ZERO, Vec2::new(1920., 1080.)),
                &tip,
                |_| false,
            );
            preview::guide_image(
                &marks,
                &format!("target/position-{case}-guide-{suffix}.jpg"),
            );
            for view in ["match", "hover", "plan"] {
                let ctx = egui::Context::default();
                hud::install(&ctx);
                let mut art = Art::new(Some(dir.clone()));
                art.catalogue = Some(db.clone());
                art.russian = !i18n::english();
                let ids = board
                    .iter()
                    .chain(enemy.iter().flat_map(|e| &e.cards))
                    .filter_map(|c| c.card_id.as_deref())
                    .collect::<Vec<_>>();
                for id in &ids {
                    art.texture(id);
                }
                for _ in 0..300 {
                    art.poll(&ctx);
                    if ids.iter().all(|id| art.texture(id).is_some()) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                assert!(ids.iter().all(|id| art.texture(id).is_some()));
                let page = Page {
                    tip: &tip,
                    board: &board,
                    art: &art,
                    name: &|c| {
                        db.localized_name(c.card_id.as_deref().unwrap())
                            .unwrap()
                            .to_owned()
                    },
                    enemy: enemy.as_ref(),
                    odds: None,
                };
                let path = format!("target/position-{case}-{view}-{suffix}.jpg");
                if view == "plan" {
                    preview::position_image(
                        &ctx,
                        &|ui| {
                            hud::turn_header(ui, 10, Some(0));
                            page.compare(ui, |_| false);
                        },
                        &path,
                    );
                } else {
                    preview::match_image(
                        &ctx,
                        &|ui| {
                            hud::match_header(ui, 10, Some(6), Some(0));
                            page.quick(ui, true);
                            if view == "hover" {
                                page.evidence(ui, true);
                            }
                        },
                        &path,
                    );
                }
            }
        }
    }
}
