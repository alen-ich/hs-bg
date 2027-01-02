use super::{BLUE, GOLD, GREEN, MUTED, TEXT, egui, ornament::INK, semibold, tint};
use crate::{
    planner::{Focus, Role},
    purchase::{IncomeSource, PurchaseHint, sale},
    recruit::{RecruitCard, RecruitSnapshot},
    strength,
};

pub(crate) struct Advice {
    title: String,
    goal: String,
    budget: Option<String>,
    selling: bool,
    effects: Vec<String>,
    pairs: Vec<String>,
    keep: Vec<String>,
}

fn stats(c: &RecruitCard) -> String {
    strength::stats(c).map_or_else(|| "?/?".into(), |(a, h)| format!("{a}/{h}"))
}

impl Advice {
    pub(crate) fn new<'a>(
        s: &'a RecruitSnapshot,
        focus: &Focus,
        hint: &PurchaseHint<'a>,
        name: impl Fn(&'a RecruitCard) -> &'a str,
        next: impl FnOnce() -> String,
    ) -> Self {
        use PurchaseHint::*;
        let mut second = None;
        let mut replacement = None;
        let mut coin = false;
        let (sell, goal, price) = match *hint {
            SellFor {
                sell,
                target,
                triple,
                cost,
                ..
            } => {
                replacement = (!triple).then_some(target);
                let action = if triple {
                    tr!("На триплет", "For triple")
                } else {
                    tr!("Купи", "Buy")
                };
                (
                    Some(sell),
                    tf!(
                        "{action} №{} в лавке · {}",
                        "{action} shop #{} · {}",
                        target.slot,
                        name(target)
                    ),
                    Some(cost),
                )
            }
            MakeRoom { sell, play } => {
                replacement = Some(play);
                (
                    Some(sell),
                    tf!(
                        "Сыграй №{} из руки · {}",
                        "Play hand #{} · {}",
                        play.slot,
                        name(play)
                    ),
                    None,
                )
            }
            SellForPower {
                sell,
                second: other,
                name,
                cost,
                ..
            } => {
                second = other;
                (
                    Some(sell),
                    tf!(
                        "Сила героя · {}",
                        "Hero Power · {}",
                        crate::i18n::name(name)
                    ),
                    Some(cost),
                )
            }
            Income {
                card,
                source: IncomeSource::Sale,
                gain,
                ..
            } => {
                coin = gain > sale::proceeds(card);
                (Some(card), next(), None)
            }
            Buy {
                card,
                needs_slot: false,
                ..
            }
            | BuySpell { card, .. } => (
                None,
                tf!(
                    "Купи №{} в лавке · {}",
                    "Buy shop #{} · {}",
                    card.slot,
                    name(card)
                ),
                None,
            ),
            Buy {
                card,
                needs_slot: true,
                ..
            } => (
                None,
                tf!(
                    "В запас из лавки №{} · {}",
                    "Hold shop #{} · {}",
                    card.slot,
                    name(card)
                ),
                None,
            ),
            _ => (None, next(), None),
        };

        let mut effects = Vec::new();
        let (title, budget) = if let Some(c) = sell {
            let title = if let Some(other) = second {
                tf!(
                    "Продай №{}, затем №{}",
                    "Sell #{}, then #{}",
                    c.slot,
                    other.slot
                )
            } else {
                tf!("Продай №{} · {}", "Sell #{} · {}", c.slot, name(c))
            };
            let gain = i64::from(sale::proceeds(c)) + i64::from(second.map_or(0, sale::proceeds));
            let budget = s.gold.map(|gold| {
                let total = i64::from(gold) + gain + i64::from(coin);
                if coin {
                    tf!(
                        "{gold} + {gain} + 1 за монету = {total} зол.",
                        "{gold} + {gain} + 1 from Coin = {total} gold"
                    )
                } else if let Some(cost) = price {
                    tf!(
                        "{gold} + {gain} = {total} зол. · цена {cost}",
                        "{gold} + {gain} = {total} gold · cost {cost}"
                    )
                } else {
                    tf!(
                        "{gold} + {gain} за продажу = {total} зол.",
                        "{gold} + {gain} from sale = {total} gold"
                    )
                }
            });
            for sold in std::iter::once(c).chain(second) {
                let body = stats(sold);
                let change = if second.is_some() {
                    tf!(
                        "№{} · {body} · {}",
                        "#{} · {body} · {}",
                        sold.slot,
                        name(sold)
                    )
                } else if let Some(new) = replacement {
                    tf!("Замена {body} → {}", "Swap {body} → {}", stats(new))
                } else {
                    tf!("Со стола уйдёт {body}", "Lose {body} from board")
                };
                effects.push(change);
            }
            let mut sold = std::iter::once(c).chain(second);
            if coin {
                effects
                    .push(tr!("После продажи сыграй монету", "Play the Coin after selling").into());
            }
            if sold
                .clone()
                .any(|v| v.card_id.as_deref() == Some(sale::SELLEMENTAL))
            {
                effects.push(tr!("В руку вернётся капля 3/3", "Get a 3/3 Droplet in hand").into());
            }
            if sold.any(|v| strength::lost_growth(&s.board, v, replacement) > 0) {
                effects
                    .push(tr!("Меньше усилений в конце хода", "Less end-of-turn scaling").into());
            }
            (title, budget)
        } else {
            if s.gold.is_some()
                && let Some(c) = sale::replaceable(s, focus)
            {
                effects.push(tf!(
                    "Можно заменить №{} · {} · {}",
                    "Can replace #{} · {} · {}",
                    c.slot,
                    stats(c),
                    name(c)
                ));
            }
            let budget = match *hint {
                Buy { cost, .. } | BuySpell { cost, .. } => s.gold.map(|gold| {
                    tf!(
                        "У тебя {gold} зол. · цена {cost}",
                        "You have {gold} gold · cost {cost}"
                    )
                }),
                _ => None,
            };
            (
                tr!("Пока никого не продавай", "Don't sell yet").into(),
                budget,
            )
        };

        let mut result = Self {
            title,
            goal,
            budget,
            selling: sell.is_some(),
            effects,
            pairs: Vec::new(),
            keep: Vec::new(),
        };
        result.collect_keeps(s, focus, name, [sell, second]);
        result
    }

    fn collect_keeps<'a>(
        &mut self,
        s: &'a RecruitSnapshot,
        focus: &Focus,
        name: impl Fn(&'a RecruitCard) -> &'a str,
        sold: [Option<&RecruitCard>; 2],
    ) {
        let mut hand_pairs = Vec::new();
        for (i, c) in s.board.iter().enumerate() {
            if c.slot == 0 || sold.iter().flatten().any(|v| v.entity_id == c.entity_id) {
                continue;
            }
            if let Some(id) = c.triple_id {
                if s.board[..i].iter().any(|b| b.triple_id == Some(id)) {
                    continue;
                }
                if let Some(other) = s.board[i + 1..]
                    .iter()
                    .find(|b| b.triple_id == Some(id) && b.slot > 0)
                {
                    self.pairs.push(tf!(
                        "№{} и №{}  ·  {}",
                        "#{} and #{}  ·  {}",
                        c.slot,
                        other.slot,
                        name(c)
                    ));
                    continue;
                }
                if s.hand_triples.contains(&id) {
                    hand_pairs.push(c);
                    continue;
                }
            }
            let why = if focus.pinned(c) {
                tr!("Закреплено", "Pinned")
            } else if focus.role(c) >= Role::Core {
                tr!("Основа сборки", "Build core")
            } else if crate::planner::is_engine(c) {
                tr!("Ключевой эффект", "Key effect")
            } else if focus.counters_enemy(c) {
                tr!("Против соперника", "Counter")
            } else if c.finish().is_some() {
                tr!("Золотое", "Golden")
            } else {
                continue;
            };
            self.keep
                .push(tf!("№{} · {why} · {}", "#{} · {why} · {}", c.slot, name(c)));
        }
        if self.pairs.len() + hand_pairs.len() > 3 {
            let slots = hand_pairs
                .iter()
                .map(|c| c.slot.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            self.pairs
                .push(tf!("Копии в руке · №{slots}", "Copies in hand · #{slots}"));
        } else {
            for c in hand_pairs {
                self.pairs.push(tf!(
                    "№{} + копия в руке  ·  {}",
                    "#{} + hand  ·  {}",
                    c.slot,
                    name(c)
                ));
            }
        }
    }

    pub(crate) fn show(&self, ui: &mut egui::Ui) {
        let size = egui::TextStyle::Body
            .resolve(ui.style())
            .size
            .min(ui.available_width() / 17.);
        let accent = if self.selling { GREEN } else { BLUE };
        let line = |ui: &mut egui::Ui, text: &str, color, bold, pt| {
            let font = if bold {
                semibold(pt)
            } else {
                egui::FontId::proportional(pt)
            };
            ui.add(egui::Label::new(egui::RichText::new(text).font(font).color(color)).truncate());
        };
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = size * 0.16;
            let frame = egui::Frame::new()
                .fill(tint(INK, accent, 10))
                .inner_margin(egui::Margin::symmetric(10, 7))
                .corner_radius(6)
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    line(ui, &self.title, accent, true, size * 1.1);
                    line(ui, &self.goal, TEXT, false, size);
                    if let Some(budget) = &self.budget {
                        line(ui, budget, GOLD, false, size * 0.94);
                    }
                });
            let r = frame.response.rect.shrink2(egui::vec2(0., 4.));
            ui.painter().vline(r.left() + 1., r.y_range(), (2., accent));
            let section = |ui: &mut egui::Ui, heading, rows: &[String]| {
                ui.add_space(size * 0.32);
                line(ui, heading, GOLD, true, size * 0.9);
                for row in rows {
                    line(ui, row, MUTED, false, size);
                }
            };
            if !self.effects.is_empty() {
                let heading = if self.selling {
                    tr!("Что изменится", "What changes")
                } else {
                    tr!("Если понадобится место", "If you need space")
                };
                section(ui, heading, &self.effects);
            }
            if !self.pairs.is_empty() {
                section(
                    ui,
                    tr!("Сохрани для триплета", "Keep for a triple"),
                    &self.pairs,
                );
            } else if !self.keep.is_empty() {
                section(
                    ui,
                    tr!("Сохрани на столе", "Keep on board"),
                    &self.keep[..self.keep.len().min(3)],
                );
            }
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::purchase::PurchaseHint::*;

    fn board() -> RecruitSnapshot {
        let card = |slot, id, label: &str, n| RecruitCard {
            slot,
            entity_id: slot,
            card_id: Some(label.into()),
            triple_id: Some(id),
            attack: Some(n),
            health: Some(n),
            tavern_tier: Some(2),
            ..Default::default()
        };
        let a = tr!("Светогенератор", "Light Generator");
        let b = tr!("Защитный механизм", "Defense Mechanism");
        RecruitSnapshot {
            turn: 6,
            gold: Some(2),
            tier: Some(3),
            effective_health: None,
            upgrade: None,
            roll_cost: Some(1),
            hero_power: None,
            excavation_ready: false,
            hand_triples: vec![],
            board: vec![
                card(1, 10, a, 4),
                card(2, 20, b, 3),
                card(3, 20, b, 3),
                card(4, 30, tr!("Котёнок", "Tabbycat"), 1),
                card(5, 10, a, 4),
            ],
            shop: vec![RecruitCard {
                entity_id: 8,
                health: Some(2),
                ..card(3, 40, tr!("Блокобот", "Deflect-o-Bot"), 3)
            }],
            actions: crate::recruit::TurnOptions {
                sell: (1..=5).collect(),
                ..Default::default()
            },
        }
    }

    fn name(c: &RecruitCard) -> &str {
        c.card_id.as_deref().unwrap()
    }

    pub(crate) fn sample(sell: bool) -> Advice {
        let mut s = board();
        let target = &s.shop[0];
        let hint = if sell {
            SellFor {
                sell: &s.board[3],
                target,
                triple: false,
                cost: 3,
                left: 0,
            }
        } else {
            s.gold = Some(3);
            Buy {
                card: target,
                cost: 3,
                gold_left: 0,
                needs_slot: false,
                reason: String::new(),
                meta_signal: None,
            }
        };
        Advice::new(&s, &Focus::default(), &hint, name, String::new)
    }

    #[test]
    fn sale_shows_target_and_pairs_once_and_keep_is_conditional() {
        let advice = sample(true);
        assert_eq!(advice.title, "Продай №4 · Котёнок");
        assert!(advice.goal.contains("№3 в лавке"));
        assert!(advice.budget.unwrap().contains("2 + 1 = 3"));
        assert_eq!(advice.effects, ["Замена 1/1 → 3/2"]);
        assert_eq!(advice.pairs.len(), 2);
        assert!(advice.pairs[0].starts_with("№1 и №5"));
        let keep = sample(false);
        assert!(!keep.selling);
        assert!(keep.effects[0].contains("заменить №4"));
        assert_eq!(keep.pairs, advice.pairs);
    }

    #[test]
    fn hand_pair_and_pins_are_never_backups() {
        let mut s = board();
        s.hand_triples.push(30);
        let mut f = Focus::default();
        let view = Advice::new(&s, &f, &Stop, name, String::new);
        assert!(view.effects.is_empty());
        assert!(view.pairs.iter().any(|p| p.contains("№4 + копия в руке")));
        s.hand_triples.clear();
        f.consider_sale(&s.board[3], true, None);
        assert!(sale::replaceable(&s, &f).is_none());
        s.actions.sell.clear();
        assert!(sale::replaceable(&s, &Focus::default()).is_none());
    }

    #[test]
    fn two_sales_preserve_order_and_include_both_payouts() {
        let mut s = board();
        s.board[4].triple_id = Some(50);
        s.board[4].sell_value = Some(3);
        let hint = SellForPower {
            sell: &s.board[4],
            second: Some(&s.board[3]),
            name: "Power",
            cost: 5,
            left: 1,
        };
        let view = Advice::new(&s, &Focus::default(), &hint, name, String::new);
        assert_eq!(view.title, "Продай №5, затем №4");
        assert_eq!(view.budget.unwrap(), "2 + 4 = 6 зол. · цена 5");
        assert_eq!(view.effects.len(), 2);
    }

    #[test]
    fn sale_for_income_explains_coin_before_spending_it() {
        let mut s = board();
        s.board[3].card_id = Some("BG34_230".into());
        let hint = Income {
            card: &s.board[3],
            source: IncomeSource::Sale,
            gain: 2,
            left: 4,
        };
        let view = Advice::new(&s, &Focus::default(), &hint, name, || {
            "Повысить таверну".into()
        });
        assert_eq!(view.goal, "Повысить таверну");
        assert_eq!(view.budget.unwrap(), "2 + 1 + 1 за монету = 4 зол.");
        assert!(view.effects.iter().any(|s| s.contains("сыграй монету")));
    }

    #[test]
    fn hand_replacement_and_triple_do_not_share_a_stat_projection() {
        let s = board();
        let sell = &s.board[3];
        let target = &s.shop[0];
        let f = Focus::default();
        let hand = MakeRoom { sell, play: target };
        let view = Advice::new(&s, &f, &hand, name, String::new);
        assert!(view.goal.contains("№3 из руки"));
        assert_eq!(view.effects, ["Замена 1/1 → 3/2"]);
        let triple = SellFor {
            sell,
            target,
            triple: true,
            cost: 3,
            left: 0,
        };
        let view = Advice::new(&s, &f, &triple, name, String::new);
        assert!(view.goal.contains("триплет"));
        assert_eq!(view.effects, ["Со стола уйдёт 1/1"]);
    }

    #[test]
    fn sale_panel_fits_at_both_font_limits() {
        let mut advice = sample(true);
        advice.title.push_str(" с очень длинным названием");
        advice
            .pairs
            .push("№6 и №7 · Очень длинное название существа".into());
        advice.effects.push("Меньше усилений в конце хода".into());
        for (font_size, scale) in [(13, 0.85), (19, 0.85), (19, 1.30)] {
            let ctx = egui::Context::default();
            crate::hud::install(&ctx);
            let settings = crate::settings::Settings {
                font_size,
                ..Default::default()
            };
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::Area::new(egui::Id::new("sales"))
                    .constrain(false)
                    .show(ctx, |ui| {
                        let width = 310. * scale;
                        ui.set_width(width);
                        crate::hud::style(ui, &settings, scale);
                        let r = ui.vertical(|ui| advice.show(ui)).response.rect;
                        assert!(
                            r.width() <= width + 1. && r.height() <= 305. * scale,
                            "{r:?}"
                        );
                    });
            });
        }
    }
}
