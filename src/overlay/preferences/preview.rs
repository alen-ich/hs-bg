//! Local examples only. No game state, input hooks or live simulation.
use super::*;
use crate::{battle::Impact, hud::forecast};
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense};

fn example(ui: &mut Ui, label: &str, draw: impl FnOnce(&mut Ui)) {
    ui.add_space(3.);
    ui.label(
        RichText::new(tf!("Пример · {label}", "Preview · {label}"))
            .color(BLUE)
            .small(),
    );
    egui::Frame::new()
        .fill(hud::BACKGROUND)
        .corner_radius(8)
        .inner_margin(10)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            draw(ui);
        });
}

pub(super) fn panel(ui: &mut Ui, s: &Settings) {
    example(ui, tr!("Панель в игре", "In-game panel"), |ui| {
        let scale = super::super::panel_scale(s.hud_scale, ui.available_width());
        let w = super::super::WIDTH * scale;
        let pad = (ui.available_width() - w - 22.).max(0.);
        let bg = ui.painter().add(egui::Shape::Noop);
        let row = ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            if s.dock_right {
                ui.add_space(pad);
            }
            ui.vertical(|ui| {
                ui.set_width(w + 22.);
                hud::panel(ui, s.opacity, |ui| {
                    ui.set_width(w);
                    hud::style(ui, s, scale);
                    hud::tabs(
                        ui,
                        super::super::Tab::ALL.map(super::super::Tab::key),
                        1,
                        false,
                        scale,
                    );
                    hud::turn_header(ui, 7, Some(7));
                    let hint = if s.practice {
                        tr!("Показать совет · 3", "Reveal tip · 3")
                    } else if s.show_purchase {
                        tr!("Купить №3", "Buy #3")
                    } else {
                        tr!("Таверна 4", "Tavern tier 4")
                    };
                    ui.label(
                        RichText::new(hint)
                            .font(hud::semibold(hud::body_size(s, scale)))
                            .color(GREEN),
                    );
                    if s.counters {
                        ui.label(tr!("Бесплатных роллов 2", "Free refreshes 2"));
                    }
                });
            });
        });
        let area = Rect::from_min_max(
            row.response.rect.min,
            egui::pos2(ui.max_rect().right(), row.response.rect.bottom()),
        );
        let felt = Color32::from_rgb(44, 56, 65);
        let mut board = vec![egui::Shape::rect_filled(area, 6, felt)];
        let pitch = (pad / 5.).clamp(30., 52.);
        let center = if s.dock_right {
            area.left() + pad.max(172.) / 2.
        } else {
            area.right() - pad.max(172.) / 2.
        };
        for (row, n) in [(0.28, 3), (0.72, 4)] {
            for i in 0..n {
                let pos = egui::pos2(
                    center + (i as f32 - (n - 1) as f32 / 2.) * pitch,
                    area.top() + area.height() * row,
                );
                let selected = row < 0.5 && i == 2 && s.show_purchase && !s.practice;
                let edge = if selected {
                    GREEN
                } else {
                    hud::tint(felt, MUTED, 25)
                };
                let slot = Rect::from_center_size(pos, vec2(pitch * 0.78, pitch));
                board.push(egui::Shape::rect_filled(slot, 12, edge));
                board.push(egui::Shape::rect_filled(
                    slot.shrink(2.),
                    10,
                    hud::tint(felt, edge, 18),
                ));
            }
        }
        ui.painter().set(bg, egui::Shape::Vec(board));
    });
    if !s.enabled {
        hud::small(
            ui,
            tr!(
                "Панель скрыта в игре. Включи её в разделе «Основные».",
                "Panel hidden in game. Enable it in General."
            ),
        );
    }
}

pub(super) fn labels(ui: &mut Ui, title: &str, items: &[&str], highlight: usize) {
    example(ui, title, |ui| {
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.), Sense::hover());
        for (i, label) in items.iter().enumerate() {
            let w = area.width() / items.len() as f32;
            let cell =
                Rect::from_min_size(area.min + vec2(i as f32 * w, 0.), vec2(w, area.height()))
                    .shrink2(vec2(3., 0.));
            let color = if highlight == i { GREEN } else { MUTED };
            ui.painter().rect_filled(
                cell,
                6,
                hud::tint(hud::SURFACE, color, if highlight == i { 18 } else { 6 }),
            );
            ui.painter().text(
                cell.center(),
                Align2::CENTER_CENTER,
                *label,
                hud::semibold(14.),
                color,
            );
        }
    });
}

pub(super) fn row(ui: &mut Ui, current: RowLayout, default: RowLayout, n: usize) {
    let game = Rect::from_min_size(Pos2::ZERO, vec2(1920., 1080.));
    let Some(slots) = current.slot_rects(game, n) else {
        ui.colored_label(
            WARN,
            tr!(
                "Метки выходят за границы экрана.",
                "Markers extend beyond the screen."
            ),
        );
        return;
    };
    let width = ui.available_width().min(418.);
    let (area, _) = ui.allocate_exact_size(vec2(width, width * 9. / 16.), Sense::hover());
    let p = ui.painter_at(area);
    p.rect_filled(area, 6, hud::BACKGROUND);
    let scale = width / game.width();
    for slot in default.slot_rects(game, n).unwrap_or_default() {
        let offset = if n == 3 { -146. } else { 110. };
        let center = area.min + (slot.center().to_vec2() + vec2(0., offset)) * scale;
        p.rect_filled(
            Rect::from_center_size(center, vec2(slot.width() * scale, 160. * scale)),
            6,
            hud::RAISED,
        );
    }
    for (i, slot) in slots.iter().enumerate() {
        let center = area.min + slot.center().to_vec2() * scale;
        let cell = Rect::from_center_size(center, vec2(slot.width() * scale, 16.));
        p.rect_filled(cell, 3, hud::tint(hud::RAISED, BLUE, 28));
        p.text(
            center,
            Align2::CENTER_CENTER,
            i + 1,
            hud::semibold(12.),
            TEXT,
        );
    }
}

pub(super) fn forecast(ui: &mut Ui, previous: bool) {
    let damage = Some([
        Impact {
            damage_tenths: Some([84; 2]),
            lethal_tenths: Some([143; 2]),
        },
        Impact {
            damage_tenths: Some([22; 2]),
            lethal_tenths: Some([12; 2]),
        },
    ]);
    example(ui, tr!("Бой 10", "Fight 10"), |ui| strip(ui, damage));
    if previous {
        example(
            ui,
            tr!("В таверне после боя", "In the Tavern after combat"),
            |ui| strip(ui, None),
        );
    }
}
fn strip(ui: &mut Ui, damage: Option<[Impact; 2]>) {
    let size = vec2(
        ui.available_width()
            .min(if damage.is_some() { 440. } else { 315. }),
        if damage.is_some() { 72. } else { 40. },
    );
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), size.y), Sense::hover());
    let area = Rect::from_center_size(row.center(), size);
    for item in forecast::layout(area, [68, 9, 23], damage, false) {
        match item {
            forecast::Item::Fill(rect, color) => {
                ui.painter().rect_filled(rect, 0, color);
            }
            forecast::Item::Text {
                rect,
                text,
                size,
                bold,
                color,
            } => {
                let font = if bold {
                    hud::semibold(size)
                } else {
                    FontId::proportional(size)
                };
                ui.painter()
                    .text(rect.center(), Align2::CENTER_CENTER, text, font, color);
            }
        }
    }
}
