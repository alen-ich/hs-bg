//! Off-screen design checks. No input, screen capture or game session needed.
use super::*;
use crate::hud;
use eframe::egui::{self, pos2, vec2};
use image::RgbImage;
use std::collections::HashMap;

pub(super) fn example_odds() -> MarkerSpec {
    MarkerSpec {
        kind: Kind::Odds {
            values: [68, 9, 23],
            partial: true,
            impact: Some([
                crate::battle::Impact {
                    damage_tenths: Some([84; 2]),
                    lethal_tenths: Some([143; 2]),
                },
                crate::battle::Impact {
                    damage_tenths: Some([22; 2]),
                    lethal_tenths: Some([12; 2]),
                },
            ]),
        },
        x: 0,
        y: 0,
        width: 480,
        height: 82,
        icons: vec![],
        marker: Marker {
            title: tr!("Бой 10", "Fight 10").into(),
            detail: String::new(),
            accent: Accent::Neutral,
        },
    }
}
pub(super) fn marker_image(spec: &MarkerSpec) -> RgbImage {
    let mut dc = MarkerWindow::paint(spec).unwrap();
    let pixels = dc.pixels().unwrap();
    image::RgbImage::from_fn(spec.width as u32, spec.height as u32, |x, y| {
        let [b, g, r, a] = pixels[(y * spec.width as u32 + x) as usize];
        let over = |v: u8, bg: u16| v + (bg * u16::from(255 - a) / 255) as u8;
        image::Rgb([over(r, 13), over(g, 14), over(b, 17)])
    })
}

pub(super) fn save(image: &RgbImage, path: &str) {
    let out = std::fs::File::create(path).unwrap();
    image::codecs::jpeg::JpegEncoder::new_with_quality(out, 100)
        .encode_image(image)
        .unwrap();
}

#[test]
#[ignore = "needs cached ribbon portraits and a bilingual catalogue"]
fn export_pinned_ribbon() {
    use crate::{
        planner::{Piece, Plan, Progress, State},
        widgets::{Layout, Scene},
        windows::ClientBounds,
    };
    let db = std::fs::read(std::env::var_os("HS_BG_TEST_NAMES").unwrap()).unwrap();
    let dir = std::path::PathBuf::from(std::env::var_os("HS_BG_TEST_PORTRAITS").unwrap());
    let mut art = crate::art::Art::new(Some(dir.clone()));
    art.russian = true;
    art.catalogue = Some(Arc::new(serde_json::from_slice(&db).unwrap()));
    let ids = ["BG25_010", "BG34_692", "BG33_825", "BG33_823"];
    for id in ids {
        assert!(dir.join(format!("card-{id}.jpg")).is_file());
        art.texture(id);
    }
    let ctx = egui::Context::default();
    for _ in 0..100 {
        art.poll(&ctx);
        if ids.iter().all(|id| art.texture(id).is_some()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let plan = Plan {
        pinned: Some(Progress {
            held_behind_substitute: 0,
            title: "Нежить - APM".into(),
            pieces: ids
                .into_iter()
                .map(|id| Piece {
                    name: art.display(Some(id)).unwrap().name.clone(),
                    state: State::Missing,
                    id: Some(id.into()),
                })
                .collect(),
        }),
        ..Default::default()
    };
    let scene = Scene {
        layout: &Layout::default(),
        plan: &plan,
        art: &art,
        enemy: None,
        preview: false,
    };
    for (step, [w, h]) in [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440]]
        .into_iter()
        .enumerate()
    {
        let game = ClientBounds::for_test([0, 0], [w, h]);
        let panel = game.fit_panel([w - w / 9, 16], [w / 9, h / 2]);
        let specs = scene.place(&ctx, game, panel, &[], None, None);
        let pin = &specs[0];
        assert!(pin.icons.iter().all(|i| i.bitmap.is_some()));
        let cursor = [pin.x + pin.width / 8, pin.y + pin.height / 2];
        let mut hovered = vec![];
        for time in [step as f64, step as f64 + 0.5] {
            let _ = ctx.run(
                egui::RawInput {
                    time: Some(time),
                    ..Default::default()
                },
                |ctx| {
                    hovered = scene.place(ctx, game, panel, &[], Some(cursor), None);
                },
            );
        }
        let zoom = hovered.iter().find(|s| s.kind == Kind::Zoom).unwrap();
        let effect = hovered
            .iter()
            .find(|s| matches!(s.kind, Kind::Effect { opacity: 255 }))
            .unwrap();
        let mut image = RgbImage::from_pixel(
            (pin.width + zoom.width + 14) as u32,
            pin.height.max(zoom.height + effect.height + 5) as u32,
            image::Rgb([13, 14, 17]),
        );
        image::imageops::replace(&mut image, &marker_image(&hovered[0]), 0, 0);
        image::imageops::replace(
            &mut image,
            &marker_image(zoom),
            i64::from(pin.width) + 14,
            0,
        );
        image::imageops::replace(
            &mut image,
            &marker_image(effect),
            i64::from(pin.width) + 14,
            i64::from(zoom.height) + 5,
        );
        save(&image, &format!("target/pinned-{w}.jpg"));
    }
}

#[test]
#[ignore = "needs cached card art and a bilingual catalogue"]
fn export_card_faces() {
    let db: crate::hero_stats::Aliases = serde_json::from_slice(
        &std::fs::read(std::env::var_os("HS_BG_TEST_NAMES").unwrap()).unwrap(),
    )
    .unwrap();
    let dir = std::path::PathBuf::from(std::env::var_os("HS_BG_TEST_PORTRAITS").unwrap());
    let ids = [
        "BG37_006",
        "BG29_611",
        "BG25_354",
        "BG37_008",
        "BG_BOT_911",
        "BG28_503",
        "BG37_019",
        "BG25_016",
        "BG37_Giant_816",
        "BG37_Giant_900",
        "BG_CFM_315t",
        "BG37_180",
    ];
    let ctx = egui::Context::default();
    let mut art = crate::art::Art::new(Some(dir.clone()));
    art.catalogue = Some(Arc::new(db));
    for id in ids {
        assert!(dir.join(format!("card-{id}.jpg")).is_file());
        art.texture(id);
    }
    for _ in 0..100 {
        art.poll(&ctx);
        if ids.iter().all(|id| art.texture(id).is_some()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    for russian in [true, false] {
        art.russian = russian;
        crate::i18n::set(if russian {
            crate::i18n::Language::Russian
        } else {
            crate::i18n::Language::English
        });
        let backdrop = image::Rgb([13, 14, 17]);
        let mut sheet = RgbImage::from_pixel(924, 1995, backdrop);
        for (i, id) in ids.into_iter().enumerate() {
            let face = art.preview(Some(id)).unwrap();
            let panel = |top: i32, h: i32| {
                RgbImage::from_fn(FACE_W as u32, h as u32, |x, y| {
                    let k = ((y + top as u32) * FACE_W as u32 + x) as usize * 4;
                    let channel = |n: usize| {
                        face.pixels[k + 2 - n]
                            + (u16::from(backdrop[n]) * u16::from(255 - face.pixels[k + 3]) / 255)
                                as u8
                    };
                    image::Rgb([channel(0), channel(1), channel(2)])
                })
            };
            let card = panel(0, face.card_h);
            let effect = panel(face.card_h, face.effect_h);
            let mut image = RgbImage::from_pixel(
                FACE_W as u32,
                (face.card_h + 5 + face.effect_h) as u32,
                backdrop,
            );
            image::imageops::replace(&mut image, &card, 0, 0);
            image::imageops::replace(&mut image, &effect, 0, i64::from(face.card_h) + 5);
            if russian && i == 0 {
                save(&image, "target/card-napper.jpg");
                let area = egui::Rect::from_min_size(pos2(0., 0.), vec2(584., face.card_h as f32));
                let anchor = egui::Rect::from_min_size(pos2(-56., 0.), vec2(48., 48.));
                let r = crate::card_hover::place(area, anchor, &[], Some(&face), 0.)
                    .unwrap()
                    .effect
                    .unwrap();
                let mut side = RgbImage::from_pixel(584, face.card_h as u32, backdrop);
                image::imageops::replace(&mut side, &card, 0, 0);
                image::imageops::replace(&mut side, &effect, r.left() as i64, r.top() as i64);
                save(&side, "target/card-side.jpg");
            }
            image::imageops::replace(
                &mut sheet,
                &image,
                15 + (i as i64 % 3) * 303,
                15 + (i as i64 / 3) * 495,
            );
        }
        save(
            &sheet,
            if russian {
                "target/cards-ru.jpg"
            } else {
                "target/cards-en.jpg"
            },
        );
    }
}

// Rasterize egui's actual clipped meshes on a headless test runner.
enum Panel<'a> {
    Match(&'a crate::art::Art),
    Tab(usize, &'a dyn Fn(&mut egui::Ui)),
    Heroes(usize, &'a dyn Fn(&mut egui::Ui)),
    Plan(&'a hud::plan::Route, &'a hud::plan::Route),
    Sales(&'a hud::sales::Advice),
}

pub(crate) fn build_image(ctx: &egui::Context, draw: &dyn Fn(&mut egui::Ui), path: &str) {
    let page = |ui: &mut egui::Ui| {
        hud::turn_header(ui, 9, Some(4));
        draw(ui);
    };
    save(&panel_image(Panel::Tab(2, &page), ctx), path);
}

pub(crate) fn match_image(ctx: &egui::Context, draw: &dyn Fn(&mut egui::Ui), path: &str) {
    save(&panel_image(Panel::Tab(1, draw), ctx), path);
}

pub(crate) fn position_image(ctx: &egui::Context, draw: &dyn Fn(&mut egui::Ui), path: &str) {
    save(&panel_image(Panel::Tab(3, draw), ctx), path);
}

pub(crate) fn guide_image(specs: &[MarkerSpec], path: &str) {
    let left = specs.iter().map(|m| m.x).min().unwrap() - 4;
    let top = specs.iter().map(|m| m.y).min().unwrap() - 4;
    let w = specs.iter().map(|m| m.x + m.width).max().unwrap() - left + 4;
    let h = specs.iter().map(|m| m.y + m.height).max().unwrap() - top + 4;
    let mut img = RgbImage::from_pixel(w as u32, h as u32, image::Rgb([13, 14, 17]));
    for spec in specs {
        image::imageops::replace(
            &mut img,
            &marker_image(spec),
            i64::from(spec.x - left),
            i64::from(spec.y - top),
        );
    }
    save(&img, path);
}

pub(crate) fn hero_image(
    ctx: &egui::Context,
    tab: usize,
    draw: &dyn Fn(&mut egui::Ui),
    path: &str,
) {
    save(&panel_image(Panel::Heroes(tab, draw), ctx), path);
}

pub(crate) fn hero_labels(labels: Vec<Marker>, path: &str) {
    choice_labels(labels.into_iter().map(|m| (m, 40)).collect(), 208, path);
}

pub(crate) fn choice_labels(labels: Vec<(Marker, i32)>, width: i32, path: &str) {
    let pitch = width + 4;
    let height = labels.iter().map(|(_, h)| *h).max().unwrap_or(40) + 6;
    let mut image = RgbImage::from_pixel(
        pitch as u32 * labels.len() as u32,
        height as u32,
        image::Rgb([13, 14, 17]),
    );
    for (i, (marker, h)) in labels.into_iter().enumerate() {
        if marker.title.is_empty() && marker.detail.is_empty() {
            continue;
        }
        let spec = MarkerSpec {
            kind: Kind::Standard,
            x: 0,
            y: 0,
            width,
            height: h,
            icons: vec![],
            marker,
        };
        image::imageops::replace(
            &mut image,
            &marker_image(&spec),
            i as i64 * i64::from(pitch) + 2,
            i64::from((height - h) / 2),
        );
    }
    save(&image, path);
}

fn panel_image(panel: Panel<'_>, ctx: &egui::Context) -> RgbImage {
    let mut bounds = egui::Rect::NOTHING;
    let output = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                ui.set_width(332.);
                bounds = ui
                    .vertical(|ui| {
                        hud::panel(ui, 90, |ui| {
                            ui.set_width(310.);
                            hud::style(ui, &Default::default(), 1.);
                            hud::tabs(
                                ui,
                                [
                                    (1, tr!("Матч", "Match")),
                                    (2, tr!("Сборки", "Builds")),
                                    (
                                        3,
                                        if matches!(panel, Panel::Heroes(..)) {
                                            tr!("Обзор", "Details")
                                        } else {
                                            tr!("План", "Plan")
                                        },
                                    ),
                                    (4, tr!("Продажа", "Sell")),
                                ],
                                match panel {
                                    Panel::Tab(tab, _) | Panel::Heroes(tab, _) => tab,
                                    Panel::Plan(..) => 3,
                                    Panel::Sales(_) => 4,
                                    Panel::Match(_) => 1,
                                },
                                false,
                                1.,
                            );
                            let art = match panel {
                                Panel::Tab(_, draw) | Panel::Heroes(_, draw) => return draw(ui),
                                Panel::Plan(main, other) => {
                                    hud::turn_header(ui, 7, Some(7));
                                    return main.show(
                                        ui,
                                        Some(other),
                                        main.difference(other).as_deref(),
                                    );
                                }
                                Panel::Sales(sales) => {
                                    hud::tavern_turn(ui, 6);
                                    return sales.show(ui);
                                }
                                Panel::Match(art) => art,
                            };
                            hud::tavern_turn(ui, 11);
                            hud::Action {
                                label: tr!("Купить №3", "Buy #3").into(),
                                title: crate::i18n::card("BGS_071", "Deflect-o-Bot"),
                                budget: Some((3, 5)),
                                card_id: Some("BGS_071".into()),
                                reasons: vec![],
                                color: hud::GREEN,
                            }
                            .show_brief(ui, art);
                        });
                        if !matches!(panel, Panel::Match(_)) {
                            return;
                        }
                        hud::bonus_panel(
                            ui,
                            &Default::default(),
                            310.,
                            1.,
                            &[
                                tr!("Бесплатных роллов 2", "Free refreshes 2").into(),
                                tr!("Спеллы +2/+2", "Spells +2/+2").into(),
                            ],
                        );
                    })
                    .response
                    .rect;
            });
    });
    assert!(bounds.width() <= 333.);
    rasterize(ctx, output, bounds)
}

pub(crate) fn rasterize(
    ctx: &egui::Context,
    output: egui::FullOutput,
    bounds: egui::Rect,
) -> RgbImage {
    use egui::epaint::{ImageData, Primitive};
    let textures = output
        .textures_delta
        .set
        .into_iter()
        .map(|(id, t)| {
            assert!(t.pos.is_none());
            let [w, h] = t.image.size();
            let pixels = match t.image {
                ImageData::Color(c) => c.pixels.clone(),
                ImageData::Font(f) => f.srgba_pixels(None).collect(),
            };
            (id, (w, h, pixels))
        })
        .collect::<HashMap<_, _>>();
    let mut img = RgbImage::from_pixel(
        bounds.width().ceil() as u32,
        bounds.height().ceil() as u32,
        image::Rgb([13, 14, 17]),
    );
    for cp in ctx.tessellate(output.shapes, output.pixels_per_point) {
        let Primitive::Mesh(m) = cp.primitive else {
            continue;
        };
        let (w, h, tex) = &textures[&m.texture_id];
        for idx in m.triangles() {
            let [a, b, c] = idx.map(|i| m.vertices[i as usize]);
            let r = egui::Rect::from_two_pos(a.pos, b.pos)
                .union(egui::Rect::from_pos(c.pos))
                .intersect(cp.clip_rect)
                .intersect(bounds);
            let cross = |a: egui::Vec2, b: egui::Vec2| a.x * b.y - a.y * b.x;
            let area = cross(b.pos - a.pos, c.pos - a.pos);
            if area.abs() < 0.00001 {
                continue;
            }
            for y in r.top().floor() as u32..r.bottom().ceil() as u32 {
                for x in r.left().floor() as u32..r.right().ceil() as u32 {
                    let p = pos2(x as f32, y as f32) + vec2(0.5, 0.5);
                    let u = cross(b.pos - p, c.pos - p) / area;
                    let v = cross(c.pos - p, a.pos - p) / area;
                    let z = 1. - u - v;
                    if u.min(v).min(z) < -0.00001 {
                        continue;
                    }
                    let uv = a.uv.to_vec2() * u + b.uv.to_vec2() * v + c.uv.to_vec2() * z;
                    let tx = (uv.x * *w as f32) as usize;
                    let ty = (uv.y * *h as f32) as usize;
                    let t = tex[ty.min(h - 1) * w + tx.min(w - 1)];
                    let channel = |i: usize| {
                        (a.color[i] as f32 * u + b.color[i] as f32 * v + c.color[i] as f32 * z)
                            * t[i] as f32
                            / 255.
                    };
                    let pixel = img.get_pixel_mut(x, y);
                    for i in 0..3 {
                        pixel[i] = (channel(i) + pixel[i] as f32 * (1. - channel(3) / 255.)) as u8;
                    }
                }
            }
        }
    }
    img
}

#[test]
#[ignore = "writes local turn plan previews"]
fn export_turn_plan_preview() {
    use crate::i18n::{self, Language};
    for lang in [Language::Russian, Language::English] {
        i18n::set(lang);
        let ctx = egui::Context::default();
        hud::install(&ctx);
        let (main, other) = hud::plan::tests::sample();
        let image = panel_image(Panel::Plan(&main, &other), &ctx);
        save(
            &image,
            tr!("target/turn-plan-ru.jpg", "target/turn-plan-en.jpg"),
        );
    }
}

#[test]
#[ignore = "writes local sales HUD previews"]
fn export_sales_preview() {
    use crate::i18n::{self, Language};
    for lang in [Language::Russian, Language::English] {
        i18n::set(lang);
        for sell in [true, false] {
            let ctx = egui::Context::default();
            hud::install(&ctx);
            let advice = hud::sales::tests::sample(sell);
            let image = panel_image(Panel::Sales(&advice), &ctx);
            let state = if sell { "sell" } else { "keep" };
            save(
                &image,
                &format!("target/sales-{state}-{}.jpg", tr!("ru", "en")),
            );
        }
    }
}

#[test]
#[ignore = "needs HS_BG_TEST_NAMES and a portrait cache or network access"]
fn export_overlay_preview() {
    let mut db: crate::hero_stats::Aliases = serde_json::from_slice(
        &std::fs::read(std::env::var_os("HS_BG_TEST_NAMES").unwrap()).unwrap(),
    )
    .unwrap();
    // The bundled catalogue predates Russian names. Use the sample's translations
    // when a clean runner has no localized cache. Never change the shipped file.
    for (id, name) in [
        ("BG37_Giant_171", "Хрономальный святитель"),
        ("BG35_883", "Балинда Каменный Очаг"),
        ("BG37_182", "Защитный механизм"),
        ("BGS_071", "Блокобот"),
        ("BG37_178", "Светогенератор"),
        ("BG20_HERO_280", "Куртрус Ливень Пепла"),
    ] {
        db.ru_names.entry(id.into()).or_insert_with(|| name.into());
    }
    let db = std::sync::Arc::new(db);
    crate::i18n::catalogue(Some(&db));
    for language in [
        crate::i18n::Language::English,
        crate::i18n::Language::Russian,
    ] {
        crate::i18n::set(language);
        assert_eq!(
            crate::i18n::name("Deflect-o-Bot"),
            tr!("Блокобот", "Deflect-o-Bot")
        );
        assert_eq!(
            crate::i18n::card("BG20_HERO_280", ""),
            tr!("Куртрус Ливень Пепла", "Kurtrus Ashfallen")
        );
        draw_preview();
    }
}
fn draw_preview() {
    let ctx = egui::Context::default();
    hud::install(&ctx);
    let ids = [
        (
            "BG37_Giant_171",
            "Timewarped Sanctifier",
            tr!("Замена", "Substitute"),
            Accent::Buy,
        ),
        (
            "BG35_883",
            "Balinda Stonehearth",
            tr!("В руке", "In hand"),
            Accent::Synergy,
        ),
        (
            "BG37_182",
            "Defense Mechanism",
            tr!("На столе", "On board"),
            Accent::Buy,
        ),
        (
            "BGS_071",
            "Deflect-o-Bot",
            tr!("Лавка №3", "Shop #3"),
            Accent::Bundle,
        ),
        (
            "BG37_178",
            "Light Generator",
            tr!("Ищем", "Looking"),
            Accent::Fit,
        ),
    ];
    let dir = std::path::PathBuf::from(std::env::var_os("HS_BG_TEST_PORTRAITS").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let mut art = crate::art::Art::new(Some(dir));
    for (id, ..) in ids {
        art.texture(id);
    }
    for _ in 0..1500 {
        art.poll(&ctx);
        if ids.iter().all(|(id, ..)| art.texture(id).is_some()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let icons = ids
        .into_iter()
        .map(|(id, name, status, accent)| Icon {
            id: Some(id.into()),
            tier: art.display(Some(id)).map_or(0, |c| c.tier),
            pin_state: None,
            highlighted: false,
            face: None,
            name: crate::i18n::card(id, name),
            status: status.into(),
            accent,
            initials: String::new(),
            effects: vec![],
            finish: None,
            bitmap: Some(art.bitmap(id).unwrap()),
        })
        .collect();
    let pinned = MarkerSpec {
        kind: Kind::Pinned {
            filled: 2,
            total: 5,
        },
        x: 0,
        y: 0,
        width: 660,
        height: 200,
        icons,
        marker: Marker {
            title: tr!("Механизмы · Божественный щит", "Mechs · Divine Shield").into(),
            detail: String::new(),
            accent: Accent::Fit,
        },
    };
    let panel = panel_image(Panel::Match(&art), &ctx);
    let mut img = RgbImage::from_pixel(1052, 410, image::Rgb([13, 14, 17]));
    let mut stamp = |x, y, s: &MarkerSpec| {
        image::imageops::replace(&mut img, &marker_image(s), x, y);
        [x, y, i64::from(s.width), i64::from(s.height)]
    };
    let combat = stamp(20, 20, &example_odds());
    let build = stamp(20, 130, &pinned);
    for (x, w, title, detail, accent) in [
        (
            20,
            148,
            tr!("КУПИТЬ", "BUY"),
            tr!("3 зол. · сборка", "3 gold · core"),
            Accent::Buy,
        ),
        (
            184,
            172,
            tr!("СИНЕРГИЯ", "SYNERGY"),
            tr!("Механизмы", "Mechs"),
            Accent::Synergy,
        ),
        (
            372,
            145,
            tr!("ПАРА", "PAIR"),
            tr!("До триплета 1", "1 to triple"),
            Accent::Pair,
        ),
        (
            533,
            147,
            tr!("Далее · Т5", "Next · T5"),
            tr!("Пираты 4", "Pirates 4"),
            Accent::Fit,
        ),
    ] {
        stamp(
            x,
            346,
            &MarkerSpec {
                kind: Kind::Standard,
                x: 0,
                y: 0,
                width: w,
                height: 44,
                icons: vec![],
                marker: Marker {
                    title: title.into(),
                    detail: detail.into(),
                    accent,
                },
            },
        );
    }
    assert!(panel.height() < img.height());
    let shop = [
        700,
        (img.height() - panel.height()) / 2,
        panel.width(),
        panel.height(),
    ];
    image::imageops::replace(&mut img, &panel, shop[0].into(), shop[1].into());
    let path = tr!(
        "target/overlay-preview.jpg",
        "target/overlay-preview-en.jpg"
    );
    save(&img, path);
    // Export the same bounds used to draw each localized panel.
    let layout = serde_json::json!({
        "size": [img.width(), img.height()], "shop": shop, "build": build, "combat": combat
    });
    std::fs::write(
        std::path::Path::new(path).with_extension("json"),
        layout.to_string(),
    )
    .unwrap();
}
