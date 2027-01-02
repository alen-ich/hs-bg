use super::*;
use crate::i18n;
use egui::{Context, Pos2, Rect};

#[test]
fn reset_one_section_in_the_active_profile_only() {
    let mut s = Settings {
        opacity: 56,
        show_shop_odds: false,
        ..Default::default()
    };
    s.switch(1);
    s.opacity = 35;
    s.strategy = false;
    s.show_odds = false;
    s.cleanup_power_logs = true;
    s.record_combats = false;
    s.widgets = Default::default();
    Section::Appearance.reset(&mut s);
    assert_eq!((s.opacity, s.hud_scale, s.counters), (90, 90, false));
    assert!(s.widgets.position_enabled());
    Section::Position.reset(&mut s);
    assert!(!s.widgets.position_enabled());
    assert!(!s.strategy && !s.show_odds && s.cleanup_power_logs && !s.record_combats);
    s.switch(0);
    assert_eq!(s.opacity, 56);
    assert!(s.widgets.position_enabled());
    Section::Combat.reset(&mut s);
    assert!(s.show_odds && s.show_shop_odds);
    assert!(s.cleanup_power_logs && !s.record_combats);
    s.switch(1);
    assert!(s.show_odds && !s.detailed_combat);
}

fn draw(ctx: &Context, page: Section, s: &mut Settings, bounds: Rect) -> egui::FullOutput {
    let mut prefs = Preferences {
        page,
        confirm: None,
    };
    ctx.run(
        egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(hud::BACKGROUND)
                        .inner_margin(egui::Margin::symmetric(22, 18)),
                )
                .show(ctx, |ui| {
                    hud::style(ui, s, 1.);
                    ui.spacing_mut().item_spacing = vec2(8., 8.);
                    companion::heading(ui, tr!("Настройки", "Settings"));
                    let width = ui.available_width();
                    prefs.show(ui, s, Status::default());
                    assert!(
                        ui.min_rect().width() <= width + 1.,
                        "{page:?} {} > {width}",
                        ui.min_rect().width()
                    );
                });
        },
    )
}

#[test]
fn pages_fit_narrow_and_wide_windows_without_mutating_existing_settings() {
    let ctx = Context::default();
    hud::install(&ctx);
    for language in [Language::Russian, Language::English] {
        i18n::set(language);
        for (w, h) in [(434., 420.), (700., 620.), (868., 700.)] {
            let bounds = Rect::from_min_size(Pos2::ZERO, vec2(w, h));
            for page in Section::ALL {
                let mut s = Settings {
                    language,
                    font_size: 19,
                    hud_scale: 130,
                    show_shop_odds: true,
                    timewarp_markers: true,
                    ..Default::default()
                };
                let before = s.clone();
                let _ = draw(&ctx, page, &mut s, bounds);
                assert_eq!(s, before);
            }
        }
    }
    i18n::set(Language::Russian);
}

#[test]
fn changing_profiles_cancels_reset_and_hidden_options_keep_their_value() {
    let ctx = Context::default();
    hud::install(&ctx);
    let mut prefs = Preferences::default();
    let mut s = Settings {
        show_shop_odds: true,
        ..Default::default()
    };
    let mut click = |label: &str| {
        let mut point = None;
        for pressed in [None, Some(true), Some(false)] {
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(856., 820.))),
                ..Default::default()
            };
            if let Some(pressed) = pressed {
                let pos = point.unwrap();
                input.events.push(egui::Event::PointerMoved(pos));
                input.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                });
            }
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    hud::style(ui, &s, 1.);
                    prefs.show(ui, &mut s, Status::default());
                });
            });
            if pressed.is_none() {
                point = out.shapes.iter().find_map(|shape| match &shape.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        Some(t.pos + t.galley.size() * 0.5)
                    }
                    _ => None,
                });
                assert!(point.is_some(), "Missing {label}");
            }
        }
        (
            prefs.page,
            s.profile,
            s.show_odds,
            s.show_shop_odds,
            prefs.confirm.is_some(),
        )
    };
    let combat = Section::Combat;
    let reset = "Сбросить настройки раздела…";
    assert_eq!(click("Бой").0, combat);
    assert_eq!(
        click("Прогноз боя в верхней панели"),
        (combat, 0, false, true, false)
    );
    assert_eq!(click(reset), (combat, 0, false, true, true));
    assert_eq!(click("Компакт"), (combat, 1, false, true, false));
    click(reset);
    assert_eq!(click("Отмена"), (combat, 1, false, true, false));
    click(reset);
    assert_eq!(click("Сбросить раздел"), (combat, 1, true, true, false));
}

#[test]
#[ignore = "writes local settings previews"]
fn export_settings_preview() {
    for page in Section::ALL {
        let ctx = Context::default();
        hud::install(&ctx);
        let bounds = Rect::from_min_size(Pos2::ZERO, vec2(868., 680.));
        let mut s = Settings {
            show_shop_odds: true,
            ..Default::default()
        };
        let output = draw(&ctx, page, &mut s, bounds);
        let img = crate::native_markers::preview::rasterize(&ctx, output, bounds);
        img.save(format!("target/settings-{page:?}.png")).unwrap();
    }
}
