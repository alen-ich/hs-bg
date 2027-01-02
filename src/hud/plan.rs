//! The two tavern routes start from the same snapshot. Prices and outcomes
//! refer to the visible steps, even when the planner looked further ahead.
use super::{BLUE, GOLD, GREEN, MUTED, TEXT, egui, ornament::INK, semibold, tint};
use crate::{
    purchase::{
        self, IncomeSource, PurchaseHint,
        PurchaseHint::*,
        sale::{self, proceeds},
    },
    recruit::RecruitCard,
};

#[derive(PartialEq)]
pub(crate) struct Route {
    title: &'static str,
    rows: Vec<(String, String)>,
    tier: Option<i32>,
    left: Option<i32>,
    buys: usize,
    health: i32,
    sold: usize,
    token: Option<sale::Token>,
    pub partial: bool,
}

pub fn first_steps() -> &'static str {
    tr!(
        "Показаны первые шаги и остаток после них.",
        "Balance shown after the first steps only."
    )
}

fn price(cost: i32) -> String {
    if cost == 0 {
        tr!("бесплатно", "free").into()
    } else {
        format!("−{cost}")
    }
}

impl Route {
    pub fn new<'a>(
        tier: Option<i32>,
        gold: Option<i32>,
        first: &PurchaseHint<'a>,
        rest: &[PurchaseHint<'a>],
        name: impl Fn(&'a RecruitCard) -> &'a str,
    ) -> Self {
        let mut path = Self {
            title: "",
            rows: Vec::new(),
            tier,
            left: gold,
            buys: 0,
            health: 0,
            sold: 0,
            token: None,
            partial: false,
        };
        let mut minions = 0;
        for step in std::iter::once(first).chain(rest) {
            let compound = matches!(
                step,
                SellFor { .. }
                    | MakeRoom { .. }
                    | SellForPower { .. }
                    | Coins { .. }
                    | Excavate { .. }
            );
            // Never split a funding action from its purchase at the panel edge.
            if path.rows.len() + 1 + usize::from(compound) > 3 {
                path.partial = true;
                break;
            }
            let rows = &mut path.rows;
            if let Excavate {
                spell: Some((_, hp)),
                ..
            }
            | Income {
                source: IncomeSource::Health(hp),
                ..
            } = *step
            {
                path.health += hp;
                path.buys += 1;
            }
            let sell = |c: &RecruitCard| tf!("Продай №{}", "Sell #{}", c.slot);
            let sale = |c: &'a RecruitCard| {
                (
                    format!("{} · {}", sell(c), name(c)),
                    format!("+{}", proceeds(c)),
                )
            };
            let hero_power = |power: &str, cost| {
                (
                    tf!("Сила героя · {}", "Power · {}", crate::i18n::name(power)),
                    price(cost),
                )
            };
            let mut buy = |verb: &str, card: &'a RecruitCard, cost| {
                // A previous purchase can shift every remaining shop slot.
                let slot = if path.buys > 0 || card.slot == 0 {
                    String::new()
                } else {
                    tf!(" №{}", " #{}", card.slot)
                };
                path.buys += 1;
                minions += usize::from(!card.spell);
                (format!("{verb}{slot} · {}", name(card)), price(cost))
            };
            let take = tr!("Купи", "Buy");
            let row = match *step {
                Upgrade { tier, cost, .. } => {
                    path.tier = Some(tier);
                    (
                        tf!("Повысь до ур. {tier}", "Upgrade to Tier {tier}"),
                        price(cost),
                    )
                }
                Buy {
                    card,
                    cost,
                    needs_slot,
                    ..
                } => buy(
                    if needs_slot {
                        tr!("В запас", "Hold")
                    } else {
                        take
                    },
                    card,
                    cost,
                ),
                BuySpell { card, cost, .. } => buy(take, card, cost),
                SellFor {
                    sell: c,
                    target,
                    cost,
                    triple,
                    ..
                } => {
                    path.sold += 1;
                    rows.push(sale(c));
                    buy(
                        if triple {
                            tr!("На триплет", "Triple")
                        } else {
                            take
                        },
                        target,
                        cost,
                    )
                }
                MakeRoom { sell: c, play } => {
                    path.sold += 1;
                    rows.push(sale(c));
                    path.left = path.left.and_then(|g| g.checked_add(proceeds(c)));
                    (
                        tf!("Из руки №{} · {}", "Hand #{} · {}", play.slot, name(play)),
                        String::new(),
                    )
                }
                SellForPower {
                    sell: c,
                    second,
                    name: power,
                    cost,
                    ..
                } => {
                    path.sold += 1 + usize::from(second.is_some());
                    path.token = sale::returned(c).or_else(|| second.and_then(sale::returned));
                    rows.push(match second {
                        Some(other) => (
                            tf!("{} → №{}", "{} → #{}", sell(c), other.slot),
                            format!("+{}", proceeds(c) + proceeds(other)),
                        ),
                        None => sale(c),
                    });
                    hero_power(power, cost)
                }
                HeroPower {
                    name: power, cost, ..
                } => hero_power(power, cost),
                Income {
                    card, source, gain, ..
                } => {
                    path.sold += usize::from(matches!(
                        source,
                        IncomeSource::Sale | IncomeSource::PlaySell
                    ));
                    let label = match source {
                        IncomeSource::PlaySell => {
                            path.token = sale::token(card);
                            if gain > proceeds(card) {
                                tr!("Сыграй, продай и потрать монету", "Play, sell and use Coin")
                                    .into()
                            } else {
                                tf!("Сыграй и продай · {}", "Play and sell · {}", name(card))
                            }
                        }
                        IncomeSource::Hand if !card.spell => tf!(
                            "Сыграй {} · монет ×{gain}",
                            "Play {} · use {gain} Coin(s)",
                            name(card)
                        ),
                        IncomeSource::Hand => tf!("Сыграй · {}", "Play · {}", name(card)),
                        IncomeSource::Sale if gain > proceeds(card) => {
                            tf!("{} и сыграй монету", "{} and use Coin", sell(card))
                        }
                        IncomeSource::Sale => format!("{} · {}", sell(card), name(card)),
                        IncomeSource::Health(hp) => tf!(
                            "−{hp} ОЗ · купи и сыграй {}",
                            "−{hp} HP · buy and play {}",
                            name(card)
                        ),
                    };
                    (label, format!("+{gain}"))
                }
                Coins {
                    minion,
                    coins,
                    bounties,
                    cost,
                    ..
                } => {
                    let mut cards = Vec::new();
                    if coins > 0 {
                        cards.push(tf!("Монета ×{coins}", "Coin ×{coins}"));
                    }
                    if bounties > 0 {
                        cards.push(tf!("Награда ×{bounties}", "Bounty ×{bounties}"));
                    }
                    rows.push((cards.join(" + "), format!("+{}", coins + 2 * bounties)));
                    buy(take, minion, cost)
                }
                Excavate {
                    minion,
                    spell,
                    cost,
                } => {
                    let label = match spell {
                        Some((_, hp)) => tf!(
                            "−{hp} ОЗ · купи и сыграй раскопки",
                            "−{hp} HP · buy and play Excavation"
                        ),
                        None => tr!("Сыграй раскопки", "Play Excavation").into(),
                    };
                    rows.push((label, "+1".into()));
                    buy(take, minion, cost)
                }
                Roll { cost, .. } => (tr!("Обнови лавку", "Refresh shop").into(), price(cost)),
                Play(c) => (tf!("Сыграй · {}", "Play · {}", name(c)), String::new()),
                KeepInHand { card, .. } => (
                    tf!("Оставь в руке · {}", "Keep in hand · {}", name(card)),
                    String::new(),
                ),
                Freeze(c) => (
                    tf!("Заморозь лавку · {}", "Freeze shop · {}", name(c)),
                    String::new(),
                ),
                Stop => (
                    tr!("Заверши покупки", "Finish shopping").into(),
                    String::new(),
                ),
                NoAffordableMinion => (
                    tr!("Нет подходящей покупки", "No suitable purchase").into(),
                    String::new(),
                ),
                BoardFull => (
                    tr!("Нет выгодной замены", "No clear upgrade").into(),
                    String::new(),
                ),
                HandFull => (
                    tr!("Освободи место в руке", "Make room in hand").into(),
                    String::new(),
                ),
                WaitingForGold => (
                    tr!("Уточняем запас золота", "Checking gold").into(),
                    String::new(),
                ),
            };
            rows.push(row);
            path.left = purchase::balance(step, &[]).or(path.left);
        }
        path.title = match first {
            Buy { .. } if path.sold > 0 && matches!(rest.last(), Some(HeroPower { .. })) => {
                tr!("покупка и сила героя", "buy + power")
            }
            Upgrade { .. } => tr!("повысить таверну", "level up"),
            SellFor { triple: true, .. } => tr!("собрать триплет", "complete a triple"),
            SellFor { .. } | MakeRoom { .. } => tr!("заменить существо", "swap a minion"),
            SellForPower { .. } | HeroPower { .. } => tr!("сила героя", "Hero Power"),
            Roll { .. } => tr!("искать усиление", "look for upgrades"),
            Income { .. } | Coins { .. } | Excavate { .. } => tr!("получить золото", "gain gold"),
            _ if path.tier != tier => tr!("купить и повысить", "buy and level"),
            _ if minions == 2 && path.buys == 2 => tr!("купить двух существ", "buy two minions"),
            _ if path.buys > 1 => tr!("несколько покупок", "multiple buys"),
            Buy {
                needs_slot: true, ..
            } => tr!("купить в запас", "buy to hold"),
            Buy { .. } => tr!("купить существо", "buy a minion"),
            BuySpell { .. } => tr!("купить заклинание", "buy a spell"),
            Freeze(_) => tr!("сохранить лавку", "save the shop"),
            _ => tr!("следующий шаг", "next step"),
        };
        path
    }

    fn outcome(&self) -> String {
        let mut facts = Vec::new();
        if let Some(t) = self.tier {
            facts.push(tf!("Ур. {t}", "Tier {t}"));
        }
        if self.buys == 1 {
            facts.push(tr!("1 покупка", "1 purchase").into());
        } else if self.buys > 1 {
            facts.push(tf!("{} покупки", "{} purchases", self.buys));
        }
        if let Some(g) = self.left {
            facts.push(tf!("останется {g} зол.", "{g} gold left"));
        }
        facts.join(" · ")
    }

    pub fn same_budget(&self, other: &Self) -> Option<String> {
        let left = self.left?;
        (other.left == Some(left)).then(|| {
            tf!(
                "В обоих планах останется {left} зол.",
                "Both plans leave {left} gold."
            )
        })
    }

    pub fn difference(&self, other: &Self) -> Option<String> {
        if self.partial || other.partial {
            return Some(first_steps().into());
        }
        if self.token != other.token
            && let Some(note) = self.token_note()
        {
            return Some(note);
        }
        if self.health != other.health {
            return Some(if self.health == 0 {
                tf!(
                    "Второй план обойдётся ещё в {} ОЗ.",
                    "The second plan also costs {} HP.",
                    other.health
                )
            } else if other.health == 0 {
                tf!(
                    "Первый план обойдётся ещё в {} ОЗ.",
                    "The first plan also costs {} HP.",
                    self.health
                )
            } else {
                tf!(
                    "Затраты здоровья · {} и {} ОЗ.",
                    "Health spent · {} vs {} HP.",
                    self.health,
                    other.health
                )
            });
        }
        if (self.sold == 0) != (other.sold == 0) {
            return Some(if self.sold == 0 {
                tr!(
                    "В первом плане можно обойтись без продажи.",
                    "The first plan avoids selling a minion."
                )
                .into()
            } else {
                tr!(
                    "Во втором плане можно обойтись без продажи.",
                    "The second plan avoids selling a minion."
                )
                .into()
            });
        }
        if let Some((a, b)) = self.tier.zip(other.tier) {
            if a > b && other.buys == self.buys + 1 {
                return Some(tf!(
                    "Во втором плане на одну покупку больше, но таверна останется на ур. {b}.",
                    "One extra purchase in the second plan, but the Tavern stays at Tier {b}."
                ));
            }
            if b > a && self.buys == other.buys + 1 {
                return Some(tf!(
                    "Второй план даёт ур. {b} вместо одной покупки.",
                    "The second plan trades one purchase for Tier {b}."
                ));
            }
            if a != b {
                return Some(tf!(
                    "Уровень таверны после хода · {a} или {b}.",
                    "Tavern Tier after these steps · {a} or {b}."
                ));
            }
        }
        if let Some((a, b)) = self.left.zip(other.left)
            && a != b
        {
            return Some(if a > b {
                tf!(
                    "Первый план оставит на {} зол. больше.",
                    "The first plan leaves {} more gold.",
                    a - b
                )
            } else {
                tf!(
                    "Второй план оставит на {} зол. больше.",
                    "The second plan leaves {} more gold.",
                    b - a
                )
            });
        }
        None
    }

    pub fn token_note(&self) -> Option<String> {
        let token = self.token?;
        let name = token.label();
        Some(if token.to_hand() {
            tf!(
                "Разыграй из руки карту «{name}».",
                "Play the {name} from your hand."
            )
        } else {
            tf!(
                "На столе после продажи · {name}",
                "Left on the board · {name}"
            )
        })
    }

    fn card(&self, ui: &mut egui::Ui, size: f32, main: bool) {
        let (prefix, accent) = if main {
            (tr!("Совет", "Recommended"), GREEN)
        } else {
            (tr!("Или", "Or"), BLUE)
        };
        let frame = egui::Frame::new()
            .fill(tint(INK, accent, 10))
            .inner_margin(egui::Margin::symmetric(9, 6))
            .corner_radius(6)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let title = format!("{prefix} · {}", self.title);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(title)
                            .font(semibold(size * 1.05))
                            .color(accent),
                    )
                    .truncate(),
                );
                for (label, amount) in &self.rows {
                    let (mut r, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), size * 1.35),
                        egui::Sense::hover(),
                    );
                    if !amount.is_empty() {
                        let color = if amount.starts_with('+') { GREEN } else { GOLD };
                        let text = ui.painter().text(
                            r.right_center(),
                            egui::Align2::RIGHT_CENTER,
                            amount,
                            semibold(size * 0.96),
                            color,
                        );
                        r.max.x = text.left() - 5.;
                    }
                    crate::meta_ui::clipped(ui, r, label, size, TEXT);
                }
                let outcome = self.outcome();
                if !outcome.is_empty() {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(outcome).size(size * 0.9).color(MUTED),
                        )
                        .wrap(),
                    );
                }
            });
        let r = frame.response.rect.shrink2(egui::vec2(0., 4.));
        ui.painter().vline(r.left() + 1., r.y_range(), (2., accent));
    }

    pub fn show(&self, ui: &mut egui::Ui, other: Option<&Self>, note: Option<&str>) {
        let size = egui::TextStyle::Body
            .resolve(ui.style())
            .size
            .min((ui.available_width() / 19.).max(12.));
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = size * 0.12;
            self.card(ui, size, true);
            if let Some(alt) = other {
                ui.add_space(size * 0.35);
                alt.card(ui, size, false);
            }
            if let Some(text) = note.filter(|s| !s.is_empty()) {
                ui.add_space(size * 0.3);
                let heading = if other.is_some() {
                    tr!("Что меняется", "What changes")
                } else {
                    tr!("Учти", "Keep in mind")
                };
                ui.label(
                    egui::RichText::new(heading)
                        .font(semibold(size * 0.94))
                        .color(GOLD),
                );
                ui.label(egui::RichText::new(text).size(size * 0.92).color(MUTED));
            }
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn card(slot: u32, name: &str) -> RecruitCard {
        RecruitCard {
            slot,
            entity_id: 10 + slot,
            card_id: Some(name.into()),
            ..Default::default()
        }
    }
    fn name(card: &RecruitCard) -> &str {
        card.card_id.as_deref().unwrap()
    }
    fn buy(card: &RecruitCard, gold_left: i32) -> PurchaseHint<'_> {
        Buy {
            card,
            cost: 3,
            gold_left,
            needs_slot: false,
            reason: String::new(),
            meta_signal: None,
        }
    }
    pub(crate) fn sample() -> (Route, Route) {
        let bot = card(3, tr!("Блокобот", "Deflect-o-Bot"));
        let mech = card(5, tr!("Защитный механизм", "Defense Mechanism"));
        let up = Upgrade {
            tier: 4,
            cost: 4,
            gold_left: 3,
            reason: "",
        };
        let main = Route::new(Some(3), Some(7), &up, &[buy(&bot, 0)], name);
        let other = Route::new(Some(3), Some(7), &buy(&bot, 4), &[buy(&mech, 1)], name);
        (main, other)
    }
    #[test]
    fn alternatives_start_from_the_same_budget_and_keep_separate_outcomes() {
        let (main, other) = sample();
        assert_eq!((main.tier, main.buys, main.left), (Some(4), 1, Some(0)));
        assert_eq!((other.tier, other.buys, other.left), (Some(3), 2, Some(1)));
        assert_eq!(main.rows[1], other.rows[0]);
        assert!(main.rows[1].0.contains("№3"));
        assert!(!other.rows[1].0.contains("№5"));
        assert!(main.difference(&other).unwrap().contains("ур. 3"));
    }
    #[test]
    fn cycle_shows_the_returned_minion_and_the_actual_balance() {
        let c = card(2, "BG36_098");
        let power = HeroPower {
            name: "Мудрость Древних",
            cost: 3,
            gold_left: 0,
            reason: String::new(),
        };
        let other = Route::new(Some(1), Some(5), &power, &[], name);
        let sale = Income {
            card: &c,
            source: IncomeSource::PlaySell,
            gain: 1,
            left: 3,
        };
        let main = Route::new(
            Some(1),
            Some(5),
            &buy(&c, 2),
            &[sale, power],
            |_| "Зоатроид",
        );
        assert!(!main.partial);
        assert_eq!(main.rows[0].0, "Купи №2 · Зоатроид");
        assert_eq!(
            main.rows[1],
            ("Сыграй и продай · Зоатроид".into(), "+1".into())
        );
        assert!(main.rows[2].0.contains("Мудрость Древних"));
        assert_eq!((main.left, main.buys, main.sold), (Some(0), 1, 1));
        assert!(main.difference(&other).unwrap().contains("Щупальце 1/1"));
    }
    #[test]
    fn play_after_purchase_does_not_reuse_shop_slot_or_charge_twice() {
        let c = card(3, "Блокобот");
        let plan = Route::new(Some(3), Some(5), &buy(&c, 2), &[Play(&c)], name);
        assert_eq!(plan.rows[1], ("Сыграй · Блокобот".into(), String::new()));
        assert_eq!((plan.buys, plan.left), (1, Some(2)));
    }
    #[test]
    fn funding_and_purchases_stay_together_and_only_visible_actions_count() {
        let old = card(1, "Котёнок");
        let target = card(2, "Блокобот");
        let sale = SellFor {
            sell: &old,
            target: &target,
            cost: 3,
            left: 0,
            triple: true,
        };
        let main = Route::new(None, Some(2), &sale, &[], name);
        assert_eq!(main.rows[0].1, "+1");
        assert_eq!(main.rows[1].1, "−3");
        assert_eq!(main.left, Some(0));
        let long = Route::new(None, Some(8), &buy(&target, 5), &[buy(&old, 2), sale], name);
        assert!(long.partial);
        assert_eq!((long.rows.len(), long.left), (2, Some(2)));
        assert_eq!(long.difference(&main).as_deref(), Some(first_steps()));
    }
    #[test]
    fn distinct_health_and_gold_costs_and_unknown_balance() {
        let spell = card(4, "Раскопки");
        let c = card(2, "Блокобот");
        let step = Excavate {
            spell: Some((&spell, 3)),
            minion: &c,
            cost: 3,
        };
        let plan = Route::new(None, Some(2), &step, &[], name);
        assert!(plan.rows[0].0.contains("−3 ОЗ"));
        assert_eq!(plan.rows[0].1, "+1");
        assert_eq!((plan.buys, plan.left), (2, Some(0)));
        assert!(plan.difference(&sample().0).unwrap().contains("3 ОЗ"));
        let waiting = Route::new(None, None, &WaitingForGold, &[], name);
        assert!(waiting.outcome().is_empty());
    }
    #[test]
    fn two_paths_fit_the_panel_at_both_font_limits() {
        let (mut main, other) = sample();
        main.rows[1].0.push_str(" с очень длинным названием");
        for (font_size, scale) in [(13, 0.85), (19, 0.85), (19, 1.30)] {
            let ctx = egui::Context::default();
            crate::hud::install(&ctx);
            let cfg = crate::settings::Settings {
                font_size,
                ..Default::default()
            };
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::Area::new(egui::Id::new("plan"))
                    .constrain(false)
                    .show(ctx, |ui| {
                        let width = 310. * scale;
                        ui.set_width(width);
                        crate::hud::style(ui, &cfg, scale);
                        let note = main.difference(&other);
                        let r = ui
                            .vertical(|ui| main.show(ui, Some(&other), note.as_deref()))
                            .response
                            .rect;
                        assert!(
                            r.width() <= width + 1. && r.height() <= 340. * scale,
                            "{r:?}"
                        );
                    });
            });
        }
    }
}
