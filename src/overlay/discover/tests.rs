use super::*;
use crate::planner::Focus;

fn card(slot: u32, id: &str) -> RecruitCard {
    RecruitCard {
        slot,
        entity_id: slot,
        card_id: Some(id.into()),
        attack: Some(2),
        health: Some(4),
        tavern_tier: Some(5),
        triple_id: Some(10 + slot),
        ..Default::default()
    }
}

fn state() -> RecruitSnapshot {
    RecruitSnapshot {
        turn: 9,
        tier: Some(4),
        gold: Some(0),
        effective_health: Some(33),
        upgrade: None,
        roll_cost: None,
        hero_power: None,
        board: vec![],
        shop: vec![],
        excavation_ready: false,
        hand_triples: vec![],
        actions: Default::default(),
    }
}

#[test]
fn hover_tracks_cards_and_thin_labels_but_rejects_gaps() {
    let game = Rect::from_min_size(Pos2::new(40., 25.), Vec2::new(1920., 1080.));
    for n in 2..=4 {
        let mut offers = (1..=n).map(|i| card(i, "A")).collect::<Vec<_>>();
        let mut layout = RowLayout::discover_default();
        for shift in [0., 0.05] {
            layout.center_x += shift;
            layout.label_y -= shift;
            let rects = layout.placements(game, &offers).unwrap();
            for (r, c) in rects.iter().zip(&offers) {
                for p in [
                    r.center(),
                    Pos2::new(r.center().x, game.center().y - 1080. * shift),
                ] {
                    assert_eq!(hovered_slot(game, layout, &offers, p), Some(c.slot));
                }
            }
            assert_eq!(hovered_slot(game, layout, &offers, game.left_top()), None);
        }
        offers[1].slot = 5;
        assert_eq!(hovered_slot(game, layout, &offers, game.center()), None);
    }
}

#[test]
fn free_spell_has_a_target_and_incomplete_offers_have_no_green_marker() {
    let mut s = state();
    s.board.push(card(1, "A"));
    let mut offers = [card(1, "BG28_814"), card(2, "OTHER")];
    offers[0].spell = true;
    let report = discovery::analyze(&offers, &s, &Focus::default(), None, None, None);
    assert_eq!(report.pick, Some(1));
    assert_eq!(report.rows[0].linked, [&s.board[0]]);
    assert_eq!(
        report
            .rows
            .iter()
            .filter(|r| marker(r, report.pick, false).accent == Accent::Buy)
            .count(),
        1
    );
    offers[1].tavern_tier = None;
    let report = discovery::analyze(&offers, &s, &Focus::default(), None, None, None);
    assert!(report.best().is_none());
    assert!(
        report
            .rows
            .iter()
            .all(|r| marker(r, report.pick, false).accent != Accent::Buy)
    );
}

#[test]
fn full_board_distinguishes_hand_triples_and_magnetic() {
    let mut s = state();
    s.board = (1..=7).map(|i| card(i, "A")).collect();
    s.board[3].race = Some("MECHANICAL".into());
    let mut offers = [card(1, "X"), card(2, "Y")];
    offers[0].triple_id = Some(101);
    offers[1].triple_id = Some(102);
    offers[1].combat.magnetic = true;
    s.hand_triples = vec![101, 101];
    let report = discovery::analyze(&offers, &s, &Focus::default(), None, None, None);
    assert_eq!(report.pick, Some(1));
    assert!(report.rows[0].room.is_some());
    assert!(report.rows[1].room.is_none());
    assert_eq!(report.rows[1].linked, [&s.board[3]]);
    s.hand_triples.pop();
    s.board[1].triple_id = Some(101);
    let report = discovery::analyze(&offers, &s, &Focus::default(), None, None, None);
    assert!(report.rows[0].room.is_none());
}

#[test]
#[ignore = "requires the local card catalogue and portrait cache"]
fn export_discover_advice() {
    use crate::{
        i18n::{self, Language},
        native_markers::preview,
        tavern_compass::guides,
    };
    let dir = PathBuf::from(std::env::var_os("HS_BG_TEST_PORTRAITS").unwrap());
    let db: crate::hero_stats::Aliases = serde_json::from_slice(
        &std::fs::read(std::env::var_os("HS_BG_TEST_NAMES").unwrap()).unwrap(),
    )
    .unwrap();
    let db = std::sync::Arc::new(db);
    i18n::catalogue(Some(&db));
    let builds = guides::bundled(&db, "37.2");
    let b = builds
        .iter()
        .find(|b| b.title == "Dragonstorm Lords")
        .unwrap();
    let ids = ["BG_LOE_077", "BG26_ICC_901", "BG37_318", "BG37_012"];
    let make_card = |i: usize| {
        let mut c = card(i as u32 + 1, ids[i]);
        let face = &db.faces[ids[i]];
        let (a, h) = face.stats.unwrap();
        c.attack = Some(a);
        c.health = Some(h);
        c.tavern_tier = Some(face.tier);
        c
    };
    let offers = [make_card(0), make_card(1), make_card(2)];
    let mut s = state();
    let mut dragon = make_card(3);
    dragon.slot = 1;
    dragon.race = Some("DRAGON".into());
    s.board.push(dragon);
    s.actions.hand_minions.push(make_card(0));
    s.hand_triples.push(11);
    let plan =
        crate::planner::evaluate_offers(&s, &[b], Some(&b.title), Some(&offers), |_| true, |_| "");
    assert_eq!(plan.focus.role(&offers[1]), Role::MissingCore);
    for lang in [Language::Russian, Language::English] {
        i18n::set(lang);
        let suffix = tr!("ru", "en");
        let report = discovery::analyze(&offers, &s, &plan.focus, None, None, Some(&db));
        assert_eq!(report.pick, Some(2));
        assert_eq!(report.rows[1].linked, [&s.board[0]]);
        let rects = RowLayout::discover_default()
            .placements(
                Rect::from_min_size(Pos2::ZERO, Vec2::new(1920., 1080.)),
                &offers,
            )
            .unwrap();
        preview::choice_labels(
            report
                .rows
                .iter()
                .zip(rects)
                .map(|(r, rect)| {
                    (
                        marker(r, report.pick, rect.height() < 36.),
                        rect.height().round() as i32,
                    )
                })
                .collect(),
            156,
            &format!("target/discover-labels-{suffix}.jpg"),
        );
        for view in ["quick", "hover", "compare"] {
            let ctx = egui::Context::default();
            hud::install(&ctx);
            let mut art = Art::new(Some(dir.clone()));
            art.catalogue = Some(db.clone());
            art.russian = !i18n::english();
            for id in ids {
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
                art: &art,
                report: discovery::analyze(&offers, &s, &plan.focus, None, None, Some(&db)),
                name: &|c| {
                    db.localized_name(c.card_id.as_deref().unwrap())
                        .unwrap()
                        .to_owned()
                },
                snapshot: &s,
                build: plan.focus.title.as_deref(),
                pinned: plan.focus.title.as_ref() == Some(&b.title),
            };
            preview::hero_image(
                &ctx,
                if view == "compare" { 3 } else { 1 },
                &|ui| {
                    if view == "compare" {
                        page.compare(ui, None)
                    } else {
                        hud::phase_heading(
                            ui,
                            tr!("Раскопка", "Discover"),
                            hud::ornament::Glyph::Cards,
                            GREEN,
                        );
                        page.quick(ui, (view == "hover").then_some(2), true);
                        hud::phase_keys(ui, &[("3", tr!("Все варианты", "All options"))]);
                    }
                },
                &format!("target/discover-{view}-{suffix}.jpg"),
            );
        }
    }
}

fn effects() -> crate::hero_stats::Aliases {
    let mut db: crate::hero_stats::Aliases =
        serde_json::from_str(r#"{"skins":{},"names":{}}"#).unwrap();
    for (id, text) in [
        ("BG26_ICC_901", "Your end of turn effects trigger twice."),
        (
            "BG37_012",
            "At the end of your turn, get a random Chromadrake.",
        ),
        ("BG_LOE_077", "Your Battlecries trigger twice."),
        ("BG34_636t", "Battlecry: Give your other Dragons +1/+3."),
    ] {
        db.faces.insert(
            id.into(),
            crate::hero_stats::CardFace {
                name: id.into(),
                tier: 5,
                text: text.into(),
                tribe: String::new(),
                stats: None,
                price: None,
                health_price: false,
            },
        );
    }
    db
}

#[test]
fn repeat_effects_need_evidence_and_do_not_stack() {
    let mut db = effects();
    let offers = [
        card(1, "BG26_ICC_901"),
        card(2, "BG_LOE_077"),
        card(3, "BG34_636t"),
    ];
    let mut s = state();
    let mut dragon = card(4, "BG37_012");
    dragon.race = Some("DRAGON".into());
    s.board.push(dragon);
    s.actions.hand_minions.push(card(5, "BG34_636t"));
    let report = discovery::analyze(&offers, &s, &Focus::default(), None, None, Some(&db));
    assert_eq!(report.rows[0].linked, [&s.board[0]]);
    assert_eq!(report.rows[1].linked, [&s.actions.hand_minions[0]]);
    assert_eq!(report.rows[2].linked, [&s.board[0]]);
    db.faces.get_mut("BG37_012").unwrap().text.clear();
    assert!(
        discovery::analyze(&offers, &s, &Focus::default(), None, None, Some(&db)).rows[0]
            .linked
            .is_empty()
    );
    s.board.push(card(6, "BG26_ICC_901_G"));
    s.board.push(card(7, "TB_BaconUps_045"));
    let db = effects();
    let report = discovery::analyze(&offers, &s, &Focus::default(), None, None, Some(&db));
    assert!(report.rows[..2].iter().all(|r| r.linked.is_empty()));
}

#[test]
fn only_immediately_useful_missing_core_beats_small_off_plan_triple() {
    let db = effects();
    let core = "BG26_ICC_901";
    let build = crate::compositions::Build {
        title: "Test".into(),
        core: vec![core.into()],
        card_ids: [(core.into(), core.into())].into(),
        guide: None,
        description: None,
        tier: None,
        difficulty: None,
        race: None,
        commit: vec![],
        synergy: vec![],
    };
    let mut offers = [card(1, "OTHER"), card(2, core)];
    offers[0].tavern_tier = Some(1);
    let mut s = state();
    s.tier = Some(3);
    s.hand_triples = vec![11, 11];
    let pick = |s: &RecruitSnapshot| {
        let plan = crate::planner::evaluate_offers(
            s,
            &[&build],
            Some("Test"),
            Some(&offers),
            |_| true,
            |_| "",
        );
        discovery::analyze(&offers, s, &plan.focus, None, None, Some(&db)).pick
    };
    assert_eq!(pick(&s), Some(1));
    s.board.push(card(3, "BG37_012"));
    assert_eq!(pick(&s), Some(2));
    s.tier = Some(4);
    assert_eq!(pick(&s), Some(1));
    s.tier = Some(3);
    s.board.extend((4..=9).map(|i| card(i, "X")));
    assert_eq!(pick(&s), Some(1));
}
