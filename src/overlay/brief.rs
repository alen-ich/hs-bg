//! One decision on Match. Keep the full explanations in the desktop companion.
use super::*;
use crate::purchase::{self, PurchaseHint::*};

// The live game can grant Activate to a card whose printed text still says
// Battlecry. Only describe the matching ability, using the live price above it.
fn activation_effect(text: &str) -> Option<&str> {
    let (_, effect) = text
        .split_once("Activate (")
        .or_else(|| text.split_once("Активация ("))?;
    let (_, effect) = effect.split_once("):")?;
    let effect = effect.trim();
    (!effect.is_empty()).then_some(effect)
}

fn reserve_before_refresh(s: &RecruitSnapshot) -> Option<i32> {
    let (gold, cost, price) = (s.gold?, s.roll_cost?, purchase::observed_minion_price(s)?);
    (cost > 0 && gold >= price && gold - cost < price).then_some(price)
}

fn brief_purchase(
    card: &mut hud::Action,
    slot: u32,
    needs_slot: bool,
    build: Option<&str>,
    pinned_core: bool,
) {
    card.label = if needs_slot {
        tf!("Купи №{slot} в запас", "Buy #{slot} to hold")
    } else {
        tf!("Купи №{slot} в лавке", "Buy #{slot} in shop")
    };
    // The full explanation starts with the hold instruction already in the heading.
    if needs_slot && card.reasons.len() > 1 {
        card.reasons.remove(0);
    }
    // Leave higher priority explanations (triples and counters) intact.
    if let Some(title) = build
        && let Some(reason) = card.reasons.first_mut()
        && let Some(why) = reason.strip_suffix(&format!(" · {title}"))
    {
        *reason = if pinned_core {
            tr!(
                "Ключевая карта закреплённой сборки",
                "Core card for your pinned build"
            )
            .into()
        } else {
            format!("{why} · {}", crate::i18n::build(title))
        };
    }
}

#[cfg(test)]
pub(super) fn sample_purchase() -> hud::Action {
    let mut card = hud::Action {
        label: String::new(),
        card_id: Some("BG26_ICC_901".into()),
        title: tr!("Чародейка драккари", "Drakkari Enchanter").into(),
        budget: Some((3, 1)),
        reasons: vec![
            tr!(
                "Для основы сборки · Dragonstorm Lords",
                "For your core · Dragonstorm Lords"
            )
            .into(),
        ],
        color: GREEN,
    };
    brief_purchase(&mut card, 3, false, Some("Dragonstorm Lords"), true);
    card
}

fn roll_card(
    cost: i32,
    left: i32,
    price: Option<i32>,
    free: i32,
    target: Option<&crate::planner::Piece>,
) -> hud::Action {
    let mut card = hud::Action {
        label: tr!("Ролл", "Refresh").into(),
        title: tr!("Новая лавка", "New shop").into(),
        budget: Some((cost, left)),
        card_id: None,
        reasons: vec![],
        color: GREEN,
    };
    if let Some(p) = target {
        card.title = crate::i18n::name(&p.name);
        card.card_id.clone_from(&p.id);
    }
    if cost == 0 {
        if free > 0 {
            card.label = tf!("Ролл ×{free} бесплатно", "Free refresh ×{free}");
        } else {
            card.label = tr!("Бесплатный ролл", "Free refresh").into();
        }
    } else if let Some(reserve) = price.filter(|&p| p > 0 && p <= left) {
        // Count the proposed refresh. Recompute from the next shop, never project its cards.
        let limit = 1 + (left - reserve) / cost;
        if limit == 1 {
            card.label = tr!("Последний ролл", "Last refresh").into();
            card.color = GOLD;
        } else {
            card.label = tf!("До {limit} роллов", "Up to {limit} refreshes");
        }
        card.reasons
            .push(tf!("Резерв {reserve} зол.", "Keep {reserve} gold"));
    }
    if target.is_none()
        && let Some(fact) = card.reasons.pop()
    {
        card.title = fact;
    }
    card
}

impl Overlay {
    pub(super) fn show_activations(&self, ui: &mut egui::Ui, s: &RecruitSnapshot, compact: bool) {
        let mut ready = s.activations().peekable();
        if ready.peek().is_none() {
            return;
        }
        ui.colored_label(GREEN, tr!("Доступна активация", "Ready to activate"));
        for (card, cost) in ready {
            let price = if cost == 0 {
                tr!("бесплатно", "free").to_owned()
            } else {
                tf!("{cost} зол.", "{cost} gold")
            };
            let slot = card.slot;
            let label = tf!(
                "№{slot} · {price} · {}",
                "#{slot} · {price} · {}",
                self.name(card)
            );
            let row = ui.horizontal(|ui| {
                if !compact {
                    self.card_icon(ui, card);
                }
                ui.add(egui::Label::new(egui::RichText::new(label).color(GOLD)).truncate());
            });
            if (!compact || (self.settings.hover_details && self.build_ui.over(row.response.rect)))
                && let Some(face) = self.art.display(card.card_id.as_deref())
                && let Some(effect) = activation_effect(&face.text)
            {
                hud::small(ui, effect);
            }
        }
    }

    pub(super) fn brief_action(&self, s: &RecruitSnapshot, hint: &PurchaseHint<'_>) -> hud::Action {
        if let Roll {
            cost,
            gold_left,
            reason,
        } = *hint
        {
            let price = purchase::observed_minion_price(s);
            let target = self.plan.pinned.iter().flat_map(|p| &p.pieces).find(|p| {
                p.state == crate::planner::State::Missing
                    && self.art.face(p.id.as_deref()).is_some_and(|face| {
                        face.stats.is_some()
                            && !face.health_price
                            && face.tier > 0
                            && s.tier.is_some_and(|t| i32::from(face.tier) <= t)
                    })
            });
            if cost > 0 && gold_left < price.unwrap_or(3) {
                // The planner also allows a cheap spell search when a minion is out of reach.
                return hud::Action {
                    label: tr!("Ролл", "Refresh").into(),
                    title: reason.into(),
                    card_id: None,
                    budget: Some((cost, gold_left)),
                    color: GOLD,
                    reasons: vec![],
                };
            }
            // A discount on one offer is not a price for the next shop.
            let reserve = price.filter(|&p| {
                s.shop
                    .iter()
                    .filter(|c| !c.spell)
                    .all(|c| c.health_cost.is_none() && c.buy_cost.or(c.short_cost) == Some(p))
            });
            let mut action = roll_card(
                cost,
                gold_left,
                reserve,
                s.actions.counters.free_rolls(),
                target,
            );
            if action.reasons.is_empty() {
                action.reasons.push(reason.into());
            }
            return action;
        }
        let mut card = self.action(hint);
        match hint {
            Upgrade { tier, .. } => {
                card.label = tr!("Повысь таверну", "Upgrade Tavern").into();
                card.title = tf!("До уровня {tier}", "To Tier {tier}");
            }
            Buy {
                card: item,
                needs_slot,
                ..
            } => {
                use crate::planner::Role;
                let focus = &self.plan.focus;
                let role = focus.role(item);
                let title = if role == Role::Support {
                    focus.direction_title.as_deref().or(focus.title.as_deref())
                } else {
                    focus.title.as_deref()
                };
                let pinned =
                    self.plan.pinned.is_some() && matches!(role, Role::MissingCore | Role::Core);
                brief_purchase(&mut card, item.slot, *needs_slot, title, pinned);
                if !needs_slot
                    && self.turn.resale_gain(item).is_none()
                    && !focus.counters_enemy(item)
                    && let Some(why) = self
                        .art
                        .catalogue
                        .as_deref()
                        .and_then(|db| purchase::shop::quick_reason(s, item, db))
                {
                    card.reasons.insert(0, why);
                }
            }
            BuySpell { card: spell, .. } => {
                // The planner includes the target in the first reason, when known.
                card.label = tf!("Купи заклинание №{}", "Buy spell #{}", spell.slot);
            }
            SellFor {
                sell,
                target,
                cost,
                left,
                ..
            } => {
                card.label = tf!(
                    "Продать №{} → купить №{}",
                    "Sell #{} → buy #{}",
                    sell.slot,
                    target.slot
                );
                card.title = self.name(target).to_owned();
                card.budget = Some((*cost, *left));
            }
            MakeRoom { sell, play } => {
                card.label = tf!(
                    "Продать №{} → из руки №{}",
                    "Sell #{} → play #{}",
                    sell.slot,
                    play.slot
                );
                card.title = self.name(play).to_owned();
            }
            HeroPower { cost, .. } if self.turn.repeats_power() => {
                card.reasons = vec![tf!(
                    "Нажми дважды по {cost} зол.",
                    "Use twice for {cost} gold each"
                )];
            }
            Freeze(c) => {
                card.label = if s.actions.frozen.contains(&c.entity_id) {
                    tf!("№{} уже заморожена", "Already frozen · #{}", c.slot)
                } else {
                    tf!("Заморозь лавку ради №{}", "Freeze shop for #{}", c.slot)
                };
                card.title = self.name(c).to_owned();
                card.reasons = vec![purchase::shop::freeze_reason(s, c)];
            }
            Stop | NoAffordableMinion => {
                card.label = tr!("Стоп", "Stop").into();
                card.color = WARN;
                if let Some(price) = reserve_before_refresh(s) {
                    card.label = tr!("Не обновляй лавку", "Don't refresh").into();
                    card.title = tf!("Сохрани {price} зол.", "Keep {price} gold");
                    card.reasons = vec![
                        tr!(
                            "После обновления не хватит на существо",
                            "Refreshing would leave too little for a minion"
                        )
                        .into(),
                    ];
                } else if let Some(tip) = self.position_tip() {
                    card.label = tr!("Перед боем", "Before combat").into();
                    card.title = tip.instruction();
                    card.card_id = s.board[tip.from as usize - 1].card_id.clone();
                    card.reasons = vec![tip.reason.clone()];
                    card.color = BLUE;
                }
            }
            _ => {}
        }
        card
    }

    pub(super) fn draw_brief(
        &self,
        ui: &mut egui::Ui,
        s: &RecruitSnapshot,
        advice: Advice<'_>,
        hint: &PurchaseHint<'_>,
    ) {
        let primary = self.position_tip().is_some()
            && (!self.settings.show_purchase
                || matches!(hint, BoardFull)
                || matches!(hint, Stop | NoAffordableMinion)
                    && reserve_before_refresh(s).is_none());
        if self.hud.tab == Tab::Action {
            if !primary {
                self.draw_routes(ui, s, advice, hint);
            }
            self.show_preparation(ui, s, hint, false);
            return;
        }
        if primary {
            self.show_preparation(ui, s, hint, true);
            return;
        }
        if self.settings.show_purchase && !self.minimal() {
            let action = self.brief_action(s, hint);
            let rect = if matches!(hint, Roll { .. }) {
                action.show_card(ui, &self.art, hud::CardStyle::Roll)
            } else {
                action.show_brief(ui, &self.art)
            };
            if self.build_ui.over(rect)
                && let Some(reason) = action.reasons.get(1)
            {
                hud::small(ui, reason);
            }
        }
        self.show_preparation(ui, s, hint, false);
    }

    fn draw_routes(
        &self,
        ui: &mut egui::Ui,
        s: &RecruitSnapshot,
        advice: Advice<'_>,
        hint: &PurchaseHint<'_>,
    ) {
        if !self.settings.show_purchase {
            hud::small(ui, tr!("Подсказки выключены", "Advice off"));
            return;
        }
        let rest = self.turn.rest(s, advice, hint, false);
        let route = |first: &PurchaseHint<'_>, steps: &[PurchaseHint<'_>]| {
            hud::plan::Route::new(s.tier, s.gold, first, steps, |c| self.name(c))
        };
        let main = route(hint, &rest);
        let alt = self.turn.alternative(s, advice, hint);
        let other = alt
            .as_ref()
            .map(|h| {
                let steps = self.turn.rest(s, advice, h, true);
                route(h, &steps)
            })
            .filter(|path| path != &main);
        let note = if matches!(hint, Roll { .. }) && other.is_some() {
            Some(
                tr!(
                    "Ролл сменит лавку. Новые карты пока неизвестны.",
                    "Refreshing replaces this shop. The new cards are unknown."
                )
                .into(),
            )
        } else if let Some(path) = &other {
            main.difference(path)
                .or_else(|| self.turn.explain(s, hint, &rest, alt.as_ref()?))
                .or_else(|| main.same_budget(path))
        } else if main.partial {
            Some(hud::plan::first_steps().into())
        } else if let Some(note) = main.token_note() {
            Some(note)
        } else if matches!(hint, Roll { .. }) {
            let card = self.brief_action(s, hint);
            Some(format!(
                "{} · {}",
                card.label,
                card.reasons.first().unwrap_or(&card.title)
            ))
        } else if matches!(hint, Stop | NoAffordableMinion | BoardFull | Freeze(_)) {
            None
        } else {
            self.action(hint).reasons.into_iter().next().or_else(|| {
                self.turn
                    .boundary(rest.last().unwrap_or(hint))
                    .map(String::from)
            })
        };
        main.show(ui, other.as_ref(), note.as_deref());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activation_details_skip_unrelated_text_and_printed_price() {
        assert_eq!(
            activation_effect("Divine Shield Activate (1): Gain 2 Gold."),
            Some("Gain 2 Gold.")
        );
        assert_eq!(
            activation_effect("Активация (0): вы сбрасываете карту."),
            Some("вы сбрасываете карту.")
        );
        assert_eq!(activation_effect("Battlecry: Play 2 Blood Gems."), None);
    }

    #[test]
    fn reserve_and_triple_take_priority_over_the_generic_build_reason() {
        let mut card = sample_purchase();
        assert_eq!(card.label, "Купи №3 в лавке");
        assert_eq!(card.reasons, ["Ключевая карта закреплённой сборки"]);
        card.reasons = vec![
            "В запас · без продажи со стола".into(),
            "Собирает триплет".into(),
        ];
        brief_purchase(&mut card, 5, true, Some("Dragonstorm Lords"), true);
        assert_eq!(card.label, "Купи №5 в запас");
        assert_eq!(card.reasons, ["Собирает триплет"]);
        assert_eq!(card.budget, Some((3, 1)));
    }

    #[test]
    fn match_shows_the_price_balance_and_reason_without_hovering() {
        let art = crate::art::Art::new(None);
        for (width, scale) in [(148., 0.65), (195., 0.85), (310., 1.)] {
            let ctx = egui::Context::default();
            hud::install(&ctx);
            let frame = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        hud::style(ui, &Settings::default(), scale);
                        hud::match_header(ui, 9, Some(5), Some(4));
                        let rect = sample_purchase().show_brief(ui, &art);
                        assert!(rect.width() <= width + 1., "{rect:?}");
                    });
                });
            });
            let labels = frame
                .shapes
                .iter()
                .filter_map(|s| {
                    if let egui::Shape::Text(t) = &s.shape {
                        Some(t.galley.text())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            for expected in [
                "3 зол.",
                "Останется 1 зол.",
                "Ключевая карта закреплённой сборки",
            ] {
                assert!(labels.contains(&expected), "{width}: {labels:?}");
            }
        }
    }

    #[test]
    fn refresh_budget_includes_current_roll_and_keeps_buy_money() {
        let target = crate::planner::Piece {
            name: "Блокобот".into(),
            id: Some("BGS_071".into()),
            state: crate::planner::State::Missing,
        };
        let card = roll_card(1, 7, Some(3), 0, Some(&target));
        assert_eq!(card.card_id, target.id);
        assert_eq!(card.label, "До 5 роллов");
        assert_eq!(card.reasons, ["Резерв 3 зол."]);
        for (cost, left, price) in [(1, 3, 3), (2, 4, 3), (1, 2, 2)] {
            let last = roll_card(cost, left, Some(price), 0, None);
            assert_eq!(last.label, "Последний ролл");
            assert_eq!(last.budget, Some((cost, left)));
            assert_eq!(last.color, GOLD);
        }
    }

    #[test]
    fn free_refreshes_and_unknown_prices_never_project_paid_rolls() {
        let free = roll_card(0, 1, Some(3), 2, None);
        assert_eq!(free.label, "Ролл ×2 бесплатно");
        assert_eq!(roll_card(0, 0, None, 0, None).label, "Бесплатный ролл");
        assert!(roll_card(1, 4, None, 0, None).reasons.is_empty());
    }

    #[test]
    fn last_refresh_keeps_the_price_inside_the_hud_at_narrow_widths() {
        let art = crate::art::Art::new(None);
        for (width, scale, font_size) in [(148., 0.65, 19), (195., 0.85, 15), (310., 1., 19)] {
            let ctx = egui::Context::default();
            hud::install(&ctx);
            let cfg = Settings {
                font_size,
                ..Default::default()
            };
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::Area::new(egui::Id::new("brief-hud"))
                    .constrain(false)
                    .show(ctx, |ui| {
                        hud::panel(ui, cfg.opacity, |ui| {
                            ui.set_width(width);
                            hud::style(ui, &cfg, scale);
                            hud::tavern_turn(ui, 11);
                            let r = roll_card(1, 3, Some(3), 0, None).show_card(
                                ui,
                                &art,
                                hud::CardStyle::Roll,
                            );
                            assert!(r.width() <= width + 1., "width {width}, got {r:?}");
                            assert!(r.height() < 160., "width {width}, got {r:?}");
                        });
                    });
            });
        }
    }
}
