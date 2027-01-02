use super::*;
#[test]
fn period_uses_seven_calendar_days_and_excludes_undated_games() {
    let mut game = super::super::tests::sample();
    let today = game.day().unwrap();
    assert!(Period::Today.includes(&game, today));
    assert!(Period::Week.includes(&game, today + time::Duration::days(6)));
    assert!(!Period::Week.includes(&game, today + time::Duration::days(7)));
    assert!(!Period::Week.includes(&game, today - time::Duration::days(1)));
    game.session.clear();
    assert!(!Period::Today.includes(&game, today));
    assert!(Period::All.includes(&game, today));
}

#[test]
fn missing_results_and_unverified_decisions_do_not_count() {
    let mut r = super::super::tests::sample();
    let mut stats = Stats::default();
    for p in [None, Some(7), Some(2), Some(5), None] {
        r.place = p;
        stats.add(&r);
    }
    assert_eq!((stats.best, stats.places, stats.top), (Some(2), 3, 1));
    let mut e:episode::Episode=serde_json::from_value(serde_json::json!({
        "moment":0,"gold":3,"tier":2,"board":[],"picked":0,
        "choices":[{"kind":"Roll","name":"A","cost":1,"reason":""},{"kind":"Buy","name":"B","cost":3,"reason":""}]
    })).unwrap();
    assert!(!coach::playable(&e));
    e.rules = coach::VERSION;
    assert!(coach::playable(&e));
    e.picked = 2;
    assert!(!coach::playable(&e));
    e.picked = 0;
    e.choices.pop();
    assert!(!coach::playable(&e));
}

fn frame(
    ctx: &egui::Context,
    h: &mut History,
    art: &Art,
    size: egui::Vec2,
    events: Vec<egui::Event>,
    font_size: u8,
) -> egui::FullOutput {
    ctx.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().inner_margin(16).fill(hud::BACKGROUND))
                .show(ctx, |ui| {
                    hud::style(
                        ui,
                        &crate::settings::Settings {
                            font_size,
                            ..Default::default()
                        },
                        1.,
                    );
                    ui.spacing_mut().item_spacing = egui::vec2(8., 8.);
                    crate::companion::heading(ui, tr!("История", "History"));
                    let width = ui.available_width();
                    egui::ScrollArea::vertical()
                        .id_salt(h.scroll_key())
                        .show(ui, |ui| {
                            h.show(ui, art, &[]);
                            assert!(
                                ui.min_rect().width() <= width + 1.,
                                "page {} width {} > {width}",
                                h.page,
                                ui.min_rect().width()
                            );
                        });
                });
        },
    )
}

#[test]
fn grouped_drilldown_and_turn_navigation_return_to_the_same_list() {
    let ctx = egui::Context::default();
    hud::install(&ctx);
    let art = Art::new(None);
    let mut h = History::default();
    let mut r = super::super::tests::sample();
    r.reviews.push(Turn::partial(5, vec![]));
    Arc::make_mut(&mut h.data).add(r, &[]);
    let saved = serde_json::to_vec(h.data.as_ref()).unwrap();
    let mut click = |label: &str| {
        let mut point = None;
        for pressed in [None, Some(true), Some(false)] {
            let mut input = vec![];
            if let Some(pressed) = pressed {
                let pos = point.unwrap();
                input.push(egui::Event::PointerMoved(pos));
                input.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                });
            }
            let out = frame(&ctx, &mut h, &art, egui::vec2(840., 780.), input, 15);
            if pressed.is_none() {
                point = out.shapes.iter().find_map(|shape| match &shape.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        Some(t.pos + t.galley.size() * 0.5)
                    }
                    _ => None,
                });
                assert!(point.is_some(), "missing {label}");
            }
        }
        (
            h.page,
            h.browser.group.is_some(),
            h.browser.review.is_some(),
        )
    };
    for (index, label) in [(1, "Герои"), (2, "Сборки")] {
        assert_eq!(click(label), (index, false, false));
        assert_eq!(click("Партии (1) →"), (index, true, false));
        assert_eq!(click("Разобрать партию"), (index, true, true));
        click("5");
        click("Последний стол");
        assert_eq!(click("← Назад"), (index, true, false));
        assert_eq!(click("← К списку"), (index, false, false));
    }
    assert_eq!(saved, serde_json::to_vec(h.data.as_ref()).unwrap());
}

#[test]
fn localized_pages_fit_a_narrow_window() {
    let mut r = super::super::tests::sample();
    r.hero = "Длинное имя выбранного героя для проверки переноса".into();
    r.composition = "Длинное название выбранной сборки для проверки переноса".into();
    let mut h = History::default();
    Arc::make_mut(&mut h.data).add(r, &[]);
    let art = Art::new(None);
    let ctx = egui::Context::default();
    hud::install(&ctx);
    for locale in [i18n::Language::English, i18n::Language::Russian] {
        i18n::set(locale);
        for page in 0..4 {
            h.page = page;
            let _ = frame(&ctx, &mut h, &art, egui::vec2(405., 520.), vec![], 19);
        }
        h.browser.review = Some(Review::new(h.data.games.keys().next().unwrap(), 4));
        let _ = frame(&ctx, &mut h, &art, egui::vec2(405., 520.), vec![], 19);
        h.browser.review = None;
    }
}

#[test]
#[ignore = "read-only local history and cached portraits"]
fn export_history_preview() {
    let read = |var| fs::read(std::env::var_os(var).unwrap()).unwrap();
    let path = PathBuf::from(std::env::var_os("HS_BG_TEST_PORTRAITS").unwrap());
    let db: Arc<crate::hero_stats::Aliases> =
        Arc::new(serde_json::from_slice(&read("HS_BG_TEST_NAMES")).unwrap());
    i18n::catalogue(Some(&db));
    let mut data: Book = serde_json::from_slice(&read("HS_BG_TEST_HISTORY")).unwrap();
    let cached = |id: &str| crate::art::valid(id) && path.join(format!("card-{id}.jpg")).is_file();
    data.games.retain(|_, r| {
        cached(&r.hero_id)
            && r.board
                .iter()
                .all(|c| c.card_id.as_deref().is_some_and(cached))
    });
    let ids: std::collections::BTreeSet<_> = data
        .games
        .values()
        .flat_map(|r| {
            std::iter::once(r.hero_id.clone())
                .chain(r.board.iter().filter_map(|c| c.card_id.clone()))
        })
        .collect();
    let (key, turn) =
        data.games
            .iter()
            .rev()
            .find_map(|(id, r)| {
                (r.board.len() == 7).then_some(())?;
                let t = r.reviews.iter().rev().find(|t| {
                    review::topic(t).is_some() && t.episodes.iter().any(coach::playable)
                })?;
                Some((id.clone(), t.turn))
            })
            .unwrap();
    let mut h = History::default();
    h.data = Arc::new(data);
    for (name, page) in [
        ("games", 0),
        ("review", 0),
        ("heroes", 1),
        ("builds", 2),
        ("coach", 3),
    ] {
        h.page = page;
        h.browser = Browser::default();
        if name == "games" {
            h.browser.expanded = h.data.games.keys().next_back().cloned();
        }
        if name == "review" {
            h.browser.review = Some(Review::new(&key, turn));
        }
        let ctx = egui::Context::default();
        hud::install(&ctx);
        let mut art = Art::new(Some(path.clone()));
        art.russian = true;
        art.catalogue = Some(db.clone());
        for _ in 0..250 {
            art.poll(&ctx);
            if ids.iter().filter(|id| art.texture(id).is_some()).count() == ids.len() {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        let size = egui::vec2(850., 738.);
        let out = frame(&ctx, &mut h, &art, size, vec![], 15);
        crate::native_markers::preview::rasterize(
            &ctx,
            out,
            egui::Rect::from_min_size(egui::Pos2::ZERO, size),
        )
        .save(format!("target/history-{name}.png"))
        .unwrap();
    }
}
