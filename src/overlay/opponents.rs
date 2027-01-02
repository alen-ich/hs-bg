use super::*;
use crate::{
    art::Art,
    planner::{Tip, counter::Counter},
    recruit::{OpponentBoard, OpponentPreview},
    widgets::scout,
};
use egui::{RichText, Ui};

impl Overlay {
    // A board-specific move belongs in this card. Return its hover area so
    // the positioning panel can keep the same details without a second callout.
    pub(super) fn show_next(
        &self,
        ui: &mut Ui,
        s: &RecruitSnapshot,
        hint: &PurchaseHint<'_>,
    ) -> Option<Rect> {
        if self.hidden()
            || self.minimal()
            || !self.settings.show_opponents
            || !self.settings.widgets.opponent_enabled()
        {
            return None;
        }
        let preview = self.log.game.recruit.next_preview()?;
        Next {
            preview,
            s,
            art: &self.art,
            name: &|c| self.name(c).to_owned(),
            tip: self.position_tip(),
            counter: self
                .plan
                .focus
                .counter
                .as_ref()
                .filter(|tech| self.settings.show_purchase && matches!(hint, PurchaseHint::Buy {card,needs_slot:false,..} if tech.matches(card))),
        }
        .show(ui)
    }
}

struct Next<'a> {
    preview: OpponentPreview<'a>,
    s: &'a RecruitSnapshot,
    art: &'a Art,
    name: &'a dyn Fn(&RecruitCard) -> String,
    tip: Option<&'a Tip>,
    counter: Option<&'a Counter>,
}

fn danger(art: &Art, c: &RecruitCard) -> Option<(u8, &'static str)> {
    let t = c.combat;
    if let Some(label) = scout::special(art, c) {
        return Some((6, label));
    }
    if t.taunt && (t.venomous || t.poisonous) {
        return Some((5, tr!("Провокация с ядом", "Venomous Taunt")));
    }
    if t.taunt && t.divine_shield {
        return Some((4, tr!("Провокация со щитом", "Shielded Taunt")));
    }
    if t.venomous || t.poisonous {
        return Some((
            3,
            if t.poisonous {
                tr!("Ядовитость", "Poisonous")
            } else {
                tr!("Яд", "Venomous")
            },
        ));
    }
    if t.windfury {
        return Some((2, tr!("Неистовство ветра", "Windfury")));
    }
    if t.taunt {
        return Some((1, tr!("Провокация", "Taunt")));
    }
    None
}

impl<'a> Next<'a> {
    fn recent(&self) -> Option<&'a OpponentBoard> {
        self.preview
            .board
            .filter(|b| b.player == self.preview.player && b.recent(self.s.turn))
    }
    fn movement(&self) -> Option<(&'a Tip, &'a RecruitCard)> {
        let enemy = self.recent()?;
        let t = self.tip?;
        let (seen, slot) = t.opponent?;
        if seen != enemy.turn || self.s.board.len() != t.count as usize {
            return None;
        }
        Some((t, enemy.cards.iter().find(|c| c.slot == slot)?))
    }
    fn offer(&self) -> Option<(&'a Counter, &'a RecruitCard)> {
        let counter = self.counter?;
        if counter.turn != self.recent()?.turn {
            return None;
        }
        let slot = counter.slot?;
        let card = self
            .s
            .shop
            .iter()
            .find(|c| c.slot == slot && counter.matches(c))?;
        Some((counter, card))
    }
    fn show(&self, ui: &mut Ui) -> Option<Rect> {
        let p = &self.preview;
        let title = p.title();
        let movement = self.movement();
        ui.add_space(5.);
        let rect = egui::Frame::new()
            .fill(hud::tint(hud::SURFACE, BLUE, 4))
            .stroke(egui::Stroke::new(1_f32, hud::tint(hud::SURFACE, BLUE, 28)))
            .corner_radius(9)
            .inner_margin(9)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    crate::meta_ui::small_portrait(ui, self.art, p.hero_id, &title, 43.);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(tf!("Далее · {title}", "Next · {title}"))
                                .strong()
                                .color(GOLD),
                        );
                        let info = p.info();
                        if !info.is_empty() {
                            hud::small(ui, info);
                        }
                    });
                });
                ui.label(RichText::new(p.last_seen()).small().color(if p.stale() {
                    GOLD
                } else {
                    BLUE
                }));
                let Some(b) = p.board else { return };
                if self.recent().is_none() || b.cards.is_empty() {
                    hud::small(ui, scout::composition(b));
                    return;
                }
                if movement.is_none()
                    && let Some((tech, card)) = self.offer()
                {
                    ui.label(RichText::new(tech.threat).strong().color(WARN));
                    let slot = card.slot;
                    hud::small(
                        ui,
                        tf!("В лавке №{slot} · {}", "Shop #{slot} · {}", tech.answer),
                    );
                    return;
                }
                let threat = movement.map(|(_, c)| c).or_else(|| {
                    b.cards
                        .iter()
                        .max_by_key(|c| (danger(self.art, c).map_or(0, |d| d.0), c.attack))
                });
                let Some(c) = threat else { return };
                let label = danger(self.art, c).map(|d| d.1);
                if label.is_none() && movement.is_none() {
                    hud::small(ui, scout::composition(b));
                    return;
                }
                let name = (self.name)(c);
                let stats = c
                    .attack
                    .zip(c.health)
                    .map(|(a, h)| format!(" · {a}/{h}"))
                    .unwrap_or_default();
                ui.horizontal(|ui| {
                    crate::meta_ui::small_portrait(ui, self.art, c.card_id.as_deref(), &name, 36.);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(label.unwrap_or(tr!("На прошлом столе", "Last seen")))
                                .small()
                                .strong()
                                .color(WARN),
                        );
                        hud::small(ui, format!("{name}{stats}"));
                    });
                });
                if let Some((t, _)) = movement {
                    let own = &self.s.board[t.from as usize - 1];
                    let unit = (self.name)(own);
                    let dest = match t.to {
                        1 => tr!("в начало", "first").to_owned(),
                        n if n == t.count => tr!("в конец", "last").to_owned(),
                        _ => position::destination(t),
                    };
                    ui.label(
                        RichText::new(tf!("{unit} №{} → {dest}", "{unit} #{} → {dest}", t.from))
                            .strong()
                            .color(GREEN),
                    );
                    if t.exposed.len() == 2 {
                        hud::small(
                            ui,
                            tr!(
                                "На краю под ударом один сосед вместо двух.",
                                "At the edge only one neighbor is exposed instead of two."
                            ),
                        );
                    } else {
                        hud::small(ui, &t.reason);
                    }
                }
            })
            .response
            .rect;
        movement.map(|_| rect)
    }
}

#[cfg(test)]
mod tests;
