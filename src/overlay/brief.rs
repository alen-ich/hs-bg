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

fn purchase_target<'a>(hint: &PurchaseHint<'a>) -> Option<&'a RecruitCard> {
    match *hint {
        Buy { card, .. }
        | BuySpell { card, .. }
        | SellFor { target: card, .. }
        | Coins { minion: card, .. }
        | Excavate { minion: card, .. } => Some(card),
        _ => None,
    }
}

fn follow_up(previous: &PurchaseHint<'_>, next: &PurchaseHint<'_>) -> Option<String> {
    match next {
        Play(c)
            if c.entity_id != 0
                && purchase_target(previous).is_some_and(|p| p.entity_id == c.entity_id) =>
        {
            // The planner references the original shop card, whose slot isn't a hand position.
            Some(tr!("Разыграть из руки", "Play from hand").into())
        }
        Roll { cost: 0, .. } => Some(tr!("Бесплатный ролл", "Free refresh").into()),
        Roll { cost, .. } => Some(tf!("Ролл · {cost} зол.", "Refresh · {cost} gold")),
        _ => None,
    }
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
            return roll_card(
                cost,
                gold_left,
                reserve,
                s.actions.counters.free_rolls(),
                target,
            );
        }
        let mut card = self.action(hint);
        let fact = match hint {
            Upgrade { tier, .. } => {
                card.label = tr!("Повысить", "Upgrade").into();
                card.title = tf!("Таверна Т{tier}", "Tavern T{tier}");
                None
            }
            BuySpell {
                card: spell,
                gold_left,
                ..
            } => {
                let target = self.plan.focus.spell_target(s, spell).or_else(|| {
                    if spell.card_id.as_deref() == Some("BG28_814") {
                        purchase::echoing_roar_target(s, &self.plan.focus)
                    } else {
                        None
                    }
                });
                target.filter(|c| c.slot > 0).map(|c| {
                    tf!(
                        "На №{} · остаток {gold_left}",
                        "On #{} · {gold_left} left",
                        c.slot
                    )
                })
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
                None
            }
            MakeRoom { sell, play } => {
                card.label = tf!(
                    "Продать №{} → из руки №{}",
                    "Sell #{} → play #{}",
                    sell.slot,
                    play.slot
                );
                card.title = self.name(play).to_owned();
                None
            }
            Freeze(c) => {
                card.label = tf!("Заморозить №{}", "Freeze #{}", c.slot);
                card.title = self.name(c).to_owned();
                None
            }
            Stop | NoAffordableMinion => {
                card.label = tr!("Стоп", "Stop").into();
                card.color = WARN;
                if let (Some(gold), Some(cost), Some(price)) =
                    (s.gold, s.roll_cost, purchase::observed_minion_price(s))
                    && cost > 0
                    && gold >= price
                    && gold - cost < price
                {
                    card.title = tf!("На покупку {price} зол.", "Keep {price} gold");
                }
                None
            }
            HeroPower { cost, .. } if self.turn.repeats_power() => Some(tf!(
                "Нажми дважды по {cost} зол.",
                "Use twice for {cost} gold each"
            )),
            Buy { .. } | HeroPower { .. } | Play(_) | Coins { .. } => None,
            _ => card.reasons.first().cloned(),
        };
        card.reasons = fact.into_iter().collect();
        card
    }

    pub(super) fn draw_brief(
        &self,
        ui: &mut egui::Ui,
        s: &RecruitSnapshot,
        advice: Advice<'_>,
        hint: &PurchaseHint<'_>,
    ) {
        let plan = self.hud.tab == Tab::Action;
        let mut shown = Vec::new();
        if self.settings.show_purchase && (plan || !self.minimal()) {
            let action = self.brief_action(s, hint);
            let rect = if matches!(hint, Roll { .. }) {
                action.show_card(ui, &self.art, hud::CardStyle::Roll)
            } else {
                action.show_brief(ui, &self.art)
            };
            if self.build_ui.over(rect)
                && let Some(reason) = self.action(hint).reasons.first()
                && reason != &action.title
                && !action.reasons.contains(reason)
            {
                hud::small(ui, reason);
            }
            if plan {
                let rest = self.turn.rest(s, advice, hint, false);
                let mut previous = hint;
                shown.extend(purchase_target(hint).map(|c| c.slot));
                for (i, next) in rest.iter().take(2).enumerate() {
                    let label = follow_up(previous, next).unwrap_or_else(|| match next {
                        Play(c) if s.shop.iter().any(|offer| offer.entity_id == c.entity_id) => {
                            tf!("Разыграть · {}", "Play · {}", self.name(c))
                        }
                        _ => self.action(next).summary(),
                    });
                    hud::line(ui, format!("{} · {label}", i + 2), TEXT);
                    shown.extend(purchase_target(next).map(|c| c.slot));
                    previous = next;
                }
                if rest.len() > 2 {
                    hud::small(ui, tf!("Ещё шагов · {}", "More steps · {}", rest.len() - 2));
                } else if let Some(alt) = self.turn.alternative(s, advice, hint) {
                    shown.extend(purchase_target(&alt).map(|c| c.slot));
                    let label = self.brief_action(s, &alt).summary();
                    hud::line(ui, tf!("Или · {label}", "Or · {label}"), BLUE);
                }
            }
        } else if plan {
            hud::small(ui, tr!("Подсказки выключены", "Advice off"));
        }
        if !plan {
            return;
        }
        if self.settings.strategy {
            if let Some(p) = &self.plan.pinned {
                if shown.is_empty()
                    || !p
                        .pieces
                        .iter()
                        .any(|piece| matches!(piece.state, crate::planner::State::Shop(_)))
                {
                    hud::line(ui, p.target(), GOLD);
                } else if let Some(offers) = p.shop_target(&shown) {
                    hud::line(ui, offers, GOLD);
                }
            } else if let Some(p) = self.plan.pivot.as_ref().or(self.plan.direction.as_ref()) {
                hud::line(ui, crate::i18n::build(&p.title), GOLD);
            } else if let Some(o) = &self.plan.focus.outlook {
                hud::line(ui, &o.headline, GOLD);
            }
        }
        if let Some(pos) = &self.plan.position {
            hud::line(ui, pos.instruction(), BLUE);
        }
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
    fn plan_only_shortens_play_for_the_same_purchase() {
        let first = RecruitCard {
            entity_id: 12,
            slot: 3,
            card_id: Some("BGS_071".into()),
            ..Default::default()
        };
        let second = RecruitCard {
            entity_id: 13,
            ..first.clone()
        };
        let buy = Buy {
            card: &first,
            cost: 3,
            gold_left: 5,
            needs_slot: false,
            reason: String::new(),
            meta_signal: None,
        };
        assert_eq!(
            follow_up(&buy, &Play(&first)).as_deref(),
            Some("Разыграть из руки")
        );
        assert!(follow_up(&buy, &Play(&second)).is_none());
        assert_eq!(purchase_target(&buy).unwrap().slot, 3);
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
