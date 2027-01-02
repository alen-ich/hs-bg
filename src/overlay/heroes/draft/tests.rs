use super::*;
use std::collections::BTreeMap;

fn draft() -> Draft<'static> {
    let rows = [
        (4.21, 57., 12.),
        (4.08, 55., 16.),
        (4.36, 51., 15.),
        (4.57, 48., 10.),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (avg, top4, first))| Offer {
        slot: i as u32 + 1,
        name: format!("Hero {}", i + 1),
        hero: None,
        stats: Placement {
            avg: Some(avg),
            top4: Some(top4),
            first: Some(first),
            ..Default::default()
        },
    })
    .collect();
    Draft {
        rows,
        comparable: true,
        verified: true,
    }
}

#[test]
fn ranking_uses_distinct_leaders_and_suppresses_visible_ties() {
    let mut d = draft();
    assert_eq!(d.recommended(), Some(2));
    assert_eq!(d.marker(&d.rows[1]).accent, Accent::Buy);
    assert_eq!(d.marker(&d.rows[0]).accent, Accent::Bundle);
    assert_eq!(d.leader(Metric::First, false), Some(2));
    d.rows.truncate(2);
    d.rows[0].stats.avg = Some(4.081);
    assert_eq!(d.average(), None);
    d.rows[1].stats.top4 = Some(57.1);
    assert_eq!(d.leader(Metric::Top4, false), None);
    d.rows[1].stats.avg = Some(4.8);
    assert_eq!(d.recommended(), Some(1));
}

#[test]
fn no_highlight_on_partial_sources_or_unknown_patch() {
    let mut d = draft();
    d.comparable = false;
    assert!(d.rows.iter().all(|r| d.marker(r).accent == Accent::Neutral));
    d.comparable = true;
    d.verified = false;
    assert_eq!(d.recommended(), None);
    d.verified = true;
    d.rows[3].stats = Placement::default();
    let game = Rect::from_min_size(Pos2::ZERO, Vec2::new(1600., 900.));
    let plates = d.markers(game);
    assert_eq!(plates.len(), 4);
    assert!(plates.iter().all(|(_, m)| m.accent == Accent::Neutral));
    assert_eq!(plates[3].1.title, "Нет рейтинга");
    assert!(plates[1].1.detail.contains(&crate::i18n::place(4.08)));
    assert_eq!(d.recommended(), None);
    assert_eq!(d.leader(Metric::Top4, false), None);
}

#[test]
fn only_confirmed_absence_overrides_the_average_pick() {
    let stats: HeroStats = serde_json::from_value(serde_json::json!({
        "hero_id":"BG26_HERO_101","hero_power":{"id":"BG26_HERO_101p"}
    }))
    .unwrap();
    for present in [None, Some(true), Some(false)] {
        let mut lobby = BTreeMap::new();
        if let Some(v) = present {
            lobby.insert("PIRATE".into(), v);
        }
        let mut d = draft();
        d.rows[1].hero = Some(HeroContext {
            stats: &stats,
            power_id: Some("BG26_HERO_101p"),
            lobby: &lobby,
            detail: None,
        });
        assert_eq!(d.average(), Some(2));
        assert_eq!(
            d.recommended(),
            Some(if present == Some(false) { 1 } else { 2 })
        );
    }
}

#[test]
fn four_rows_fit_the_narrow_hud_even_without_plates() {
    let art = Art::new(None);
    for width in [148., 202., 310.] {
        let ctx = egui::Context::default();
        hud::install(&ctx);
        let mut d = draft();
        d.rows[1].name = "Капитан Др-р-робитель".into();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let r = ui
                    .vertical(|ui| {
                        ui.set_width(width);
                        hud::style(
                            ui,
                            &Default::default(),
                            if width < 250. { 0.65 } else { 1. },
                        );
                        d.quick(ui, &art, None, false, &[]);
                    })
                    .response
                    .rect;
                assert!(r.width() <= width + 1. && r.height() < 550., "{r:?}");
            });
        });
    }
}

#[test]
#[ignore = "requires cached hero and minion portraits"]
fn export_hero_draft() {
    use crate::{
        i18n::{self, Language},
        native_markers::preview,
    };
    let dir = std::path::PathBuf::from(std::env::var_os("HS_BG_TEST_PORTRAITS").unwrap());
    let db: crate::hero_stats::Aliases = serde_json::from_slice(
        &std::fs::read(std::env::var_os("HS_BG_TEST_NAMES").unwrap()).unwrap(),
    )
    .unwrap();
    let db = std::sync::Arc::new(db);
    i18n::catalogue(Some(&db));
    let builds = guides::bundled(&db, "37.2");
    let powers: serde_json::Value =
        serde_json::from_str(include_str!("../../../tavern_compass/powers-258741.json")).unwrap();
    let ids = [
        "TB_BaconShop_HERO_36",
        "BG26_HERO_101",
        "TB_BaconShop_HERO_16",
        "TB_BaconShop_HERO_52",
    ];
    let heroes = ids.map(|id| {
        serde_json::from_value::<HeroStats>(
            serde_json::json!({"hero_id":id,"hero_power":powers[id]}),
        )
        .unwrap()
    });
    let lobby = ["PIRATE", "UNDEAD", "DRAGON", "MECHANICAL", "ELEMENTAL"]
        .map(|t| (t.into(), true))
        .into_iter()
        .collect();
    let mut detail = crate::hero_advice::HeroAdvice::default();
    detail.curves.push(crate::hero_advice::CurvePoint {
        turn: 2,
        recommended_tavern_tier: 2,
        pct_at_tier: 76.,
        num_games: 200,
    });
    for lang in [Language::Russian, Language::English] {
        i18n::set(lang);
        let mut d = draft();
        for (r, h) in d.rows.iter_mut().zip(&heroes) {
            r.name = i18n::card(&h.hero_id, &db.names[&h.hero_id]);
            r.hero = Some(HeroContext {
                stats: h,
                detail: Some(&detail),
                power_id: Some(&h.hero_power.as_ref().unwrap().id),
                lobby: &lobby,
            });
        }
        let options = recommendations(&builds, d.rows[1].hero.as_ref().unwrap());
        assert_eq!(options.len(), 2);
        let suffix = tr!("ru", "en");
        preview::hero_labels(
            d.rows.iter().map(|r| d.marker(r)).collect(),
            &format!("target/heroes-labels-{suffix}.jpg"),
        );
        let mut faces = ids.to_vec();
        for o in &options {
            faces.extend(o.build.core.iter().filter_map(|k| o.build.id(k)));
        }
        for view in ["quick", "hover", "compare"] {
            let ctx = egui::Context::default();
            hud::install(&ctx);
            let mut art = Art::new(Some(dir.clone()));
            for id in &faces {
                assert!(dir.join(format!("card-{id}.jpg")).exists());
                art.texture(id);
            }
            for _ in 0..300 {
                art.poll(&ctx);
                if faces.iter().all(|id| art.texture(id).is_some()) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(faces.iter().all(|id| art.texture(id).is_some()));
            preview::hero_image(
                &ctx,
                if view == "compare" { 3 } else { 1 },
                &|ui| {
                    if view == "compare" {
                        d.overview(ui, &art);
                    } else {
                        hud::phase_heading(
                            ui,
                            tr!("Выбор героя", "Hero selection"),
                            hud::ornament::Glyph::Heart,
                            GOLD,
                        );
                        d.quick(ui, &art, (view == "hover").then_some(2), true, &options);
                    }
                },
                &format!("target/heroes-{view}-{suffix}.jpg"),
            );
        }
    }
}

#[test]
fn match_panel_stays_outside_hero_plates_and_portraits() {
    for [w, h] in [[1280, 720], [1600, 900], [1920, 1080], [2560, 1080]] {
        let game = Rect::from_min_size(Pos2::ZERO, Vec2::new(w as f32, h as f32));
        for n in [2, 4] {
            let mut d = draft();
            d.rows.truncate(n);
            let plates = d.markers(game);
            for right in [false, true] {
                for dpi in [1., 1.25, 1.5] {
                    let rail = panel_rail(game, &plates, right, dpi).unwrap();
                    let scale = panel_scale(100, rail.width());
                    if w >= 1600 && dpi == 1. {
                        assert!(scale >= 0.65);
                    }
                    if scale >= 0.65 {
                        assert!(WIDTH * scale + 22. <= rail.width() + 0.01);
                    }
                    for (plate, _) in &plates {
                        let offer = plate.union(portrait_rect(game, *plate));
                        if right {
                            assert!(rail.left() * dpi > offer.right());
                        } else {
                            assert!(rail.right() * dpi < offer.left());
                        }
                    }
                }
            }
        }
    }
}
