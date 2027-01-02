use super::*;
use crate::{
    art::Art,
    planner::Role,
    purchase::discovery::{self, Choice, Report},
};
use egui::{RichText, Ui};

pub(super) fn hovered_slot(
    game: Rect,
    layout: RowLayout,
    offers: &[RecruitCard],
    cursor: Pos2,
) -> Option<u32> {
    if !(2..=4).contains(&offers.len()) {
        return None;
    }
    let plates = layout.placements(game, offers)?;
    let h = crate::spatial::field_height(game);
    let pitch = plates[1].center().x - plates[0].center().x;
    let y = game.center().y + h * (layout.label_y - RowLayout::discover_default().label_y);
    offers.iter().zip(plates).find_map(|(c, r)| {
        let card = Rect::from_center_size(
            Pos2::new(r.center().x, y),
            Vec2::new((pitch * 0.93).min(h * 0.26), h * 0.39),
        );
        (card.contains(cursor) || r.contains(cursor)).then_some(c.slot)
    })
}

fn marker(row: &Choice<'_>, pick: Option<u32>, thin: bool) -> Marker {
    let accent = if row.copies > 0 {
        Accent::Pair
    } else if row.role >= Role::Support {
        Accent::Fit
    } else if !row.linked.is_empty() {
        Accent::Bundle
    } else {
        Accent::Neutral
    };
    hud::discover_tag(
        row.tag,
        accent,
        pick == Some(row.card.slot),
        row.card.slot,
        thin,
    )
}

impl Overlay {
    pub(super) fn discover_report<'a>(
        &self,
        offers: &'a [RecruitCard],
        s: &'a RecruitSnapshot,
    ) -> Report<'a> {
        discovery::analyze(
            offers,
            s,
            &self.plan.focus,
            self.manacost.minions.as_ref(),
            self.hero_context().as_ref(),
            self.art.catalogue.as_deref(),
        )
    }

    pub(super) fn discover_markers(
        &self,
        game: Rect,
        offers: &[RecruitCard],
        context: Option<&RecruitSnapshot>,
    ) -> Vec<(Rect, Marker)> {
        if !self.settings.discover_labels || !(2..=4).contains(&offers.len()) {
            return vec![];
        }
        let Some(s) = context else { return vec![] };
        let Some(rects) = self.settings.discover_layout.placements(game, offers) else {
            return vec![];
        };
        let report = self.discover_report(offers, s);
        report
            .rows
            .iter()
            .zip(rects)
            .map(|(row, r)| (r, marker(row, report.pick, r.height() < 36.)))
            .collect()
    }

    pub(super) fn draw_discover(
        &self,
        ui: &mut Ui,
        offers: &[RecruitCard],
        context: Option<&RecruitSnapshot>,
        overview: bool,
        desktop: bool,
    ) {
        let Some(s) = context.filter(|_| offers.len() >= 2) else {
            hud::small(
                ui,
                tr!(
                    "Ожидаем варианты и данные стола…",
                    "Waiting for options and board data…"
                ),
            );
            for c in offers {
                ui.label(format!("№{}  {}", c.slot, self.name(c)));
            }
            return;
        };
        let page = Page {
            art: &self.art,
            report: self.discover_report(offers, s),
            name: &|c| self.name(c).to_owned(),
            snapshot: s,
            build: self.plan.focus.title.as_deref(),
            pinned: self
                .pinned_build
                .title()
                .is_some_and(|title| self.plan.focus.title.as_deref() == Some(title)),
        };
        if overview {
            page.compare(
                ui,
                if desktop {
                    self.manacost.minions.as_ref()
                } else {
                    None
                },
            );
        } else {
            page.quick(
                ui,
                self.hovered_discover,
                self.settings.hover_details && offers.len() <= 4,
            );
        }
    }
}

struct Page<'a> {
    report: Report<'a>,
    snapshot: &'a RecruitSnapshot,
    art: &'a Art,
    name: &'a dyn Fn(&RecruitCard) -> String,
    build: Option<&'a str>,
    pinned: bool,
}

impl Page<'_> {
    fn build_line(&self, ui: &mut Ui, row: Option<&Choice<'_>>) {
        let Some(title) = self.build else { return };
        let title = crate::i18n::build(title);
        let role = match row.map(|r| r.role) {
            Some(Role::MissingCore) => tr!("Не хватает в основе", "Missing core"),
            Some(Role::Core) => tr!("Основа", "Core"),
            Some(Role::Support) => tr!("Поддержка", "Support"),
            Some(Role::Tribe) => tr!("Подходит по расе", "Type fit"),
            Some(Role::Other) if row.is_some_and(|r| !r.card.spell) => {
                tr!("Вне сборки", "Off plan")
            }
            _ if self.pinned => tr!("Закреплено", "Pinned"),
            _ => tr!("Сборка", "Build"),
        };
        ui.label(
            RichText::new(format!("{role} · {title}"))
                .small()
                .color(GOLD),
        );
    }

    fn quick(&self, ui: &mut Ui, hover: Option<u32>, hover_enabled: bool) {
        let best = self.report.best();
        let hovered = self.report.rows.iter().find(|r| Some(r.card.slot) == hover);
        if best.is_none() {
            hud::small(
                ui,
                tr!(
                    "Нет надёжной рекомендации. Сравни варианты по клавише 3.",
                    "No reliable pick. Press 3 to compare."
                ),
            );
        }
        let Some(row) = hovered.or(best) else { return };
        let slot = row.card.slot;
        let picked = self.report.pick == Some(slot);
        if !picked && let Some(top) = best {
            ui.colored_label(
                GREEN,
                tf!(
                    "Бери №{} · {}",
                    "Pick #{} · {}",
                    top.card.slot,
                    (self.name)(top.card)
                ),
            );
        }
        let label = if picked {
            tf!("Бери №{slot}", "Pick #{slot}")
        } else {
            tf!("Вариант №{slot}", "Option #{slot}")
        };
        hud::Action {
            label: format!("{label}  ·  {}", row.tag),
            title: (self.name)(row.card),
            card_id: row.card.card_id.clone(),
            budget: None,
            reasons: vec![row.reason.clone()],
            color: if picked { GREEN } else { BLUE },
        }
        .show_brief(ui, self.art);
        if let Some(room) = &row.room {
            ui.label(RichText::new(room).small().color(WARN));
        }
        self.build_line(ui, Some(row));
        if hovered.is_some() {
            self.details(ui, row);
        } else if hover_enabled {
            hud::small(
                ui,
                tr!("Наведи на карту для разбора", "Hover a card for details"),
            );
        }
    }

    fn details(&self, ui: &mut Ui, row: &Choice<'_>) {
        if let Some(face) = self
            .art
            .display(row.card.card_id.as_deref())
            .filter(|face| !face.text.is_empty())
        {
            ui.add_space(3.);
            ui.label(RichText::new(&face.text).small().color(TEXT));
        }
        if row.linked.is_empty() {
            return;
        }
        ui.separator();
        let heading =
            if row.copies > 0 && row.linked.iter().all(|b| b.triple_id == row.card.triple_id) {
                tr!("Твои копии", "Your copies")
            } else if row.card.spell || row.card.combat.magnetic {
                tr!("Цель", "Target")
            } else {
                tr!("Связанные карты", "Related cards")
            };
        hud::line(ui, heading, BLUE);
        for c in row.linked.iter().take(3) {
            let on_board = self.snapshot.board.iter().any(|b| std::ptr::eq(b, *c));
            let name = (self.name)(c);
            ui.horizontal(|ui| {
                crate::meta_ui::small_portrait(ui, self.art, c.card_id.as_deref(), &name, 36.);
                ui.vertical(|ui| {
                    ui.label(RichText::new(name).color(TEXT));
                    hud::small(
                        ui,
                        if on_board {
                            tf!("На столе · №{}", "Board · #{}", c.slot)
                        } else {
                            tr!("В руке", "In hand").into()
                        },
                    );
                });
            });
        }
        if row.linked.len() > 3 {
            hud::small(ui, tf!("Ещё {}", "{} more", row.linked.len() - 3));
        }
    }

    fn compare(&self, ui: &mut Ui, meta: Option<&crate::minion_meta::MinionMeta>) {
        hud::phase_heading(
            ui,
            tr!("Сравнение карт", "Compare cards"),
            hud::ornament::Glyph::Cards,
            GOLD,
        );
        self.build_line(ui, None);
        if self.report.pick.is_none() {
            hud::small(ui, tr!("Нет надёжной рекомендации", "No reliable pick"));
        }
        for row in &self.report.rows {
            let c = row.card;
            let slot = c.slot;
            let best = self.report.pick == Some(slot);
            let color = marker(row, self.report.pick, false).accent.color();
            ui.add_space(3.);
            egui::Frame::new()
                .fill(hud::tint(hud::SURFACE, color, if best { 11 } else { 4 }))
                .stroke(egui::Stroke::new(
                    1_f32,
                    hud::tint(hud::SURFACE, color, if best { 60 } else { 22 }),
                ))
                .inner_margin(8)
                .corner_radius(8)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 2.;
                    let name = (self.name)(c);
                    ui.horizontal(|ui| {
                        crate::meta_ui::small_portrait(
                            ui,
                            self.art,
                            c.card_id.as_deref(),
                            &name,
                            40.,
                        );
                        ui.vertical(|ui| {
                            let label = if best {
                                tf!("Бери №{slot}", "Pick #{slot}")
                            } else {
                                format!("№{slot}")
                            };
                            let mut label = format!("{label} · {}", row.tag);
                            if row.role == Role::MissingCore && !row.linked.is_empty() {
                                label.push_str(tr!(" · Основа", " · Core"));
                            }
                            ui.label(RichText::new(label).small().color(color));
                            ui.label(RichText::new(name).strong().color(TEXT));
                        });
                    });
                    hud::small(ui, &row.reason);
                    if let Some(room) = &row.room {
                        ui.label(RichText::new(room).small().color(WARN));
                    }
                    if let Some(m) = meta.and_then(|m| m.signal(c, self.snapshot.turn)) {
                        hud::small(ui, m.label());
                    }
                });
        }
        hud::phase_keys(ui, &[("1", tr!("К совету", "Back to pick"))]);
    }
}

#[cfg(test)]
mod tests;
