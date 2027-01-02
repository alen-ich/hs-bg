use super::*;
use crate::{
    planner::{Focus, arrange, counter},
    widgets,
};
fn setup() -> (RecruitSnapshot, OpponentBoard, OpponentBoard) {
    let (board, enemy) = position::tests::sample(true);
    let mut enemy = enemy.unwrap();
    enemy.cards[0].attack = Some(18);
    enemy.cards[0].health = Some(12);
    enemy.cards[0].race = Some("PIRATE".into());
    for i in [0, 2, 4, 1] {
        let mut card = board[i].clone();
        card.slot = enemy.cards.len() as u32 + 1;
        card.entity_id += 100;
        card.race = Some("MECHANICAL".into());
        enemy.cards.push(card);
    }
    let mut prev = enemy.clone();
    prev.turn = 4;
    prev.cards.remove(0);
    for c in &mut prev.cards {
        c.slot -= 1;
    }
    let s = RecruitSnapshot {
        turn: 10,
        tier: Some(6),
        gold: Some(0),
        effective_health: Some(22),
        upgrade: None,
        roll_cost: Some(1),
        hero_power: None,
        board,
        shop: vec![RecruitCard {
            card_id: Some("BG25_016".into()),
            slot: 1,
            entity_id: 304,
            buy_cost: Some(3),
            ..Default::default()
        }],
        excavation_ready: false,
        hand_triples: vec![],
        actions: Default::default(),
    };
    (s, enemy, prev)
}
fn rival<'a>(
    board: Option<&'a OpponentBoard>,
    previous: Option<&'a OpponentBoard>,
) -> OpponentPreview<'a> {
    OpponentPreview {
        player: 3,
        hero: Some("Танцор Дэрил"),
        hero_id: Some("TB_BaconShop_HERO_36"),
        board,
        previous,
        current_turn: Some(10),
        tier: Some(5),
        triples: Some(2),
        next: true,
        stronger: false,
    }
}

#[test]
fn old_or_missing_boards_have_no_targeted_move_or_shop_offer() {
    let (s, enemy, old) = setup();
    let tip = arrange(&s.board, &Focus::default(), Some(&enemy), |_| "").unwrap();
    let tech = counter::suggest(&s, Some(&enemy), |_| true).unwrap();
    let art = Art::new(None);
    for b in [Some(&enemy), Some(&old), None] {
        let page = Next {
            preview: rival(b, None),
            s: &s,
            art: &art,
            name: &|_| String::new(),
            tip: Some(&tip),
            counter: Some(&tech),
        };
        let fresh = b == Some(&enemy);
        assert_eq!(page.movement().is_some(), fresh);
        assert_eq!(page.offer().is_some(), fresh);
        assert_eq!(counter::suggest(&s, b, |_| true).is_some(), fresh);
        let badge = widgets::portrait_label(&page.preview);
        assert!(badge.title.contains("Далее"));
        if fresh {
            assert_eq!(badge.detail, "Механизмы ×4 · ход 8");
            assert_eq!(page.movement().unwrap().1.slot, 1);
            assert_eq!(page.offer().unwrap().1.entity_id, 304);
        } else if b.is_some() {
            assert_eq!(page.preview.last_seen(), "Ход 4");
            assert_eq!(badge.title, "Далее · Таверна 5");
        } else {
            assert!(badge.detail.contains("не видели"));
        }
    }
    assert!(!enemy.recent(8) && enemy.recent(11) && !enemy.recent(12));
}

#[test]
fn encounter_turn_and_style_stay_the_same_as_the_match_progresses() {
    use crate::i18n::{self, Language};

    let (_, mut enemy, _) = setup();
    enemy.turn = 6;
    let art = Art::new(None);
    for (language, turn) in [(Language::Russian, "Ход 6"), (Language::English, "Turn 6")] {
        i18n::set(language);
        let labels = |current_turn| {
            let mut p = rival(Some(&enemy), None);
            p.current_turn = Some(current_turn);
            assert_eq!(p.last_seen(), turn);
            let badge = widgets::portrait_label(&p);
            let (popup, _) = widgets::opponent_strip(&art, p, |_| "Minion");
            assert!(popup.title.ends_with(turn));
            (badge, popup)
        };
        assert_eq!(labels(7), labels(12));
    }
}

#[test]
fn changes_respect_copies_and_missing_ids() {
    let (_, mut enemy, mut prev) = setup();
    assert_eq!(
        scout::changes(&rival(Some(&enemy), Some(&prev))).1[0].slot,
        1
    );
    let mut copy = enemy.cards[1].clone();
    copy.slot = 6;
    enemy.cards.push(copy);
    let (summary, new) = scout::changes(&rival(Some(&enemy), Some(&prev)));
    assert_eq!(summary, "С хода 4 · новых 2");
    assert_eq!(new.iter().map(|c| c.slot).collect::<Vec<_>>(), [1, 6]);
    prev.cards[0].card_id = None;
    assert!(
        scout::changes(&rival(Some(&enemy), Some(&prev)))
            .1
            .is_empty()
    );
}

#[test]
fn scout_fits_beside_the_play_area_with_a_docked_panel() {
    let (_, mut enemy, prev) = setup();
    for i in [2, 3] {
        let mut card = enemy.cards[i].clone();
        card.slot = enemy.cards.len() as u32 + 1;
        enemy.cards.push(card);
    }
    let art = Art::new(None);
    for (w, h) in [
        (1280., 720.),
        (1366., 768.),
        (1920., 1080.),
        (3440., 1440.),
        (3840., 2160.),
    ] {
        let area = Rect::from_min_size(Pos2::new(-w, 0.), Vec2::new(w, h));
        let mut blocked = crate::spatial::protected(area).to_vec();
        blocked.push(Rect::from_min_size(
            Pos2::new(-332., 0.),
            Vec2::new(332., 500.),
        ));
        let strip = widgets::opponent_strip(&art, rival(Some(&enemy), Some(&prev)), |_| "Creature");
        let m =
            widgets::opponent_popup(area, &blocked, strip).unwrap_or_else(|| panic!("{w} x {h}"));
        let rect = Rect::from_min_size(
            Pos2::new(m.x as f32, m.y as f32),
            Vec2::new(m.width as f32, m.height as f32),
        );
        assert!(
            m.valid() && area.contains_rect(rect) && blocked.iter().all(|r| !r.intersects(rect))
        );
        assert!(m.icons[0].highlighted);
        assert_eq!(m.icons.len(), 7);
    }
}

#[test]
#[ignore = "requires local portrait cache"]
fn export_opponent_advice() {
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
    let (s, enemy, prev) = setup();
    let ids = enemy
        .cards
        .iter()
        .filter_map(|c| c.card_id.as_deref())
        .chain(["TB_BaconShop_HERO_36"])
        .collect::<Vec<_>>();
    for lang in [Language::Russian, Language::English] {
        i18n::set(lang);
        let suffix = tr!("ru", "en");
        let tip = arrange(&s.board, &Focus::default(), Some(&enemy), |_| "").unwrap();
        let mut labels = Vec::new();
        for (label, b) in [
            ("match", Some(&enemy)),
            ("old", Some(&prev)),
            ("unknown", None),
        ] {
            let ctx = egui::Context::default();
            hud::install(&ctx);
            let mut art = Art::new(Some(dir.clone()));
            art.catalogue = Some(db.clone());
            art.russian = !i18n::english();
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
            let name = |c: &RecruitCard| {
                db.localized_name(c.card_id.as_deref().unwrap())
                    .unwrap()
                    .to_string()
            };
            let page = Next {
                preview: rival(b, Some(&prev)),
                s: &s,
                art: &art,
                name: &name,
                tip: Some(&tip),
                counter: None,
            };
            labels.push(widgets::portrait_label(&page.preview));
            preview::match_image(
                &ctx,
                &|ui| {
                    hud::match_header(ui, 10, Some(6), Some(0));
                    page.show(ui);
                },
                &format!("target/opponent-{label}-{suffix}.jpg"),
            );
            if label == "match" {
                let strip = widgets::opponent_strip(&art, rival(b, Some(&prev)), |c| {
                    db.localized_name(c.card_id.as_deref().unwrap()).unwrap()
                });
                for (w, h, count) in [(1280, 720, 7), (1536, 864, 1), (1920, 1080, 5)] {
                    let mut board = enemy.clone();
                    board.cards.truncate(count);
                    while board.cards.len() < count {
                        let mut card = board.cards[board.cards.len() - 3].clone();
                        card.slot = board.cards.len() as u32 + 1;
                        board.cards.push(card);
                    }
                    let hovered =
                        widgets::opponent_strip(&art, rival(Some(&board), Some(&prev)), |c| {
                            db.localized_name(c.card_id.as_deref().unwrap()).unwrap()
                        });
                    let game = crate::windows::ClientBounds::for_test([0, 0], [w, h]);
                    let panel = game.place_hud([16, 16], [332, 480], true);
                    let bar = widgets::combat_bar(
                        game,
                        panel,
                        crate::battle::CombatOdds {
                            turn: 9,
                            values: [68, 9, 23],
                            partial: false,
                            impact: Default::default(),
                            running: false,
                        },
                        true,
                        &[],
                    )
                    .unwrap();
                    let mut specs = widgets::Scene {
                        layout: &Default::default(),
                        plan: &Default::default(),
                        art: &art,
                        enemy: None,
                        preview: false,
                    }
                    .place(
                        &ctx,
                        game,
                        panel,
                        std::slice::from_ref(&bar),
                        Some([w / 2 - h * 61 / 100, h * 185 / 1000]),
                        Some(hovered),
                    );
                    specs.push(bar);
                    preview::guide_image(&specs, &format!("target/opponent-top-{w}-{suffix}.jpg"));
                }
                for (style, w) in [("strip", 1200.), ("rail", 200.), ("narrow", 140.)] {
                    let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(w, 900.));
                    let popup = widgets::opponent_popup(area, &[], strip.clone()).unwrap();
                    assert!(popup.valid());
                    preview::guide_image(
                        &[popup],
                        &format!("target/opponent-{style}-{suffix}.jpg"),
                    );
                }
            }
        }
        preview::hero_labels(labels, &format!("target/opponent-labels-{suffix}.jpg"));
        let mut focus = Focus::default();
        focus.counter = counter::suggest(&s, Some(&enemy), |_| true);
        let advice = Advice {
            focus: &focus,
            hero: None,
            meta: None,
        };
        let buy = PurchaseHint::Buy {
            card: &s.shop[0],
            cost: 3,
            gold_left: 0,
            needs_slot: false,
            reason: String::new(),
            meta_signal: None,
        };
        let tags = [PurchaseHint::Stop, buy]
            .iter()
            .map(|hint| {
                let tag = shop::plate(
                    &s,
                    &s.shop[0],
                    advice,
                    hint,
                    &Settings::default(),
                    false,
                    false,
                )
                .unwrap();
                (tag, 22)
            })
            .collect();
        preview::choice_labels(tags, 126, &format!("target/opponent-shop-{suffix}.jpg"));
    }
}
