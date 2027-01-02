use crate::hud::{
    BACKGROUND, BORDER, GOLD, GREEN, MUTED, RAISED, SURFACE, TEXT, semibold, small, tint,
};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, vec2};
use std::sync::{Arc, LazyLock};

pub(crate) fn window_icon() -> Arc<egui::IconData> {
    static ICON: LazyLock<Arc<egui::IconData>> = LazyLock::new(|| {
        eframe::icon_data::from_png_bytes(include_bytes!("../branding/rollbert/rollbert-icon.png"))
            .expect("Rollbert icon")
            .into()
    });
    ICON.clone()
}

fn brand(ui: &Ui, head: Rect, rail: bool) {
    let id = egui::Id::new(("rollbert", rail));
    let texture = ui
        .ctx()
        .data(|data| data.get_temp::<egui::TextureHandle>(id));
    let texture = texture.unwrap_or_else(|| {
        let image = if rail {
            window_icon()
        } else {
            eframe::icon_data::from_png_bytes(include_bytes!("../branding/rollbert/rollbert.png"))
                .expect("Rollbert logo")
                .into()
        };
        let pixels = egui::ColorImage::from_rgba_unmultiplied(
            [image.width as usize, image.height as usize],
            &image.rgba,
        );
        let options =
            egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
        let texture = ui.ctx().load_texture("Rollbert", pixels, options);
        ui.ctx()
            .data_mut(|data| data.insert_temp(id, texture.clone()));
        texture
    });
    let size = texture.size_vec2();
    let scale = (head.width() / size.x).min(head.height() / size.y);
    ui.painter().image(
        texture.id(),
        Rect::from_center_size(head.center(), size * scale),
        Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.)),
        Color32::WHITE,
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MainTab {
    Match,
    Builds,
    History,
    Settings,
}
impl MainTab {
    pub(crate) fn initial(config: &crate::log_config::Status) -> Self {
        if matches!(config, crate::log_config::Status::Ready) {
            Self::Builds
        } else {
            Self::Match
        }
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Match => tr!("Матч", "Match"),
            Self::Builds => tr!("Мета сборок", "Builds"),
            Self::History => tr!("История", "History"),
            Self::Settings => tr!("Настройки", "Settings"),
        }
    }
}
pub(crate) fn surface() -> egui::Frame {
    egui::Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1_f32, BORDER))
        .corner_radius(10)
        .inner_margin(16)
}
pub(crate) fn heading(ui: &mut Ui, title: &str) {
    ui.label(egui::RichText::new(title).font(semibold(27.)).color(TEXT));
    ui.add_space(7.);
}
pub(crate) fn build_suggestion(ui: &mut Ui, next: &crate::planner::Pivot) -> bool {
    surface()
        .fill(tint(SURFACE, GREEN, 8))
        .inner_margin(egui::Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let pin = ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(tf!(
                        "Предлагаю сборку «{}»",
                        "Suggested build · {}",
                        crate::i18n::build(&next.title)
                    ))
                    .font(semibold(16.))
                    .color(GREEN),
                );
                ui.button(tr!("Закрепить", "Pin build")).clicked()
            });
            small(ui, &next.reason);
            pin.inner
        })
        .inner
}
pub(crate) fn waiting(
    ui: &mut Ui,
    message: &str,
    config: &mut crate::log_config::Status,
    game: Option<std::time::SystemTime>,
) {
    use crate::log_config::Status;
    surface().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.colored_label(GOLD, tr!("Подключение к игре", "Game connection"));
        if matches!(config, Status::Missing) {
            ui.label(tr!(
                "Для подсказок Hearthstone должен записывать события матча в Power.log на этом ПК. Rollbert настроит раздел [Power] в log.config и сохранит копию файла, если он уже есть.",
                "Tips require Hearthstone to write match events to Power.log on this PC. Rollbert will configure [Power] in log.config and back up any existing file."
            ));
            if ui.button(tr!("Включить Power.log", "Enable Power.log")).clicked() {
                config.enable(game);
            }
        } else {
            ui.label(message);
            if let Status::Error(error) = config {
                small(ui, error.as_str());
                if ui.button(tr!("Проверить снова", "Check again")).clicked() {
                    *config = Status::check();
                }
            }
        }
        small(ui, crate::overlay::hud_help());
    });
}
fn icon(ui: &Ui, tab: MainTab, c: Pos2, col: Color32) {
    let p = ui.painter();
    let stroke = Stroke::new(1.7_f32, col);
    let pt = |x, y| c + vec2(x, y);
    let line = |a, b| {
        p.line_segment([a, b], stroke);
    };
    match tab {
        MainTab::Match => {
            p.circle_stroke(c, 7.5, stroke);
            p.circle_filled(c, 2.6, col);
            for v in [vec2(10., 0.), vec2(0., 10.)] {
                line(c - v, c - v * 0.6);
                line(c + v, c + v * 0.6);
            }
        }
        MainTab::Builds => {
            for y in [-5., 0., 5.] {
                line(pt(-9., y - 2.), pt(0., y + 2.));
                line(pt(9., y - 2.), pt(0., y + 2.));
            }
            line(pt(-9., -7.), pt(0., -11.));
            line(pt(9., -7.), pt(0., -11.));
        }
        MainTab::History => {
            p.circle_stroke(c, 8., stroke);
            line(pt(0., -5.), c);
            line(c, pt(4., 2.));
        }
        MainTab::Settings => {
            for (x, y) in [(-4., -6.), (4., 0.), (-2., 6.)] {
                line(pt(-9., y), pt(x - 2., y));
                line(pt(x + 2., y), pt(9., y));
                p.circle_stroke(pt(x, y), 2., stroke);
            }
        }
    }
}
fn nav_label(ui: &Ui, row: Rect, inset: f32, name: &str, font: FontId, color: Color32) {
    let text = ui.painter().layout_no_wrap(name.into(), font, color);
    let pos = row.left_center() + vec2(inset, -text.mesh_bounds.center().y);
    ui.painter().galley(pos, text, color);
}

pub(crate) fn sidebar(
    ctx: &egui::Context,
    tab: &mut MainTab,
    collapsed: &mut bool,
    connected: bool,
    enabled: bool,
    updates: &mut crate::updates::Updates,
) {
    let narrow = ctx.screen_rect().width() < 820.;
    let rail = narrow || *collapsed;
    let w = if rail { 66. } else { 192. };
    egui::SidePanel::left("companion-nav")
        .resizable(false)
        .exact_width(w)
        .frame(
            egui::Frame::new()
                .fill(Color32::from_rgb(13, 14, 17))
                .inner_margin(10),
        )
        .show(ctx, |ui| {
            let short = ui.available_height() < 540.;
            if short {
                ui.spacing_mut().item_spacing.y = 2.;
            }
            let (head, _) = ui.allocate_exact_size(
                vec2(ui.available_width(), if short { 38. } else { 63. }),
                Sense::hover(),
            );
            brand(ui, head, rail);
            ui.add_space(if short { 2. } else { 10. });
            for item in [
                MainTab::Match,
                MainTab::Builds,
                MainTab::History,
                MainTab::Settings,
            ] {
                if item == MainTab::Settings {
                    ui.add_space(if short { 1. } else { 6. });
                    ui.separator();
                    ui.add_space(if short { 1. } else { 6. });
                }
                let (r, resp) = ui.allocate_exact_size(
                    vec2(ui.available_width(), if short { 32. } else { 44. }),
                    Sense::click(),
                );
                if resp.clicked() {
                    *tab = item;
                }
                let selected = *tab == item;
                let col = if selected || resp.hovered() {
                    TEXT
                } else {
                    MUTED
                };
                if selected || resp.hovered() {
                    ui.painter()
                        .rect_filled(r, 8, if selected { RAISED } else { SURFACE });
                }
                icon(ui, item, r.left_center() + vec2(23., 0.), col);
                if !rail {
                    nav_label(
                        ui,
                        r,
                        45.,
                        item.title(),
                        if selected {
                            semibold(15.)
                        } else {
                            FontId::proportional(15.)
                        },
                        col,
                    );
                }
                resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(item.title());
                if !short {
                    ui.add_space(3.);
                }
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                if !narrow {
                    let (r, b) = ui.allocate_exact_size(
                        vec2(ui.available_width(), if short { 28. } else { 34. }),
                        Sense::click(),
                    );
                    if b.clicked() {
                        *collapsed = !*collapsed;
                    }
                    let color = if b.hovered() { TEXT } else { MUTED };
                    let c = r.left_center() + vec2(23., 0.);
                    let d = if rail { 1. } else { -1. };
                    for y in [-5., 5.] {
                        ui.painter().line_segment(
                            [c + vec2(-3. * d, y), c + vec2(2. * d, 0.)],
                            Stroke::new(1.7_f32, color),
                        );
                    }
                    if !rail {
                        nav_label(
                            ui,
                            r,
                            45.,
                            tr!("Свернуть", "Collapse"),
                            FontId::proportional(14.),
                            color,
                        );
                    }
                    b.on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(if rail {
                            tr!("Развернуть меню", "Expand menu")
                        } else {
                            tr!("Свернуть меню", "Collapse menu")
                        });
                }
                ui.separator();
                let (r, b) = ui.allocate_exact_size(
                    vec2(ui.available_width(), if short { 32. } else { 42. }),
                    Sense::click(),
                );
                if b.clicked() {
                    *tab = MainTab::Match;
                }
                let c = r.left_center() + vec2(23., 0.);
                let (color, msg) = if !enabled {
                    (MUTED, tr!("HUD выключен", "HUD off"))
                } else if connected {
                    (GREEN, tr!("Игра подключена", "Game connected"))
                } else {
                    (GOLD, tr!("Ждём матч", "Waiting for match"))
                };
                ui.painter()
                    .circle_filled(c, 8., tint(BACKGROUND, color, 14));
                ui.painter().circle_filled(c, 4., color);
                if !rail {
                    nav_label(ui, r, 39., msg, FontId::proportional(14.), TEXT);
                }
                b.on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(tr!("Открыть вкладку «Матч»", "Open the Match tab"));
                updates.sidebar(ui, rail);
                ui.separator();
            });
        });
}

/// Keep slot order when the board wraps at narrow desktop widths.
pub(crate) fn strip<'a>(
    ui: &mut Ui,
    art: &crate::art::Art,
    cards: &'a [crate::recruit::RecruitCard],
    name: impl Fn(&'a crate::recruit::RecruitCard) -> &'a str,
    shop_core: Option<&dyn Fn(&crate::recruit::RecruitCard) -> bool>,
) {
    let gap = 6.;
    let cols = if shop_core.is_some() {
        cards.len().max(1)
    } else {
        ((ui.available_width() + gap) / 106.).floor().max(1.) as usize
    };
    for row in cards.chunks(cols) {
        strip_row(ui, art, row, &name, shop_core, gap, shop_core.is_none());
    }
}

pub(crate) fn compact_board<'a>(
    ui: &mut Ui,
    art: &crate::art::Art,
    cards: &'a [crate::recruit::RecruitCard],
    name: impl Fn(&'a crate::recruit::RecruitCard) -> &'a str,
) {
    let cols = ((ui.available_width() + 6.) / 80.).floor().max(1.) as usize;
    for row in cards.chunks(cols) {
        strip_row(ui, art, row, &name, None, 6., false);
    }
}

fn strip_row<'a>(
    ui: &mut Ui,
    art: &crate::art::Art,
    cards: &'a [crate::recruit::RecruitCard],
    name: &impl Fn(&'a crate::recruit::RecruitCard) -> &'a str,
    shop_core: Option<&dyn Fn(&crate::recruit::RecruitCard) -> bool>,
    gap: f32,
    show_effects: bool,
) {
    let shop = shop_core.is_some();
    let item = ((ui.available_width() + gap) / cards.len().max(1) as f32 - gap)
        .floor()
        .clamp(38., if shop { 94. } else { 140. });
    let size = (item - 4.).min(64.);
    let show_names = item >= 72.;
    let h = size + 24. + if show_names { 21. } else { 0. };
    let effects: Vec<_> = cards
        .iter()
        .map(|c| {
            let mut job = egui::text::LayoutJob {
                halign: egui::Align::Center,
                ..Default::default()
            };
            job.wrap.max_width = item - 6.;
            if show_effects {
                for (i, label) in c.effects().enumerate() {
                    if i > 0 {
                        job.append("\n", 0., Default::default());
                    }
                    job.append(
                        label,
                        0.,
                        egui::TextFormat::simple(semibold(12.), crate::hud::BLUE),
                    );
                }
            }
            (!job.text.is_empty()).then(|| ui.fonts(|f| f.layout_job(job)))
        })
        .collect();
    let extra = effects
        .iter()
        .flatten()
        .map(|text| text.size().y + 7.)
        .fold(0., f32::max);
    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), h + extra), Sense::hover());
    for (i, c) in cards.iter().enumerate() {
        let tile = Rect::from_min_size(line.min + vec2((gap + item) * i as f32, 0.), vec2(item, h));
        let r = Rect::from_center_size(
            egui::pos2(tile.center().x, tile.top() + size / 2.),
            vec2(size, size),
        );
        let label = name(c);
        crate::meta_ui::portrait(ui, art, c.card_id.as_deref(), label, r);
        let core = shop_core.is_some_and(|matches| matches(c));
        if core {
            ui.painter()
                .rect_stroke(r, 7, Stroke::new(2_f32, GREEN), egui::StrokeKind::Inside);
            let mark = r.min + vec2(9., 9.);
            ui.painter().circle_filled(mark, 9., GREEN);
            ui.painter()
                .text(mark, Align2::CENTER_CENTER, "★", semibold(13.), BACKGROUND);
        }
        if let Some(finish) = c.finish() {
            let p = ui.painter();
            p.rect_stroke(r, 7, Stroke::new(2_f32, GOLD), egui::StrokeKind::Inside);
            let band = Rect::from_min_size(r.left_bottom() - vec2(0., 15.), vec2(size, 15.));
            p.rect_filled(band, 4, GOLD);
            p.text(
                band.center(),
                Align2::CENTER_CENTER,
                finish,
                semibold((size / 4.6).min(11.5)),
                BACKGROUND,
            );
        }
        let stats = match (c.attack, c.health) {
            (Some(a), Some(b)) if !c.spell => Some(format!("{a}/{b}")),
            _ => None,
        };
        let detail = if shop { c.price_label() } else { stats.clone() };
        if show_names {
            crate::meta_ui::centered(
                ui,
                Rect::from_min_size(tile.left_bottom() - vec2(0., 43.), vec2(item, 21.)),
                label,
                13.,
                TEXT,
            );
        }
        if let Some(detail) = detail {
            let text = if item < 65. && detail.chars().count() > 6 {
                "…"
            } else {
                detail.as_str()
            };
            ui.painter().text(
                tile.center_bottom() - vec2(0., 11.),
                Align2::CENTER_CENTER,
                text,
                semibold(13.),
                if shop { GOLD } else { MUTED },
            );
        }
        if let Some(effect) = &effects[i] {
            let band = Rect::from_min_size(tile.left_bottom(), vec2(item, effect.size().y + 6.));
            ui.painter()
                .rect_filled(band, 5, tint(SURFACE, crate::hud::BLUE, 10));
            ui.painter().galley(
                band.center_top() + vec2(0., 3.),
                effect.clone(),
                crate::hud::BLUE,
            );
        }
        ui.interact(
            tile.with_max_y(line.bottom()),
            ui.auto_id_with(("slot", shop, c.entity_id, i)),
            Sense::hover(),
        )
        .on_hover_ui_at_pointer(|ui| {
            ui.set_max_width(280.);
            ui.strong(format!("№{}  {label}", c.slot));
            if core {
                ui.colored_label(GREEN, tr!("Основа сборки", "Build core"));
            }
            if let Some(t) = c.tavern_tier {
                ui.colored_label(GOLD, tf!("Уровень таверны {t}", "Tavern Tier {t}"));
            }
            if let Some(race) = &c.race {
                ui.label(crate::hud::tribe(race));
            }
            if let Some(s) = stats {
                ui.label(tf!("Атака / здоровье   {s}", "Attack / Health   {s}"));
            }
            if c.spell {
                ui.label(tr!("Заклинание", "Spell"));
            }
            if shop && let Some(n) = c.price_label() {
                ui.label(tf!("Цена   {n}", "Cost   {n}"));
            }
            if let Some(label) = c.finish() {
                ui.colored_label(GOLD, label);
            }
            for effect in c.effects() {
                small(ui, effect);
            }
        });
    }
}

pub(crate) fn progress(ui: &mut Ui, art: &crate::art::Art, p: &crate::planner::Progress) {
    use crate::planner::State;
    ui.horizontal_wrapped(|ui| {
        for item in &p.pieces {
            let tag = item.state.label();
            let col = match item.state {
                State::Board | State::Substitute => GREEN,
                State::Hand=>egui::Color32::from_rgb(201,172,255),
                State::Shop(_) => crate::hud::BLUE,
                State::Missing => crate::hud::GOLD,
            };
            let (r, resp) = ui.allocate_exact_size(vec2(116., 138.), Sense::hover());
            let image = Rect::from_center_size(r.center_top() + vec2(0., 38.), vec2(72., 72.));
            crate::meta_ui::portrait(ui, art, item.id.as_deref(), &item.name, image);
            ui.painter().rect_stroke(
                image.expand(1.),
                7,
                Stroke::new(2_f32, col),
                egui::StrokeKind::Inside,
            );
            let mut name = egui::text::LayoutJob::simple(
                art.display(item.id.as_deref())
                    .map_or_else(|| item.name.clone(), |f| f.name.clone()),
                FontId::proportional(14.),
                TEXT,
                r.width(),
            );
            name.halign = egui::Align::Center;
            name.wrap.max_rows = 2;
            let galley = ui.painter().layout_job(name);
            ui.painter()
                .galley(r.center_top() + vec2(0., 78.), galley, TEXT);
            ui.painter().text(
                r.center_bottom() - vec2(0., 10.),
                Align2::CENTER_CENTER,
                &tag,
                FontId::proportional(13.),
                col,
            );
            let note = if item.state == State::Substitute {
                let detail = tr!("На столе вместо Неудержимого святителя. Применяет освящение в конце хода, а не при розыгрыше заклинания.", "Replaces Surging Sanctifier on your board. Triggers at turn end instead of on spell cast.");
                format!("{tag}\n{detail}")
            } else {
                tag
            };
            crate::meta_ui::card_preview(
                &resp, r, art, item.id.as_deref(), &item.name, Some((col, &note)),
            );
        }
    });
}
