use super::*;
use crate::{
    art::Art,
    planner::Role,
    purchase::{self, shop},
    settings::Help,
};
use egui::{RichText, Ui};

fn step(
    s: &RecruitSnapshot,
    c: &RecruitCard,
    hint: &PurchaseHint<'_>,
    triple: bool,
) -> Option<Marker> {
    use PurchaseHint::*;
    let same = |card: &RecruitCard| card.entity_id == c.entity_id && card.slot == c.slot;
    let (title, accent) = match hint {
        Buy {
            card,
            cost,
            needs_slot,
            ..
        } if same(card) => {
            let verb = if *needs_slot {
                tr!("В запас", "Hold")
            } else if triple {
                tr!("Триплет", "Triple")
            } else {
                tr!("Купи", "Buy")
            };
            (tf!("{verb} · {cost} з.", "{verb} · {cost}g"), Accent::Buy)
        }
        BuySpell { card, cost, .. } if same(card) => {
            (tf!("Купи · {cost} з.", "Buy · {cost}g"), Accent::Buy)
        }
        Freeze(card) if same(card) => (
            if s.actions.frozen.contains(&c.entity_id) {
                tr!("Заморожено", "Frozen")
            } else {
                tr!("Заморозь", "Freeze")
            }
            .into(),
            Accent::Bundle,
        ),
        SellFor { target, .. } if same(target) => {
            (tr!("После продажи", "After sale").into(), Accent::Fit)
        }
        Coins { minion, .. } if same(minion) => {
            (tr!("После монет", "After Coins").into(), Accent::Bundle)
        }
        Income {
            source: purchase::IncomeSource::Health(hp),
            card,
            ..
        }
        | Excavate {
            spell: Some((card, hp)),
            ..
        } if same(card) => (tf!("1 · {hp} ОЗ", "1 · {hp} HP"), Accent::Buy),
        Excavate { minion, cost, .. } if same(minion) => {
            (tf!("2 · Купи за {cost}", "2 · Buy {cost}g"), Accent::Bundle)
        }
        _ => return None,
    };
    Some(Marker {
        title,
        detail: String::new(),
        accent,
    })
}

pub(super) fn plate(
    s: &RecruitSnapshot,
    c: &RecruitCard,
    advice: Advice<'_>,
    hint: &PurchaseHint<'_>,
    cfg: &Settings,
    highlighted: bool,
    pin: bool,
) -> Option<Marker> {
    let minimal = cfg.help == Help::Minimal;
    let fit = if minimal {
        None
    } else {
        purchase::offer_fit(c, s, advice.hero, advice.focus)
    };
    let action = (cfg.show_purchase && !minimal)
        .then(|| step(s, c, hint, fit == Some("Triple")))
        .flatten();
    let core = highlighted || advice.focus.role(c) >= Role::Core;
    let counter = advice.focus.counter.as_ref().filter(|tech| {
        cfg.show_purchase
            && cfg.show_opponents
            && cfg.widgets.opponent_enabled()
            && !minimal
            && tech.matches(c)
            && tech.slot == Some(c.slot)
            && (1..=3).contains(&s.turn.saturating_sub(tech.turn))
            && fit != Some("Triple")
    });
    let mut marker = if let Some(mut m) = action {
        if let Some(tech) = counter
            && let PurchaseHint::Buy {
                cost,
                needs_slot: false,
                ..
            } = hint
        {
            m.title = tf!("{} · {cost} з.", "{} · {cost}g", tech.label);
        }
        m
    } else if minimal {
        hud::tag(None, highlighted, pin)?
    } else if let Some(tech) = counter {
        Marker {
            title: tech.label.into(),
            detail: String::new(),
            accent: Accent::Bundle,
        }
    } else if cfg.help == Help::Experienced && !pin && !core && fit != Some("Triple") {
        return None;
    } else if cfg.show_purchase
        && c.buy_cost.is_some()
        && !matches!(fit, Some("Triple" | "Pair"))
        && let Some(to) = shop::target(s, c, advice.focus)
    {
        Marker {
            title: tf!("Стол №{}", "Board #{}", to.slot),
            detail: String::new(),
            accent: Accent::Bundle,
        }
    } else {
        hud::tag(fit.filter(|f| *f != "Counter"), core, pin)?
    };
    if highlighted {
        marker.title = format!("★ {}", marker.title);
    }
    Some(marker)
}

impl Overlay {
    pub(super) fn inspect_shop(
        &self,
        ui: &mut Ui,
        s: &RecruitSnapshot,
        advice: Advice<'_>,
        hint: &PurchaseHint<'_>,
        compact: bool,
    ) {
        let Some(c) = self
            .hovered
            .and_then(|id| s.shop.iter().find(|c| c.entity_id == id))
        else {
            return;
        };
        let name = |c: &RecruitCard| self.name(c).to_owned();
        Inspection {
            art: &self.art,
            s,
            c,
            advice,
            first: (self.settings.show_purchase && !self.minimal()).then_some(hint),
            name: &name,
            core: self.core_card(self.highlighted_build(), c),
        }
        .show(ui);
        if !compact && let Some(m) = advice.meta.and_then(|m| m.signal(c, s.turn)) {
            hud::small(ui, m.label());
        }
    }
}

struct Inspection<'a> {
    art: &'a Art,
    s: &'a RecruitSnapshot,
    c: &'a RecruitCard,
    advice: Advice<'a>,
    first: Option<&'a PurchaseHint<'a>>,
    name: &'a dyn Fn(&RecruitCard) -> String,
    core: bool,
}

impl Inspection<'_> {
    fn show(&self, ui: &mut Ui) {
        let (s, c) = (self.s, self.c);
        let facts = shop::review(s, c, self.advice, self.art.catalogue.as_deref());
        let (balance, tradeoff) = shop::budget(s, c, self.first);
        let price = c
            .price_label()
            .unwrap_or_else(|| tr!("Цена неизвестна", "Price unknown").into());
        let role = self.advice.focus.role(c);
        let fit = match role {
            Role::MissingCore => Some(tr!("Не хватает в основе", "Missing core")),
            Role::Core => Some(tr!("Основа сборки", "Build core")),
            _ if self.core => Some(tr!("Основа сборки", "Build core")),
            Role::Support => Some(tr!("Поддержка сборки", "Build support")),
            Role::Tribe => Some(tr!("По расе", "Type fit")),
            Role::Other if self.advice.focus.active() && !c.spell => {
                Some(tr!("Вне сборки", "Off plan"))
            }
            _ => None,
        };
        let name = (self.name)(c);
        ui.add_space(6.);
        egui::Frame::new()
            .fill(hud::tint(hud::SURFACE, BLUE, 5))
            .stroke(egui::Stroke::new(1_f32, hud::tint(hud::SURFACE, BLUE, 34)))
            .inner_margin(9)
            .corner_radius(9)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let slot = c.slot;
                let primary = matches!(
                    self.first,
                    Some(PurchaseHint::Buy { card, .. } | PurchaseHint::BuySpell { card, .. })
                        if card.entity_id == c.entity_id
                );
                let mut line = fit.unwrap_or_default().to_owned();
                if !c.spell
                    && let Some((a, h)) = c.attack.zip(c.health)
                {
                    if !line.is_empty() {
                        line.push_str(" · ");
                    }
                    line.push_str(&format!("{a}/{h}"));
                }
                if primary {
                    let mut label = tf!("Разбор №{slot}", "Details #{slot}");
                    if !line.is_empty() {
                        label.push_str(&format!(" · {line}"));
                    }
                    ui.label(RichText::new(label).small().color(BLUE));
                } else {
                    let mut header = tf!("Лавка №{slot} · {price}", "Shop #{slot} · {price}");
                    if let Some(left) = balance {
                        header.push_str(&format!(" · {left}"));
                    }
                    ui.label(RichText::new(header).small().color(BLUE));
                    ui.horizontal(|ui| {
                        crate::meta_ui::small_portrait(
                            ui,
                            self.art,
                            c.card_id.as_deref(),
                            &name,
                            40.,
                        );
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&name).strong().color(TEXT));
                            if !line.is_empty() {
                                hud::small(ui, line);
                            }
                        });
                    });
                }
                let effect = self
                    .art
                    .display(c.card_id.as_deref())
                    .map(|f| f.text.as_str())
                    .filter(|t| !t.is_empty());
                let combo = self
                    .art
                    .catalogue
                    .as_deref()
                    .filter(|_| facts.target)
                    .and_then(|db| shop::roar_combo(s, c, self.first, db));
                let reason = if primary && !facts.linked.is_empty() {
                    effect.or(facts.reason.as_deref())
                } else {
                    facts.reason.as_deref().or(effect)
                };
                if let Some(reason) = combo.or(reason) {
                    ui.label(RichText::new(reason).small().color(TEXT));
                }
                if let Some(room) = facts.room {
                    ui.label(RichText::new(room).small().color(WARN));
                }
                if let Some(to) = facts.linked.first() {
                    let board = s.board.iter().any(|b| std::ptr::eq(b, *to));
                    let location = if facts.target {
                        tf!("Цель на столе · №{}", "Board target · #{}", to.slot)
                    } else if board {
                        tf!("На столе · №{}", "On board · #{}", to.slot)
                    } else {
                        tr!("В руке", "In hand").into()
                    };
                    ui.horizontal(|ui| {
                        for b in facts.linked.iter().take(3) {
                            crate::meta_ui::small_portrait(
                                ui,
                                self.art,
                                b.card_id.as_deref(),
                                &(self.name)(b),
                                32.,
                            );
                        }
                        ui.vertical(|ui| {
                            if facts.linked.len() == 1 {
                                hud::small(ui, location);
                                ui.label(RichText::new((self.name)(to)).small().color(TEXT));
                            } else {
                                hud::small(
                                    ui,
                                    tf!(
                                        "Связанные карты · {}",
                                        "Related cards · {}",
                                        facts.linked.len()
                                    ),
                                );
                            }
                        });
                    });
                }
                if let Some(note) = tradeoff {
                    ui.separator();
                    ui.label(RichText::new(note).small().color(GOLD));
                }
            });
    }
}

#[cfg(test)]
mod tests;
