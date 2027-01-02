pub(crate) mod ornament;
use crate::{
    hero_stats::HeroStats,
    settings::Settings,
    spatial::{Accent, Marker},
};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Vec2};
use ornament::{BRASS, Glyph, INDIGO, INK, LIGHT};

pub(crate) const BACKGROUND: Color32 = Color32::from_rgb(13, 14, 17);
pub(crate) const SURFACE: Color32 = Color32::from_rgb(25, 26, 31);
pub(crate) const RAISED: Color32 = Color32::from_rgb(37, 39, 46);
pub(crate) const BORDER: Color32 = Color32::from_rgb(54, 56, 65);
pub(crate) const TEXT: Color32 = Color32::from_rgb(241, 244, 252);
pub(crate) const MUTED: Color32 = Color32::from_rgb(204, 210, 223);
pub(crate) const GREEN: Color32 = Color32::from_rgb(96, 228, 184);
pub(crate) const GOLD: Color32 = Color32::from_rgb(255, 199, 28);
pub(crate) const BLUE: Color32 = Color32::from_rgb(139, 192, 255);
pub(crate) const WARN: Color32 = Color32::from_rgb(255, 145, 150);

pub(crate) fn tier_color(tier: Option<&str>) -> Color32 {
    match tier {
        Some("S" | "T0") => Color32::from_rgb(255, 142, 152),
        Some("A" | "T1") => GOLD,
        Some("B" | "T2") => BLUE,
        Some("C" | "T3") => Color32::from_rgb(189, 169, 255),
        _ => MUTED,
    }
}
pub(crate) fn semibold(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("Semibold".into()))
}
pub(crate) fn tint(base: Color32, accent: Color32, pct: u8) -> Color32 {
    let mix = |a: u8, b: u8| ((a as i32 * (100 - pct as i32) + b as i32 * pct as i32) / 100) as u8;
    Color32::from_rgb(
        mix(base.r(), accent.r()),
        mix(base.g(), accent.g()),
        mix(base.b(), accent.b()),
    )
}
pub(crate) fn tier_badge(ui: &egui::Ui, r: Rect, tier: Option<&str>) {
    let accent = tier_color(tier);
    let p = ui.painter();
    let pt = |x: f32, y: f32| r.min + egui::vec2(x * r.width(), y * r.height());
    p.add(egui::Shape::convex_polygon(
        vec![
            pt(0.03, 0.12),
            pt(0.5, 0.01),
            pt(0.97, 0.12),
            pt(0.88, 0.73),
            pt(0.5, 0.99),
            pt(0.12, 0.73),
        ],
        tint(INK, accent, 20),
        egui::Stroke::new(1.2_f32, accent),
    ));
    p.text(
        pt(0.5, 0.45),
        egui::Align2::CENTER_CENTER,
        tier.unwrap_or("–"),
        semibold(
            (r.height()
                * if tier.is_some_and(|t| t.len() > 1) {
                    0.43
                } else {
                    0.59
                })
            .max(10.),
        ),
        accent,
    );
}
pub(crate) fn install(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BACKGROUND;
    visuals.widgets.noninteractive.fg_stroke.color = TEXT;
    visuals.selection.bg_fill = tint(SURFACE, GOLD, 23);
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, GOLD);
    visuals.widgets.inactive.bg_fill = RAISED;
    visuals.widgets.inactive.weak_bg_fill = RAISED;
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, BORDER);
    visuals.widgets.hovered.weak_bg_fill = tint(RAISED, BLUE, 9);
    visuals.widgets.hovered.bg_stroke.color = tint(BORDER, BLUE, 30);
    visuals.widgets.active.weak_bg_fill = tint(RAISED, GOLD, 14);
    visuals.widgets.active.bg_stroke.color = GOLD;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1_f32, BORDER);
    visuals.widgets.inactive.fg_stroke.color = MUTED;
    visuals.widgets.active.bg_fill = GOLD;
    visuals.widgets.hovered.bg_fill = tint(RAISED, BLUE, 25);
    visuals.widgets.inactive.corner_radius = 7.into();
    visuals.widgets.active.corner_radius = 7.into();
    visuals.widgets.hovered.corner_radius = 7.into();
    visuals.window_stroke = egui::Stroke::new(1_f32, BORDER);
    visuals.window_fill = SURFACE;
    visuals.extreme_bg_color = BACKGROUND;
    visuals.hyperlink_color = GOLD;
    visuals.warn_fg_color = GOLD;
    visuals.error_fg_color = WARN;
    // A secondary viewport can report the Windows light theme on its
    // first frame, after startup. Our foreground colors require a dark surface.
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, visuals.clone());
    ctx.set_visuals_of(egui::Theme::Light, visuals);
    let mut fonts = egui::FontDefinitions::default();
    let mut strong = fonts.families[&egui::FontFamily::Proportional].clone();
    let mut regular = strong.clone();
    if let Some(root) = std::env::var_os("SystemRoot") {
        let dir = std::path::PathBuf::from(root).join("Fonts");
        for (name, file, body) in [
            ("Segoe UI", "segoeui.ttf", true),
            ("Segoe UI Semibold", "seguisb.ttf", true),
            ("Segoe UI Bold", "segoeuib.ttf", false),
        ] {
            if let Ok(data) = std::fs::read(dir.join(file)) {
                // Segoe's tall line box leaves small glyphs in egui, especially in Cyrillic.
                let mut font = egui::FontData::from_owned(data);
                font.tweak.scale = 1.10;
                fonts.font_data.insert(name.into(), font.into());
                if name == "Segoe UI" {
                    regular.insert(0, name.into());
                }
                if body {
                    fonts
                        .families
                        .entry(egui::FontFamily::Proportional)
                        .or_default()
                        .insert(0, name.into());
                }
                strong.insert(0, name.into());
            }
        }
    }
    fonts
        .families
        .insert(egui::FontFamily::Name("Semibold".into()), strong);
    fonts
        .families
        .insert(egui::FontFamily::Name("Regular".into()), regular);
    ctx.set_fonts(fonts);
}
pub(crate) fn body_size(settings: &Settings, scale: f32) -> f32 {
    (settings.font_size as f32 * scale).max(13.)
}
pub(crate) fn style(ui: &mut egui::Ui, settings: &Settings, scale: f32) {
    let size = body_size(settings, scale);
    let style = ui.style_mut();
    style.visuals.override_text_color = Some(TEXT);
    style.spacing.item_spacing = Vec2::new(6. * scale, 4. * scale);
    style.spacing.button_padding = egui::vec2(8., 4.);
    for (key, pt) in [
        (egui::TextStyle::Small, (size - scale).clamp(12., 21.)),
        (egui::TextStyle::Body, size),
        (egui::TextStyle::Button, size),
        (egui::TextStyle::Heading, size + 4. * scale),
    ] {
        style.text_styles.insert(
            key.clone(),
            if key == egui::TextStyle::Heading {
                semibold(pt)
            } else {
                egui::FontId::proportional(pt)
            },
        );
    }
}
pub(crate) fn small(ui: &mut egui::Ui, s: impl Into<String>) {
    ui.label(RichText::new(s).small().color(MUTED));
}
pub(crate) fn line(ui: &mut egui::Ui, s: impl Into<String>, color: Color32) {
    ui.add(egui::Label::new(RichText::new(s).color(color)).truncate());
}
fn sale_columns(ui: &mut egui::Ui, header: bool) -> [Rect; 3] {
    let size = egui::TextStyle::Body.resolve(ui.style()).size;
    let h = size * if header { 1.42 } else { 1.72 };
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::hover());
    let w = (size * 2.9).min(r.width() * 0.21);
    let cut = r.right() - w;
    [
        r.with_max_x(cut - w),
        r.with_min_x(cut - w).with_max_x(cut),
        r.with_min_x(cut),
    ]
}

pub(crate) fn sale_header(ui: &mut egui::Ui) {
    let [name, gold, share] = sale_columns(ui, true);
    let size = (gold.width() * 0.3).clamp(9., 13.);
    crate::meta_ui::clipped(ui, name, tr!("Существо", "Minion"), size, MUTED);
    crate::meta_ui::centered(ui, gold, tr!("Зол.", "Gold"), size, GOLD);
    crate::meta_ui::centered(ui, share, tr!("Сила", "Power"), size, MUTED);
}

pub(crate) fn sale_row(
    ui: &mut egui::Ui,
    c: &crate::recruit::RecruitCard,
    name: &str,
    row: &crate::purchase::sale::Review,
    brief: bool,
) -> Rect {
    let color = if row.selected {
        GREEN
    } else if row.protected {
        MUTED
    } else {
        TEXT
    };
    let share = row.share.map_or_else(
        || "?".into(),
        |p| {
            if p < 0.5 {
                "<1%".into()
            } else {
                format!("{p:.0}%")
            }
        },
    );
    if brief {
        let [mut label, gold, strength] = sale_columns(ui, false);
        let band = label.union(strength);
        let size = egui::TextStyle::Body
            .resolve(ui.style())
            .size
            .min(band.width() / 14.);
        let p = ui.painter();
        if row.selected {
            ornament::wash(p, band, GREEN.gamma_multiply(0.18), Color32::TRANSPARENT);
        }
        let tag = p.text(
            label.left_center() + egui::vec2(2., 0.),
            egui::Align2::LEFT_CENTER,
            format!("№{}", c.slot),
            semibold(size * 0.91),
            color,
        );
        label.min.x = tag.right() + size * 0.45;
        if row.selected {
            let caption = tr!("Продать", "Sell");
            let font = semibold(size * 0.83);
            let text = p.layout_no_wrap(caption.into(), font, BACKGROUND);
            let badge = Rect::from_min_size(
                label.right_center() - egui::vec2(text.size().x + 10., text.size().y / 2. + 1.),
                text.size() + egui::vec2(10., 2.),
            );
            p.rect_filled(badge, 4, GREEN);
            p.galley(badge.min + egui::vec2(5., 1.), text, BACKGROUND);
            label.max.x = badge.left() - 3.;
        } else if row.protected {
            let center = label.right_center() - egui::vec2(size * 0.5, 0.);
            p.circle_stroke(
                center - egui::vec2(0., size * 0.13),
                size * 0.2,
                egui::Stroke::new(1.4_f32, color),
            );
            p.rect_filled(
                Rect::from_center_size(
                    center + egui::vec2(0., size * 0.16),
                    egui::vec2(size * 0.7, size * 0.46),
                ),
                2,
                color,
            );
            label.max.x -= size;
        }
        let name_size = if row.selected { size * 0.93 } else { size };
        crate::meta_ui::clipped(ui, label, name, name_size, color);
        let price = row.gold.map_or_else(|| "—".into(), |g| format!("+{g}"));
        crate::meta_ui::centered(
            ui,
            gold,
            &price,
            size,
            if row.selected { GREEN } else { GOLD },
        );
        crate::meta_ui::centered(ui, strength, &share, size, color);
        return band;
    }
    let stats = crate::strength::stats(c).map_or_else(|| "?/?".into(), |(a, h)| format!("{a}/{h}"));
    let slot = format!("№{}  {stats}", c.slot);
    let price = row
        .gold
        .map_or_else(|| "—".into(), |g| tf!("+{g} зол.", "+{g} gold"));
    if row.selected {
        let band = Rect::from_min_size(
            ui.cursor().min,
            egui::vec2(
                ui.available_width(),
                ui.text_style_height(&egui::TextStyle::Body),
            ),
        );
        ornament::wash(
            ui.painter(),
            band,
            GREEN.gamma_multiply(0.18),
            Color32::TRANSPARENT,
        );
        ornament::gem(
            ui.painter(),
            band.left_center() - egui::vec2(5., 0.),
            4.,
            GREEN,
        );
    }
    let line_rect = ui
        .horizontal(|ui| {
            ui.label(egui::RichText::new(slot).strong().color(color));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(format!("{price}  ·  {share}")).color(color));
                line(ui, name, color);
            });
        })
        .response
        .rect;
    let label = if row.selected {
        tf!("Продать · {}", "Sell · {}", row.reason)
    } else if row.protected {
        tf!("Оставить · {}", "Keep · {}", row.reason)
    } else {
        row.reason.to_owned()
    };
    let detail =
        ui.add(egui::Label::new(egui::RichText::new(label).small().color(color)).truncate());
    line_rect.union(detail.rect)
}

pub(crate) fn tribe(key: &str) -> &str {
    if crate::i18n::english() {
        crate::tribes::name(key).unwrap_or(key)
    } else {
        tribe_ru(key)
    }
}
pub(crate) fn tribe_ru(key: &str) -> &str {
    match key {
        "BEAST" => "Звери",
        "DEMON" => "Демоны",
        "DRAGON" => "Драконы",
        "ELEMENTAL" => "Элементали",
        "MECHANICAL" => "Механизмы",
        "MURLOC" => "Мурлоки",
        "NAGA" => "Наги",
        "PIRATE" => "Пираты",
        "QUILBOAR" => "Свинобразы",
        "UNDEAD" => "Нежить",
        "ABERRATION" => "Аберрации",
        _ => key,
    }
}
pub(crate) fn rate(n: Option<f64>) -> String {
    n.filter(|n| (0.0..=100.).contains(n))
        .map_or_else(|| "—".to_owned(), |v| format!("{v:.0}%"))
}
pub(crate) fn hero_name(hero: &HeroStats, english: bool) -> &str {
    if english {
        hero.name_en.as_deref().or(hero.name_ru.as_deref())
    } else {
        hero.name_ru.as_deref().or(hero.name_en.as_deref())
    }
    .unwrap_or(&hero.hero_id)
}

// Keep the ratings between the header and the portraits, above reroll buttons.
// The two-slot layout is centered at the same pitch.
pub(crate) fn hero_rects(game: Rect, slots: &[u32]) -> Option<Vec<Rect>> {
    if !matches!(slots.len(), 2 | 4)
        || !slots.iter().copied().eq(1..=slots.len() as u32)
        || game.height() < 400.
        || game.width() / game.height() < 1.32
    {
        return None;
    }
    let h = crate::spatial::field_height(game);
    let narrow = game.width() / h < 1.5;
    let pitch = h * if narrow { 0.315 } else { 0.293 };
    let y = game.center().y - h * if narrow { 0.235 } else { 0.217 };
    let size = Vec2::new((pitch - 8.).min(208.), (h * 0.036).clamp(36., 56.));
    let rects: Vec<_> = (0..slots.len())
        .map(|i| {
            let x = game.center().x + (i as f32 - (slots.len() - 1) as f32 / 2.) * pitch;
            Rect::from_center_size(Pos2::new(x, y), size)
        })
        .collect();
    rects
        .iter()
        .all(|r| game.contains_rect(*r))
        .then_some(rects)
}

pub(crate) fn tag(fit: Option<&str>, buy: bool, core: bool, pin: bool) -> Option<Marker> {
    let (label, accent) = match fit {
        Some("Triple") => (tr!("ТРИПЛЕТ", "TRIPLE"), Accent::Fit),
        Some("Build core") => (tr!("ЯДРО", "CORE"), Accent::Bundle),
        _ if core => (tr!("ЯДРО", "CORE"), Accent::Bundle),
        Some("Counter") => (tr!("КОНТРПИК", "COUNTER"), Accent::Fit),
        Some("Build support") => (tr!("СВЯЗКА", "COMBO"), Accent::Synergy),
        Some("Pair") => (tr!("ПАРА", "PAIR"), Accent::Pair),
        _ if pin => (tr!("МЕТКА", "MARKED"), Accent::Neutral),
        Some("Magnetic") => (tr!("МАГНИТ", "MAGNETIC"), Accent::Synergy),
        Some("Hero fit") => (tr!("ГЕРОЙ", "HERO"), Accent::Synergy),
        Some("Tribe fit") => (tr!("СИНЕРГИЯ", "SYNERGY"), Accent::Synergy),
        Some("Priority spell") => (tr!("ВЫГОДА", "VALUE"), Accent::Synergy),
        _ => ("", Accent::Neutral),
    };
    if buy {
        return Some(Marker {
            title: tr!("КУПИТЬ", "BUY").into(),
            detail: label.into(),
            accent: Accent::Buy,
        });
    }
    (!label.is_empty()).then(|| Marker {
        title: label.into(),
        detail: String::new(),
        accent,
    })
}

pub(crate) fn discover_tag(fit: Option<&str>, recommended: bool, slot: u32) -> Option<Marker> {
    let tag = tag(fit, false, false, false);
    if !recommended {
        return tag;
    }
    Some(Marker {
        title: tf!("БЕРИ №{slot}", "PICK #{slot}"),
        detail: tag.map_or_else(String::new, |m| m.title),
        accent: Accent::Buy,
    })
}

pub(crate) fn panel(ui: &mut egui::Ui, opacity: u8, body: impl FnOnce(&mut egui::Ui)) {
    let alpha = (opacity as f32 * 2.55).round() as u8;
    let response = egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(
            INK.r(),
            INK.g(),
            INK.b(),
            alpha,
        ))
        .stroke(egui::Stroke::new(1_f32, tint(INDIGO, BRASS, 57)))
        .inner_margin(10)
        .corner_radius(15)
        .show(ui, body);
    ornament::filigree(ui.painter(), response.response.rect, opacity);
}

pub(crate) fn phase_keys(ui: &mut egui::Ui, keys: &[(&str, &str)]) {
    ui.add_space(3.);
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        let size = egui::TextStyle::Small.resolve(ui.style()).size;
        ui.spacing_mut().item_spacing.x = 12.;
        for &(key, label) in keys {
            let font = semibold(size);
            let key = ui.painter().layout_no_wrap(key.to_owned(), font, LIGHT);
            let label = ui.painter().layout_no_wrap(
                label.to_owned(),
                egui::FontId::proportional(size),
                MUTED,
            );
            let w = (key.size().x + 10.).max(size * 1.6);
            let h = key.size().y.max(label.size().y) + 5.;
            let (row, _) = ui
                .allocate_exact_size(egui::vec2(w + 5. + label.size().x, h), egui::Sense::hover());
            let cap = row.with_max_x(row.left() + w);
            let p = ui.painter();
            p.rect_filled(cap, 5, tint(INDIGO, GOLD, 11));
            p.galley(cap.center() - key.size() / 2., key, LIGHT);
            p.galley(
                cap.right_center() + egui::vec2(5., -label.size().y / 2.),
                label,
                MUTED,
            );
        }
    });
}

pub(crate) fn phase_heading(ui: &mut egui::Ui, title: &str, icon: Glyph, accent: Color32) {
    let size = egui::TextStyle::Body.resolve(ui.style()).size.max(12.);
    let (r, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), size * 2.4),
        egui::Sense::hover(),
    );
    let p = ui.painter();
    let center = r.left_center() + egui::vec2(size, 0.);
    p.circle_filled(center, size * 0.94, tint(INDIGO, accent, 12));
    ornament::glyph(p, icon, center, size * 0.64, accent);
    p.text(
        center + egui::vec2(size * 1.5, 0.),
        egui::Align2::LEFT_CENTER,
        title,
        semibold(size * 1.16),
        TEXT,
    );
    ornament::gem(p, r.right_center() - egui::vec2(8., 0.), 5., accent);
    ui.add_space(2.);
}

pub(crate) fn tabs(
    ui: &mut egui::Ui,
    labels: [(usize, &str); 4],
    active: usize,
    editing: bool,
    scale: f32,
) -> Option<usize> {
    let columns = if ui.available_width() < 195. { 2 } else { 4 };
    let height = 60. * scale;
    let (row, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height * (4 / columns) as f32),
        egui::Sense::hover(),
    );
    let mut next = None;
    let p = ui.painter();
    let w = row.width() / columns as f32;
    for (i, (key, name)) in labels.iter().enumerate() {
        let r = Rect::from_min_size(
            row.min + egui::vec2((i % columns) as f32 * w, (i / columns) as f32 * height),
            egui::vec2(w, height),
        );
        let selected = *key == active;
        let hover = if editing {
            let response = ui.interact(r, ui.id().with(("hud-tab", i)), egui::Sense::click());
            if response.clicked() {
                next = Some(i);
            }
            response.hovered()
        } else {
            false
        };
        ornament::tab(p, r, i, *key, name, (selected, hover), scale);
    }
    let y = row.bottom() + 3. * scale;
    p.line_segment(
        [egui::pos2(row.left(), y), egui::pos2(row.right(), y)],
        egui::Stroke::new(1_f32, tint(INDIGO, BRASS, 34)),
    );
    for i in 1..columns {
        ornament::gem(
            p,
            egui::pos2(row.left() + w * i as f32, y),
            2.6 * scale,
            BRASS,
        );
    }
    ui.add_space(4. * scale);
    next
}
pub(crate) fn outlook(ui: &mut egui::Ui, title: &str, body: &str, tempo: bool) {
    let color = if tempo { GOLD } else { BLUE };
    let card = egui::Frame::new()
        .fill(tint(INK, color, 8))
        .stroke(egui::Stroke::new(1_f32, tint(INDIGO, color, 37)))
        .inner_margin(9)
        .corner_radius(8)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 3.;
            ui.label(RichText::new(title).strong().color(color));
            if !body.is_empty() {
                ui.label(RichText::new(body).small().color(TEXT));
            }
        });
    let r = card.response.rect;
    let c = r.left_center();
    let dy = egui::vec2(0., (r.height() * 0.27).min(24.));
    ui.painter()
        .line_segment([c - dy, c + dy], egui::Stroke::new(1.5_f32, color));
    ornament::gem(ui.painter(), c, 5., color);
}

pub(crate) mod forecast;

pub(crate) fn bonus_panel(
    ui: &mut egui::Ui,
    settings: &Settings,
    width: f32,
    scale: f32,
    labels: &[String],
) {
    if labels.is_empty() {
        return;
    }
    ui.add_space(5. * scale);
    panel(ui, settings.opacity, |ui| {
        ui.set_width(width);
        style(ui, settings, scale);
        bonuses(ui, labels);
    });
}

pub(crate) fn bonuses(ui: &mut egui::Ui, labels: &[String]) {
    if labels.is_empty() {
        return;
    }
    let max_width = (ui.available_width() - 12.).max(1.);
    let size = (egui::TextStyle::Body.resolve(ui.style()).size * 0.9).clamp(12., 17.);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4., 3.);
        for label in labels {
            let text = ui
                .painter()
                .layout(label.clone(), semibold(size), BLUE, max_width);
            let (r, _) =
                ui.allocate_exact_size(text.size() + egui::vec2(12., 4.), egui::Sense::hover());
            ui.painter().rect_filled(r, 12, tint(INDIGO, BLUE, 12));
            ui.painter().galley(r.min + egui::vec2(6., 2.), text, BLUE);
        }
    });
}

pub(crate) fn metrics(ui: &mut egui::Ui, turn: u32, tier: String, gold: String, hp: String) {
    metric_row(
        ui,
        &[
            (
                tr!("ХОД", "TURN"),
                turn.to_string(),
                Color32::from_rgb(202, 184, 255),
                Glyph::Glass,
            ),
            (tr!("ТАВЕРНА", "TAVERN"), tier, BLUE, Glyph::Tavern),
            (tr!("ЗОЛОТО", "GOLD"), gold, GOLD, Glyph::Coin),
            (tr!("ЗДОРОВЬЕ", "HEALTH"), hp, WARN, Glyph::Heart),
        ],
    );
}
pub(crate) fn tavern_turn(ui: &mut egui::Ui, turn: u32) {
    let size = egui::TextStyle::Body.resolve(ui.style()).size;
    let (row, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), size * 1.65),
        egui::Sense::hover(),
    );
    let color = Color32::from_rgb(202, 184, 255);
    let p = ui.painter();
    let label = p.layout_no_wrap(tf!("Ход {turn}", "Turn {turn}"), semibold(size), color);
    let left = row.center() - egui::vec2(label.size().x * 0.5, 0.);
    ornament::glyph(p, Glyph::Glass, left, size * 0.53, color);
    p.galley(
        left + egui::vec2(size * 0.8, -label.size().y * 0.5),
        label,
        color,
    );
}
fn metric_row(ui: &mut egui::Ui, cells: &[(&str, String, Color32, Glyph)]) {
    let size = ui.text_style_height(&egui::TextStyle::Body);
    let width = ui.available_width().min(440.);
    let (row, _) = ui.allocate_exact_size(egui::vec2(width, size * 2.15), egui::Sense::hover());
    let p = ui.painter();
    let cell = width / cells.len() as f32;
    let value = (size * 1.04).min(cell / 3.75);
    let label = (size * 0.78).min(cell / 6.5).max(8.);
    for (i, (title, v, color, glyph)) in cells.iter().cloned().enumerate() {
        let x = row.left() + i as f32 * cell;
        let c = x + cell / 2.;
        if i > 0 {
            p.line_segment(
                [
                    egui::pos2(x, row.top() + 7.),
                    egui::pos2(x, row.bottom() - 7.),
                ],
                egui::Stroke::new(1_f32, tint(INDIGO, MUTED, 12)),
            );
        }
        let y = row.top() + row.height() * 0.33;
        let radius = (value * 0.42).min(cell * 0.13);
        let mut number = p.layout_no_wrap(v.clone(), semibold(value), color);
        let room = cell * 0.89 - radius * 2.;
        if number.size().x > room {
            number = p.layout_no_wrap(v, semibold(value * room / number.size().x), color);
        }
        let dx = radius + cell * 0.03;
        let icon_center = egui::pos2(c - number.size().x / 2. - cell * 0.03, y);
        ornament::glyph(p, glyph, icon_center, radius, color);
        p.galley(egui::pos2(c + dx, y) - number.size() / 2., number, color);
        p.text(
            egui::pos2(c, row.top() + row.height() * 0.8),
            egui::Align2::CENTER_CENTER,
            title,
            semibold(label),
            MUTED,
        );
    }
}
pub(crate) fn build_progress(ui: &mut egui::Ui, p: &crate::planner::Progress) {
    let complete = p.complete();
    line(ui, p.summary(), if complete { GREEN } else { GOLD });
    let total = p.pieces.len();
    if total > 0 {
        let (track, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.), egui::Sense::hover());
        ui.painter().rect_filled(track, 3, BORDER);
        use crate::planner::State;
        let count = |state| p.pieces.iter().filter(|c| c.state == state).count();
        let (board, hand, subs) = (
            count(State::Board),
            count(State::Hand) + p.held_behind_substitute,
            count(State::Substitute),
        );
        let mut x = track.left();
        for (n, color) in [(board, GREEN), (hand, Color32::from_rgb(201, 172, 255))] {
            let end = x + track.width() * n as f32 / total as f32;
            if end > x {
                ui.painter()
                    .rect_filled(track.with_min_x(x).with_max_x(end), 2, color);
            }
            x = end;
        }
        let mut detail = tf!(
            "На столе {board}  ·  В руке {hand}",
            "On board {board}  ·  In hand {hand}"
        );
        if subs > 0 {
            detail.push_str(&tf!("  ·  Замены {subs}", "  ·  Substitutes {subs}"));
        }
        small(ui, detail);
    }
    let shop = p
        .pieces
        .iter()
        .any(|c| matches!(c.state, crate::planner::State::Shop(_)));
    ui.label(
        RichText::new(p.target())
            .color(if complete {
                GREEN
            } else if shop {
                BLUE
            } else {
                MUTED
            })
            .small(),
    );
}

pub(crate) struct Action {
    pub label: String,
    pub title: String,
    pub card_id: Option<String>,
    pub budget: Option<(i32, i32)>,
    pub reasons: Vec<String>,
    pub color: Color32,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CardStyle {
    Full,
    Brief,
    Roll,
}
impl Action {
    pub fn summary(&self) -> String {
        let name = if self.label.is_empty() {
            self.title.clone()
        } else {
            format!("{}  ·  {}", self.label, self.title)
        };
        match self.budget {
            Some((cost, _)) => tf!("{name}  ·  {cost}\u{a0}зол.", "{name}  ·  {cost}\u{a0}gold"),
            None => name,
        }
    }
    pub fn show(&self, ui: &mut egui::Ui, art: &crate::art::Art) {
        self.show_card(ui, art, CardStyle::Full);
    }
    pub fn show_brief(&self, ui: &mut egui::Ui, art: &crate::art::Art) -> Rect {
        self.show_card(ui, art, CardStyle::Brief)
    }
    pub fn show_card(&self, ui: &mut egui::Ui, art: &crate::art::Art, style: CardStyle) -> Rect {
        let brief = style != CardStyle::Full;
        let roll = style == CardStyle::Roll;
        let size = egui::TextStyle::Body.resolve(ui.style()).size;
        let main = self.budget.is_some() || !self.label.is_empty();
        let accent = self.color;
        let frame = egui::Frame::new()
            .fill(tint(INK, accent, if main { 9 } else { 3 }))
            .stroke(egui::Stroke::new(
                1_f32,
                tint(INDIGO, accent, if main { 55 } else { 27 }),
            ))
            .inner_margin(egui::Margin::symmetric(12, 10))
            .corner_radius(10);
        ui.add_space(3.);
        let action = frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.;
            if main {
                let top = ui.cursor().min - egui::vec2(8., 6.);
                let wash = Rect::from_min_size(
                    top,
                    egui::vec2(ui.available_width() + 16., size * 1.6 + 10.),
                );
                ornament::wash(
                    ui.painter(),
                    wash,
                    accent.gamma_multiply(0.13),
                    Color32::TRANSPARENT,
                );
                let label = if self.label.is_empty() {
                    tr!("Совет на ход", "Turn advice")
                } else {
                    &self.label
                };
                ui.horizontal(|ui| {
                    let mut font = semibold((size * 0.92).clamp(12., 19.));
                    let price = self.budget.map(|(cost, _)| {
                        ui.painter().layout_no_wrap(
                            tf!("{cost} зол.", "{cost} gold"),
                            semibold(size * 0.91),
                            GOLD,
                        )
                    });
                    let reserve = price
                        .as_ref()
                        .map_or(0., |p| p.size().x + ui.spacing().item_spacing.x);
                    let (mark, _) =
                        ui.allocate_exact_size(egui::vec2(10., size * 1.22), egui::Sense::hover());
                    let available = (ui.available_width() - reserve).max(1.);
                    let uppercase = label.to_uppercase();
                    let heading_font = if roll {
                        semibold(size * 1.28)
                    } else {
                        font.clone()
                    };
                    let width = ui
                        .painter()
                        .layout_no_wrap(uppercase.clone(), heading_font.clone(), accent)
                        .size()
                        .x;
                    let label = if roll {
                        font.size =
                            (heading_font.size * (available / width).min(1.)).max(font.size);
                        uppercase
                    } else if width <= available {
                        uppercase
                    } else {
                        label.to_owned()
                    };
                    let caption = ui.allocate_ui_with_layout(
                        egui::vec2(available, size * 1.22),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.add(
                                egui::Label::new(RichText::new(label).font(font).color(accent))
                                    .wrap(),
                            );
                        },
                    );
                    ornament::gem(
                        ui.painter(),
                        Pos2::new(mark.center().x, caption.response.rect.center().y),
                        5.5,
                        accent,
                    );
                    if let Some(price) = price {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(price);
                        });
                    }
                });
                ui.add_space(7.);
            }
            ui.horizontal(|ui| {
                if let Some(id) = &self.card_id
                    && (!brief || ui.available_width() >= size * 10.)
                {
                    let side = (size * 3.1).clamp(32., 58.);
                    let (r, _) =
                        ui.allocate_exact_size(egui::Vec2::splat(side), egui::Sense::hover());
                    let p = ui.painter();
                    if let Some(tex) = art.texture(id) {
                        p.circle_filled(r.center(), side / 2. + 2., INK);
                        egui::Image::new((tex, r.size()))
                            .corner_radius((side / 2.).ceil() as u8)
                            .paint_at(ui, r);
                        p.circle_stroke(r.center(), side / 2., egui::Stroke::new(1.45_f32, LIGHT));
                        p.circle_stroke(
                            r.center(),
                            side / 2. + 3.,
                            egui::Stroke::new(1_f32, tint(INDIGO, BRASS, 82)),
                        );
                        ornament::gem(p, r.center_bottom(), 4., accent);
                    } else {
                        crate::meta_ui::portrait(ui, art, Some(id), &self.title, r);
                    }
                    ui.add_space(5.);
                }
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(&self.title)
                            .font(semibold(if main { (size * 1.2).min(26.) } else { size }))
                            .color(if main { TEXT } else { accent }),
                    );
                    if brief && let Some(fact) = self.reasons.first() {
                        small(ui, fact);
                    } else if let Some((_, left)) = self.budget {
                        let balance = tf!("Останется {left} зол.", "{left} gold left");
                        ui.label(RichText::new(balance).color(GOLD).strong());
                    }
                });
            });
            if brief {
                return;
            }
            if !self.reasons.is_empty() {
                ui.add_space(4.);
            }
            for reason in self.reasons.iter().take(2) {
                ui.label(RichText::new(reason).small().color(tint(TEXT, MUTED, 55)));
            }
        });
        if main {
            let r = action.response.rect;
            let c = r.right_bottom() - egui::vec2(34., 0.5);
            let dx = egui::vec2(17., 0.);
            ui.painter()
                .line_segment([c - dx, c + dx], egui::Stroke::new(1_f32, accent));
            ornament::gem(ui.painter(), c, 3.4, accent);
        }
        action.response.rect
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn light_system_theme_cannot_turn_the_companion_white() {
        let ctx = egui::Context::default();
        install(&ctx);
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let input = egui::RawInput {
                system_theme: Some(theme),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                assert!(ctx.style().visuals.dark_mode);
                assert_eq!(ctx.style().visuals.panel_fill, BACKGROUND);
                assert!(ctx.style().visuals.faint_bg_color.r() < 100);
            });
        }
    }

    #[test]
    fn match_header_and_tabs_fit_narrow_hud() {
        let ctx = egui::Context::default();
        install(&ctx);
        for (font_size, scale) in [(13, 0.65), (15, 1.), (19, 1.3)] {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let width = 310. * scale;
                    ui.set_width(width);
                    style(
                        ui,
                        &Settings {
                            font_size,
                            ..Default::default()
                        },
                        scale,
                    );
                    let actual = ui.vertical(|ui| {
                        ui.set_width(width);
                        let names = [(1, "Матч"), (2, "Сборки"), (3, "План"), (4, "Продажа")];
                        assert_eq!(tabs(ui, names, 2, false, scale), None);
                        for (_, name) in names {
                            let text =
                                ornament::tab_label(ui.painter(), name, scale, width / 4., TEXT);
                            assert!(text.size().x + 4. * scale <= width / 4.);
                        }
                        tavern_turn(ui, 12);
                    });
                    assert!(
                        actual.response.rect.width() <= width + 1.,
                        "scale {scale} expected {width}, got {:?}, parent {:?}",
                        actual.response.rect,
                        ui.max_rect()
                    );
                    assert!(actual.response.rect.height() < 160. * scale);
                });
            });
        }
    }
    #[test]
    fn bonuses_wrap_inside_the_panel() {
        let ctx = egui::Context::default();
        install(&ctx);
        let values = [
            "Бесплатных роллов 2",
            "След. ход +3 зол.",
            "Спеллы +20/+20",
            "Самоцветы +15/+17",
            "Таверна +8/+6",
            "Звери +11/+12",
            "Нежить +33 атаки",
        ]
        .map(String::from);
        for scale in [0.65, 1., 1.3] {
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let width = 310. * scale;
                    ui.set_width(width);
                    style(ui, &Default::default(), scale);
                    let row = ui.vertical(|ui| {
                        ui.set_width(width);
                        bonuses(ui, &values);
                    });
                    assert!(
                        row.response.rect.width() <= width + 1.,
                        "{scale} {:?}",
                        row.response.rect
                    );
                });
            });
        }
    }

    #[test]
    fn strategy_fits_narrow_hud() {
        let ctx = egui::Context::default();
        install(&ctx);
        for (font_size, scale) in [(13, 0.65), (15, 1.), (19, 1.3)] {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let width = 310. * scale;
                    ui.set_width(width);
                    style(
                        ui,
                        &Settings {
                            font_size,
                            ..Default::default()
                        },
                        scale,
                    );
                    let area = ui.vertical(|ui| {
                        ui.set_width(width);
                        outlook(
                            ui,
                            "Усиль стол до боя",
                            "На столе · солянка\nЗа 2 хода без замен · суммарно +24/+24",
                            true,
                        );
                    });
                    assert!(
                        area.response.rect.width() <= width + 1.,
                        "{scale}: {:?}",
                        area.response.rect
                    );
                });
            });
        }
    }

    #[test]
    fn seven_sales_fit_the_hud_at_both_font_limits() {
        for (font_size, scale) in [(13, 0.85), (19, 1.30)] {
            let ctx = egui::Context::default();
            install(&ctx);
            let settings = Settings {
                font_size,
                ..Default::default()
            };
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::Area::new(egui::Id::new("sale-test"))
                    .constrain(false)
                    .show(ctx, |ui| {
                        let width = 310. * scale;
                        ui.set_width(width);
                        style(ui, &settings, scale);
                        let area = ui
                            .vertical(|ui| {
                                sale_header(ui);
                                for slot in 1..=7 {
                                    let c = crate::recruit::RecruitCard {
                                        slot,
                                        attack: Some(1234),
                                        health: Some(5678),
                                        ..Default::default()
                                    };
                                    let row = crate::purchase::sale::Review {
                                        gold: Some(5),
                                        share: Some(17.),
                                        selected: slot == 3,
                                        protected: slot != 3,
                                        reason: "Эффект важен или неизвестен",
                                    };
                                    sale_row(
                                        ui,
                                        &c,
                                        "Существо с очень длинным названием",
                                        &row,
                                        true,
                                    );
                                }
                            })
                            .response
                            .rect;
                        assert!(area.width() <= width + 1., "{area:?}");
                        assert!(area.height() <= 305. * scale, "{area:?}");
                    });
            });
        }
    }

    #[test]
    fn cyrillic_actions_fit_the_panel_at_both_font_limits() {
        for (font_size, scale) in [(13, 0.85), (19, 1.30)] {
            let ctx = egui::Context::default();
            install(&ctx);
            let settings = Settings {
                font_size,
                ..Default::default()
            };
            let art = crate::art::Art::new(None);
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                egui::Area::new(egui::Id::new("hud-test"))
                    .fixed_pos(Pos2::ZERO)
                    .constrain(false)
                    .show(ctx, |ui| {
                        egui::Frame::new().inner_margin(10).show(ui, |ui| {
                            let width = 310. * scale;
                            ui.set_width(width);
                            style(ui, &settings, scale);
                            let font = egui::TextStyle::Body.resolve(ui.style());
                            assert!(ui.fonts(|fonts| fonts.has_glyph(&font, 'Ж')));
                            let response = ui.vertical(|ui| {
                                Action {
                                    label: "Разыграй Tavern Coin ×1 + Wealthy Bounty ×1".into(),
                                    card_id: Some("".into()),
                                    title: "Мурлок-волнолов".into(),
                                    budget: Some((3, 2)),
                                    reasons: vec![
                                        "Создаёт пару".into(),
                                        "Подходит силе героя".into(),
                                    ],
                                    color: GREEN,
                                }
                                .show(ui, &art);
                            });
                            assert!(
                                response.response.rect.width() <= width + 1.,
                                "expected {width}, measured {:?} margin {:?}",
                                response.response.rect,
                                ui.max_rect()
                            );
                            assert!(
                                response.response.rect.height() < 250.,
                                "font {font_size}, rect {:?}",
                                response.response.rect
                            );
                        });
                    });
            });
            assert!(!output.shapes.is_empty());
        }
    }
    #[test]
    fn hero_slots_match_reference_and_avoid_confirm() {
        let g = Rect::from_min_size(Pos2::ZERO, Vec2::new(1920., 1080.));
        let r = hero_rects(g, &[1, 2, 3, 4]).unwrap();
        for (rect, x) in r.iter().zip([152., 251., 350., 450.]) {
            assert!((rect.center().x / 1920. * 602. - x).abs() < 4.);
            assert!(rect.top() > 0.24 * 1080. && rect.bottom() < 0.305 * 1080.);
        }
        assert!(hero_rects(g, &[1, 3]).is_none());
        assert!(hero_rects(g, &[1, 2, 3]).is_none());
    }
    #[test]
    fn discover_recommends_one_slot_without_buy_or_price_text() {
        let best = discover_tag(Some("Tribe fit"), true, 2).unwrap();
        assert_eq!(best.title, "БЕРИ №2");
        assert_eq!(best.detail, "СИНЕРГИЯ");
        assert_eq!(best.accent, Accent::Buy);
        assert_eq!(discover_tag(None, true, 1).unwrap().title, "БЕРИ №1");
        assert_eq!(
            discover_tag(Some("Pair"), false, 3).unwrap().accent,
            Accent::Pair
        );
        assert!(discover_tag(None, false, 3).is_none());
    }
    #[test]
    fn suppress_noise_and_preserve_priority() {
        assert!(tag(None, false, false, false).is_none());
        assert!(tag(Some("Known spell fit"), false, false, false).is_none());
        assert_eq!(
            tag(Some("Pair"), true, false, false).unwrap().detail,
            "ПАРА"
        );
        assert_eq!(
            tag(Some("Triple"), false, true, true).unwrap().accent,
            Accent::Fit
        );
    }
}
