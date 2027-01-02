use super::*;
use crate::{art::Art, planner::Tip, recruit::OpponentBoard};
use egui::{Align2, RichText, Ui};

pub(super) fn over_move(game: Rect, tip: &Tip, p: Pos2) -> bool {
    let h = crate::spatial::field_height(game);
    let pitch = h * 0.1296;
    let center = game.center();
    let x = |slot: u32| center.x + (slot as f32 - (tip.count + 1) as f32 / 2.) * pitch;
    let gap = x(tip.to)
        + if tip.to < tip.from {
            -pitch / 2.
        } else {
            pitch / 2.
        };
    let y = (p.y - center.y) / h;
    ((-0.055..0.).contains(&y)
        && ((p.x - x(tip.from)).abs() < pitch * 0.52 || (p.x - gap).abs() < pitch * 0.32))
        || ((0.0..0.185).contains(&y) && (p.x - x(tip.from)).abs() < pitch * 0.48)
}

impl Overlay {
    pub(super) fn position_tip(&self) -> Option<&Tip> {
        if self.hidden() || self.minimal() || !self.settings.widgets.position_enabled() {
            return None;
        }
        self.plan.position.as_ref()
    }

    pub(super) fn show_preparation(
        &self,
        ui: &mut Ui,
        s: &RecruitSnapshot,
        hint: &PurchaseHint<'_>,
        primary: bool,
    ) {
        let plan = self.hud.tab == Tab::Action;
        if !plan && self.hovered.is_some() && !primary {
            return;
        }
        let combined = if !plan && self.hovered.is_none() {
            self.show_next(ui, s, hint)
        } else {
            None
        };
        let Some(tip) = self.position_tip() else {
            return;
        };
        let page = Page {
            tip,
            board: &s.board,
            art: &self.art,
            name: &|c| self.name(c).to_owned(),
            enemy: self
                .log
                .game
                .recruit
                .next_board()
                .filter(|_| combined.is_none()),
            odds: if plan && self.settings.show_odds {
                self.battle.order_odds(s, &tip.order())
            } else {
                None
            },
        };
        if plan {
            page.compare(ui, |r| self.settings.hover_details && self.build_ui.over(r));
        } else {
            let r = combined.unwrap_or_else(|| page.quick(ui, primary));
            if self.settings.hover_details && (self.hovered_position || self.build_ui.over(r)) {
                page.evidence(ui, true);
            }
        }
    }
}

struct Page<'a> {
    tip: &'a Tip,
    board: &'a [RecruitCard],
    art: &'a Art,
    name: &'a dyn Fn(&RecruitCard) -> String,
    enemy: Option<&'a OpponentBoard>,
    odds: Option<(u32, [u32; 2])>,
}
pub(super) fn destination(t: &Tip) -> String {
    match t.to {
        1 => tr!("на левый край", "far left").into(),
        n if n == t.count => tr!("на правый край", "far right").into(),
        n if n < t.from => tf!("перед №{n}", "before #{n}"),
        n => tf!("после №{n}", "after #{n}"),
    }
}

impl Page<'_> {
    fn source(&self) -> &RecruitCard {
        &self.board[self.tip.from as usize - 1]
    }
    fn quick(&self, ui: &mut Ui, primary: bool) -> Rect {
        let c = self.source();
        let name = (self.name)(c);
        let label = tf!(
            "Перед боем · №{} → {}",
            "Before combat · #{} → {}",
            c.slot,
            destination(self.tip)
        );
        if primary {
            return hud::Action {
                label,
                title: name,
                card_id: c.card_id.clone(),
                budget: None,
                color: GOLD,
                reasons: vec![self.tip.reason.clone()],
            }
            .show_brief(ui, self.art);
        }
        ui.add_space(4.);
        egui::Frame::new()
            .fill(hud::tint(hud::SURFACE, GOLD, 5))
            .inner_margin(8)
            .corner_radius(8)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    crate::meta_ui::small_portrait(ui, self.art, c.card_id.as_deref(), &name, 34.);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(label).small().color(GOLD));
                        ui.label(RichText::new(name).strong().color(TEXT));
                    });
                });
                hud::small(ui, &self.tip.reason);
            })
            .response
            .rect
    }
    fn related(&self, ui: &mut Ui, c: &RecruitCard, label: String) {
        let name = (self.name)(c);
        ui.horizontal(|ui| {
            crate::meta_ui::small_portrait(ui, self.art, c.card_id.as_deref(), &name, 35.);
            ui.vertical(|ui| {
                ui.label(RichText::new(label).small().color(BLUE));
                ui.label(RichText::new(name).color(TEXT));
            });
        });
    }
    fn evidence(&self, ui: &mut Ui, hover: bool) {
        let t = self.tip;
        if hover {
            let anchor = &self.board[t.to as usize - 1];
            let label = if t.to < t.from {
                tf!("Поставь перед №{}", "Place before #{}", t.to)
            } else {
                tf!("Поставь после №{}", "Place after #{}", t.to)
            };
            self.related(ui, anchor, label);
        }
        if let Some(slot) = t.ally
            && (!hover || slot != t.to)
            && let Some(c) = self.board.iter().find(|c| c.slot == slot)
        {
            self.related(
                ui,
                c,
                tf!("На твоём столе · №{slot}", "On your board · #{slot}"),
            );
        }
        if let Some((turn, slot)) = t.opponent
            && let Some(o) = self.enemy.filter(|o| o.turn == turn)
            && let Some(c) = o.cards.iter().find(|c| c.slot == slot)
        {
            self.related(
                ui,
                c,
                tf!("У соперника на ходу {turn}", "Opponent on turn {turn}"),
            );
        }
        if hover && !t.exposed.is_empty() {
            let names = self
                .board
                .iter()
                .filter(|b| t.exposed.contains(&b.slot))
                .map(self.name)
                .collect::<Vec<_>>()
                .join(", ");
            ui.label(
                RichText::new(tf!(
                    "Сейчас под угрозой · {names}",
                    "Currently exposed · {names}"
                ))
                .small()
                .color(WARN),
            );
        }
    }

    fn row(
        &self,
        ui: &mut Ui,
        order: &[u32],
        after: bool,
        over: &impl Fn(Rect) -> bool,
    ) -> Option<u32> {
        let t = self.tip;
        let color = if after { GREEN } else { GOLD };
        let slot = if after { t.to } else { t.from };
        let caption = if after {
            tf!("После · №{slot}", "After · #{slot}")
        } else {
            tf!("Сейчас · №{slot}", "Now · #{slot}")
        };
        ui.label(RichText::new(caption).small().strong().color(color));
        let width = ui.available_width();
        let step = (width / order.len() as f32).min(60.);
        let side = (step - 6.).min(46.);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, side + 22.), egui::Sense::hover());
        let start = rect.center().x - step * order.len() as f32 / 2.;
        let mut selected = None;
        for (i, &id) in order.iter().enumerate() {
            let c = &self.board[id as usize - 1];
            let x = start + step * (i as f32 + 0.5);
            let r = Rect::from_center_size(
                Pos2::new(x, rect.top() + side / 2. + 3.),
                Vec2::splat(side),
            );
            crate::meta_ui::portrait(ui, self.art, c.card_id.as_deref(), &(self.name)(c), r);
            let danger = !after && t.exposed.contains(&id);
            let mark = if id == t.from {
                Some(color)
            } else if danger {
                Some(WARN)
            } else {
                None
            };
            if let Some(tone) = mark {
                ui.painter().rect_stroke(
                    r.expand(1.),
                    8,
                    egui::Stroke::new(2_f32, tone),
                    egui::StrokeKind::Outside,
                );
            }
            let symbol = if danger { "! " } else { "" };
            ui.painter().text(
                Pos2::new(x, r.bottom() + 4.),
                Align2::CENTER_TOP,
                format!("{symbol}№{}", i + 1),
                hud::semibold(12.),
                mark.unwrap_or(MUTED),
            );
            if over(r) {
                selected = Some(id);
            }
        }
        selected
    }
    fn compare(&self, ui: &mut Ui, over: impl Fn(Rect) -> bool) {
        ui.add_space(4.);
        hud::phase_heading(
            ui,
            tr!("Расстановка", "Positioning"),
            hud::ornament::Glyph::Cards,
            GOLD,
        );
        let t = self.tip;
        let now = (1..=t.count).collect::<Vec<_>>();
        let after = t.order();
        let a = self.row(ui, &now, false, &over);
        let b = self.row(ui, &after, true, &over);
        let c = self.source();
        ui.add_space(3.);
        ui.label(
            RichText::new(format!("{} → {}", (self.name)(c), destination(t)))
                .strong()
                .color(GREEN),
        );
        hud::small(ui, &t.reason);
        if let Some(id) = a.or(b) {
            let unit = &self.board[id as usize - 1];
            let next = after.iter().position(|&x| x == id).unwrap() + 1;
            let stats = unit
                .attack
                .zip(unit.health)
                .map(|(a, h)| format!(" · {a}/{h}"))
                .unwrap_or_default();
            self.related(
                ui,
                unit,
                tf!("№{id} → №{next}{stats}", "#{id} → #{next}{stats}"),
            );
            if let Some(face) = self
                .art
                .display(unit.card_id.as_deref())
                .filter(|f| !f.text.is_empty())
            {
                hud::small(ui, &face.text);
            }
        } else {
            self.evidence(ui, false);
        }
        if let Some((turn, [before, after])) = self.odds {
            ui.separator();
            ui.label(
                RichText::new(tf!(
                    "Пробный бой · победа {before}% → {after}%",
                    "Practice combat · win {before}% → {after}%"
                ))
                .strong()
                .color(BLUE),
            );
            hud::small(
                ui,
                tf!(
                    "Против состава с хода {turn}",
                    "Against the turn {turn} board"
                ),
            );
        }
    }
}

#[cfg(test)]
pub(super) mod tests;
