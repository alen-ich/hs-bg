use super::{Book, Deserialize, GOLD, GREEN, Record, Serialize, TEXT, Turn, Ui, hud, surface};
use crate::{
    purchase::{PurchaseHint, recommend_action},
    recruit::{RecruitCard, RecruitLog, RecruitSnapshot},
};
use eframe::egui;

pub(super) const VERSION: u8 = 1;
#[derive(Clone, Serialize, Deserialize)]
pub(super) enum Decision {
    Third,
    Buy,
    Spell,
    Play,
    Power,
    Upgrade,
    Roll,
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Facts {
    kind: Decision,
    slot: Option<u32>,
    name: String,
    #[serde(default)]
    id: Option<String>,
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct OptionAtEnd {
    #[serde(default)]
    pub(super) facts: Option<Facts>,
    pub(super) cost: i32,
    pub(super) action: String,
}

impl OptionAtEnd {
    fn label(&self) -> String {
        let Some(f) = &self.facts else {
            return match self.action.as_str() {
                "Купить" => tr!("Купить", "Buy").into(),
                "Ролл" | "Обновить магазин" => {
                    tr!("Обновить магазин", "Refresh shop").into()
                }
                "Сила героя" => tr!("Сила героя", "Hero Power").into(),
                other => crate::i18n::name(other),
            };
        };
        let verb = match f.kind {
            Decision::Third => tr!("Забрать третью копию", "Take third copy"),
            Decision::Buy => tr!("Купить", "Buy"),
            Decision::Spell => tr!("Купить заклинание", "Buy spell"),
            Decision::Play => tr!("Выставить из руки", "Play from hand"),
            Decision::Power => tr!("Сила героя", "Hero Power"),
            Decision::Upgrade => tr!("Поднять таверну", "Level Tavern"),
            Decision::Roll => tr!("Обновить магазин", "Refresh shop"),
        };
        let pos = f.slot.map_or(String::new(), |n| format!(" №{n}"));
        let name = if matches!(f.kind, Decision::Upgrade) && crate::i18n::english() {
            f.name.replace('Т', "T")
        } else {
            crate::i18n::card(f.id.as_deref().unwrap_or_default(), &f.name)
        };
        format!("{verb}{pos} {name}")
    }
    // One mutually exclusive use per balance, never a sum of alternatives.
    pub(super) fn capture(
        s: &RecruitSnapshot,
        log: &RecruitLog,
        third: Option<&RecruitCard>,
        power: Option<&str>,
    ) -> Option<Self> {
        let gold = s.gold.filter(|g| *g >= 0)?;
        let offer = |cost: i32, kind, slot, name: String, id: Option<String>| {
            (0..=gold).contains(&cost).then_some(Self {
                cost,
                action: String::new(),
                facts: Some(Facts {
                    kind,
                    slot,
                    name,
                    id,
                }),
            })
        };
        if let Some(c) = third {
            return offer(
                c.buy_cost?,
                Decision::Third,
                Some(c.slot),
                log.card_name(c).to_owned(),
                c.card_id.clone(),
            );
        }
        let p =
            crate::planner::evaluate_offers(s, &[], None, None, |_| false, |c| log.card_name(c));
        let frozen = |c: &RecruitCard| s.actions.frozen.contains(&c.entity_id);
        match recommend_action(s, None, None, &p.focus) {
            PurchaseHint::Play(c) if !c.spell && s.board.len() < 7 => {
                return offer(
                    0,
                    Decision::Play,
                    None,
                    log.card_name(c).to_owned(),
                    c.card_id.clone(),
                );
            }
            PurchaseHint::Buy {
                card,
                cost,
                needs_slot: false,
                ..
            } if !frozen(card)
                && s.board.len() < 7
                && s.actions.hand_size < 10
                && card.health_cost.is_none()
                && cost > 0 =>
            {
                return offer(
                    cost,
                    Decision::Buy,
                    Some(card.slot),
                    log.card_name(card).to_owned(),
                    card.card_id.clone(),
                );
            }
            PurchaseHint::BuySpell { card, cost, .. }
                if !frozen(card)
                    && s.actions.hand_size < 10
                    && card.health_cost.is_none()
                    && cost > 0 =>
            {
                return offer(
                    cost,
                    Decision::Spell,
                    Some(card.slot),
                    log.card_name(card).to_owned(),
                    card.card_id.clone(),
                );
            }
            PurchaseHint::Upgrade { tier, cost, .. } => {
                return offer(cost, Decision::Upgrade, None, format!("Т{tier}"), None);
            }
            _ => {}
        }
        if let Some(name) = power {
            return offer(
                s.hero_power.as_ref()?.cost?,
                Decision::Power,
                None,
                name.to_owned(),
                Some(s.hero_power.as_ref()?.card_id.clone()),
            );
        }
        if s.actions.frozen.is_empty()
            && !s.shop.is_empty()
            && let Some(cost) = s.roll_cost.filter(|p| *p > 0)
        {
            return offer(cost, Decision::Roll, None, String::new(), None);
        }
        None
    }
}

fn topics() -> [(&'static str, &'static str); 4] {
    [
        (
            tr!("Третья копия", "Third copy"),
            tr!(
                "Перед роллом проверь пары на столе и в руке. Если не покупаешь третью копию сейчас, оцени заморозку.",
                "Check pairs on board and in hand before refreshing. Consider freezing if you skip the third copy now."
            ),
        ),
        (
            tr!("Сила героя", "Hero Power"),
            tr!(
                "Проверь стоимость и цель силы героя до последнего ролла. Оставь золото, если это усилит стол.",
                "Check Hero Power cost and target before the last refresh. Save gold if it improves the board."
            ),
        ),
        (
            tr!("Остаток золота", "Gold left"),
            tr!(
                "До конца хода проверь доступные заклинания и усиления. Обновляй магазин, только если не нужно сохранять карты.",
                "Check spells and buffs before ending the turn. Refresh only if you have nothing to save."
            ),
        ),
        (
            tr!("Серия роллов", "Refresh streak"),
            tr!(
                "После третьего ролла проверь, хватит ли на покупку. Заранее выбери запасную цель поиска.",
                "After the third refresh, check your buying power. Pick a backup target early."
            ),
        ),
    ]
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Evidence {
    third: bool,
    power: bool,
    balance: bool,
    rolls: bool,
    pub(super) checkable: [bool; 4],
    pub(super) power_cost: Option<i32>,
}
impl Evidence {
    pub(super) fn capture(t: &Turn, s: &RecruitSnapshot) -> Self {
        let [third, power, balance, rolls] = flags(t);
        let known = t.gold.is_some();
        let power_cost = s.hero_power.as_ref().and_then(|p| p.cost);
        Self {
            third,
            power,
            balance,
            rolls: rolls && t.kinds.is_some(),
            power_cost,
            checkable: [
                third
                    || (known
                        && !s.shop.is_empty()
                        && s.actions.hand_size == s.hand_triples.len()
                        && s.board.iter().all(|c| c.triple_id.is_some())
                        && s.shop.iter().all(|c| {
                            c.spell
                                || (c.triple_id.is_some() && c.buy_cost.or(c.short_cost).is_some())
                        })),
                known
                    && power_cost.is_some()
                    && !matches!(
                        s.actions.power_targets,
                        crate::recruit::PowerTargets::Unknown
                    ),
                known,
                known && t.kinds.is_some(),
            ],
        }
    }
}
fn flags(t: &Turn) -> [bool; 4] {
    if let Some(e) = &t.evidence {
        return [e.third, e.power, e.balance, e.rolls];
    }
    use super::Kind;
    let (rolls, bought) = match &t.kinds {
        Some(ks) => (
            ks.iter().filter(|&&k| k == Kind::Roll).count(),
            ks.contains(&Kind::Buy),
        ),
        None => (
            t.actions.iter().filter(|s| s.as_str() == "Ролл").count(),
            t.actions.iter().any(|a| a.starts_with("Купил ")),
        ),
    };
    [
        t.triple,
        t.power.is_some(),
        t.gold.is_some_and(|g| g >= 2),
        rolls >= 3 && t.gold.is_some_and(|g| g < 3) && !bought,
    ]
}

#[derive(Default)]
pub(super) struct Audit {
    games: usize,
    pub(super) known: usize,
    pub(super) unspent: i64,
    pub(super) spendable: i64,
    frequency: [usize; 4],
    affected: [usize; 4],
    windows: [usize; 3],
}
impl Audit {
    pub(super) fn of<'a>(games: impl Iterator<Item = &'a Record>) -> Self {
        let mut a = Self::default();
        for r in games.filter(|g| !g.reviews.is_empty()) {
            a.games += 1;
            let mut seen = [false; 4];
            for t in &r.reviews {
                if let Some(g) = t.gold.filter(|g| *g >= 0) {
                    a.known += 1;
                    a.unspent += i64::from(g);
                    if let Some(o) = &t.option {
                        a.spendable += i64::from(o.cost.clamp(0, g));
                    }
                }
                let signals = flags(t);
                for (i, flag) in signals.into_iter().enumerate() {
                    if flag {
                        a.frequency[i] += 1;
                        seen[i] = true;
                    }
                }
                if signals.contains(&true) {
                    a.windows[match t.turn {
                        0..=5 => 0,
                        6..=9 => 1,
                        _ => 2,
                    }] += 1;
                }
            }
            for (i, hit) in seen.into_iter().enumerate() {
                a.affected[i] += usize::from(hit);
            }
        }
        a
    }

    fn headline(&self, ui: &mut Ui) {
        if self.known > 0 {
            hud::line(
                ui,
                tf!(
                    "Осталось {} зол. за {} ходов",
                    "{} gold left across {} turns",
                    self.unspent,
                    self.known
                ),
                GOLD,
            );
            if self.spendable > 0 {
                hud::small(
                    ui,
                    tf!(
                        "На доступные действия можно было потратить {} зол.",
                        "Could have spent {} gold on available actions",
                        self.spendable
                    ),
                );
            }
        }
    }
}

pub(crate) fn highlight(ui: &mut Ui, turns: &[Turn], compact: bool) {
    let Some(t) = focus_turn(turns) else { return };
    let Some((o, gold)) = t.option.as_ref().zip(t.gold) else {
        return;
    };
    ui.strong(tf!(
        "Ход {} · осталось {gold} зол.",
        "Turn {} · {gold} gold left",
        t.turn
    ));
    ui.label(tf!(
        "Можно было выбрать: {} · {} зол.",
        "Available: {} · {} gold",
        o.label(),
        o.cost
    ));
    ui.colored_label(
        GREEN,
        if t.triple {
            tr!(
                "Когда стоило отложить триплет?",
                "When would it make sense to delay the triple?"
            )
        } else {
            tr!(
                "Что дал бы этот вариант на следующем ходу?",
                "What would this option give you next turn?"
            )
        },
    );
    if !compact {
        egui::CollapsingHeader::new(tf!("Разобрать ход {}", "Review turn {}", t.turn))
            .id_salt(("review-focus", t.turn))
            .show(ui, |ui| {
                if let Some(tier) = t.tier {
                    ui.label(tf!(
                        "Таверна {tier} · Стол {}/7",
                        "Tier {tier} · Board {}/7",
                        t.slots
                    ));
                }
                if t.rules == VERSION
                    && let Some(e) = &t.evidence
                {
                    hud::small(
                        ui,
                        tf!(
                            "После действия осталось бы {} зол. · по данным конца хода",
                            "{} gold would remain · based on end-of-turn data",
                            gold - o.cost
                        ),
                    );
                    for (i, on) in flags(t).into_iter().enumerate() {
                        if on {
                            hud::small(ui, topics()[i].1);
                        }
                    }
                    if e.power
                        && let Some(p) = e.power_cost
                    {
                        hud::small(
                            ui,
                            tf!(
                                "Цена доступной силы героя — {p} зол.",
                                "Available Hero Power costs {p} gold"
                            ),
                        );
                    }
                }
                if !t.actions.is_empty() {
                    hud::small(ui, super::action_list(t));
                }
            });
    }
}
pub(super) fn review(ui: &mut Ui, r: &Record) {
    if !r.reviews.is_empty() {
        highlight(ui, &r.reviews, false);
        Audit::of(std::iter::once(r)).headline(ui);
    }
}
#[derive(Default)]
pub(super) struct Trainer {
    key: Option<(String, u32, u32)>,
    answer: Option<usize>,
    exercise: bool,
    offset: usize,
}
fn checked(t: &Turn, i: usize) -> bool {
    t.rules == VERSION && t.evidence.as_ref().is_some_and(|e| e.checkable[i])
}
fn fraction(group: &[&Record], i: usize) -> (usize, usize) {
    let mut hits = 0;
    let mut known = 0;
    for r in group {
        if r.reviews.iter().any(|t| checked(t, i)) {
            known += 1;
        }
        if r.reviews.iter().any(|t| checked(t, i) && flags(t)[i]) {
            hits += 1;
        }
    }
    (hits, known)
}
fn suggested(group: &[&Record]) -> Option<usize> {
    (0..4)
        .filter_map(|i| {
            let hits = fraction(group, i).0;
            let (recent, r) = group
                .iter()
                .enumerate()
                .find(|(_, r)| r.reviews.iter().any(|t| checked(t, i) && flags(t)[i]))?;
            let turn = r
                .reviews
                .iter()
                .filter(|t| checked(t, i) && flags(t)[i])
                .map(|t| t.turn)
                .max()?;
            (hits >= 2).then_some((
                (hits, std::cmp::Reverse(recent), turn, std::cmp::Reverse(i)),
                i,
            ))
        })
        .max()
        .map(|(_, i)| i)
}
impl Trainer {
    pub(super) fn panel(&mut self, ui: &mut Ui, book: &Book, goal: &mut Option<usize>) -> bool {
        let groups = book
            .games
            .values()
            .rev()
            .filter(|g| !g.reviews.is_empty())
            .take(20)
            .collect::<Vec<_>>();
        let recent = &groups[..groups.len().min(10)];
        if goal.is_some_and(|i| i >= 4) {
            *goal = None;
        }
        let before = *goal;
        let recommended = suggested(recent);
        ui.strong(tr!("Цель на сессию", "Session goal"));
        if let Some(i) = recommended {
            hud::small(
                ui,
                tf!(
                    "Повторяется в {} партиях · {}",
                    "Repeated in {} games · {}",
                    fraction(recent, i).0,
                    topics()[i].0
                ),
            );
        }
        ui.horizontal_wrapped(|ui| {
            for (i, (title, _)) in topics().iter().enumerate() {
                ui.selectable_value(goal, Some(i), *title);
            }
            ui.selectable_value(goal, None, tr!("Пропустить", "Skip"));
        });
        if *goal != before {
            self.offset = 0;
            self.key = None;
        }
        if let Some(i) = *goal {
            hud::small(ui, topics()[i].1);
            if !self.exercise {
                ui.collapsing(
                    tr!("Подтверждённые примеры цели", "Confirmed goal examples"),
                    |ui| {
                        for g in recent {
                            for t in g.reviews.iter().filter(|t| checked(t, i) && flags(t)[i]) {
                                hud::small(
                                    ui,
                                    tf!(
                                        "{} · {} · ход {}",
                                        "{} · {} · turn {}",
                                        g.date(),
                                        crate::i18n::card(&g.hero_id, &g.hero),
                                        t.turn
                                    ),
                                );
                            }
                        }
                    },
                );
            }
        }
        let mut cases = book
            .games
            .iter()
            .rev()
            .filter(|(_, r)| r.build.is_some())
            .take(100)
            .flat_map(|(key, r)| {
                r.reviews.iter().rev().flat_map(move |t| {
                    t.episodes
                        .iter()
                        .filter(|e| {
                            e.rules == VERSION && e.choices.len() >= 2 && e.picked < e.choices.len()
                        })
                        .map(move |e| (key, r, t, e))
                })
            })
            .take(300)
            .collect::<Vec<_>>();
        if let Some(i) = *goal {
            cases.sort_by_key(|(_, _, _, e)| !e.topics[i]);
        }
        if !cases.is_empty() {
            self.offset %= cases.len();
            let (key, r, t, e) = cases[self.offset];
            let episode = (key.clone(), t.turn, e.moment);
            if self.key.as_ref() != Some(&episode) {
                self.key = Some(episode);
                self.answer = None;
            }
            if ui
                .button(if self.exercise {
                    tr!("Закрыть упражнение", "Close practice")
                } else {
                    tr!(
                        "Самопроверка · выбрать действие",
                        "Practice · choose an action"
                    )
                })
                .clicked()
            {
                self.exercise = !self.exercise;
                self.answer = None;
            }
            if self.exercise {
                surface().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.strong(tf!(
                        "{} · ход {} · {} зол.",
                        "{} · turn {} · {} gold",
                        crate::i18n::card(&r.hero_id, &r.hero),
                        t.turn,
                        e.gold
                    ));
                    hud::small(
                        ui,
                        tf!(
                            "По журналу · версия игры {} · правила разбора {}",
                            "From log · game build {} · review rules {}",
                            r.build.unwrap_or_default(),
                            e.rules
                        ),
                    );
                    ui.label(if e.board.is_empty() {
                        tr!("Стол пуст", "Empty board").into()
                    } else {
                        e.board
                            .iter()
                            .enumerate()
                            .map(|(i, v)| {
                                let id = e
                                    .board_ids
                                    .get(i)
                                    .and_then(Option::as_deref)
                                    .unwrap_or_default();
                                let v = v.trim();
                                if let Some((name, stats)) = v.rsplit_once(' ')
                                    && stats.contains('/')
                                {
                                    format!("{} {stats}", crate::i18n::card(id, name))
                                } else {
                                    crate::i18n::card(id, v)
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(" · ")
                    });
                    ui.label(tr!(
                        "Что выбрать из доступных вариантов?",
                        "Which option would you choose?"
                    ));
                    for (j, c) in e.choices.iter().enumerate() {
                        let prefix = c.slot.map_or(String::new(), |s| format!("№{s} · "));
                        if ui
                            .add_enabled(
                                self.answer.is_none(),
                                egui::Button::new(tf!(
                                    "{prefix}{} · {} зол.",
                                    "{prefix}{} · {} gold",
                                    c.display_name(),
                                    c.cost
                                )),
                            )
                            .clicked()
                        {
                            self.answer = Some(j);
                        }
                    }
                    if let Some(answer) = self.answer {
                        for (j, c) in e.choices.iter().enumerate() {
                            let label = match (j == e.picked, j == answer) {
                                (true, true) => tr!("Совпало с игрой", "Same as in game"),
                                (true, false) => tr!("В игре", "In game"),
                                (false, true) => tr!("Сейчас", "Now"),
                                _ => tr!("Альтернатива", "Alternative"),
                            };
                            ui.label(format!(
                                "{label} · {}. {}",
                                c.display_name(),
                                c.display_reason()
                            ));
                        }
                        hud::small(
                            ui,
                            tr!(
                                "Это сравнение доступных действий. Итог боя не учитывается.",
                                "This compares available actions. Combat outcome is excluded."
                            ),
                        );
                        if cases.len() > 1
                            && ui.button(tr!("Следующий эпизод", "Next example")).clicked()
                        {
                            self.offset += 1;
                            self.answer = None;
                        }
                    }
                });
                return true;
            }
        } else {
            hud::small(
                ui,
                tr!(
                    "Пока нет подтверждённых решений. Доступен разбор по концу хода.",
                    "No verified choices yet. End-of-turn review is available."
                ),
            );
        }
        if groups.len() == 20 {
            ui.strong(tr!(
                "Наблюдения за две группы по 10 партий",
                "Two groups of 10 games"
            ));
            for (i, (name, _)) in topics().iter().enumerate() {
                let (a, b) = fraction(&groups[10..], i);
                let (c, d) = fraction(recent, i);
                ui.label(tf!(
                    "{name} · раньше {a}/{b} · сейчас {c}/{d} · пропуски {} и {}",
                    "{name} · before {a}/{b} · now {c}/{d} · missing {} and {}",
                    10 - b,
                    10 - d
                ));
            }
        } else {
            hud::small(
                ui,
                tf!(
                    "Для сравнения двух групп собрано {} из 20 партий. Старые версии правил пропускаются.",
                    "{} of 20 games collected for comparison. Older rule versions are skipped.",
                    groups.len()
                ),
            );
        }
        false
    }
}

pub(super) fn show(ui: &mut Ui, book: &Book) {
    if let Some(game) = book
        .games
        .values()
        .next_back()
        .filter(|r| focus_turn(&r.reviews).is_some())
    {
        surface().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.strong(tf!(
                "Последняя партия · {} · {}",
                "Last game · {} · {}",
                crate::i18n::card(&game.hero_id, &game.hero),
                game.date()
            ));
            highlight(ui, &game.reviews, false);
        });
    }
    let a = Audit::of(
        book.games
            .values()
            .rev()
            .filter(|g| !g.reviews.is_empty())
            .take(10),
    );
    if a.games == 0 {
        ui.label(tr!(
            "Для разбора нужны записи ходов.",
            "Turn records needed for review."
        ));
        return;
    }
    surface().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.strong(tf!(
            "Последние матчи с записями ходов · {}",
            "Recent games with turn records · {}",
            a.games
        ));
        a.headline(ui);
        hud::small(
            ui,
            tr!(
                "Считаем один вариант траты на ход. Неизвестные остатки пропускаем.",
                "One spending option per turn. Unknown balances excluded."
            ),
        );
        let [early, mid, late] = a.windows;
        ui.label(tf!(
            "Ходы для разбора · 1–5 — {early}   6–9 — {mid}   10+ — {late}",
            "Turns to review · 1–5 — {early}   6–9 — {mid}   10+ — {late}"
        ));
    });
    let mut order = [0, 1, 2, 3];
    order.sort_by_key(|&i| std::cmp::Reverse((a.affected[i], a.frequency[i])));
    if let Some(i) = book.goal.filter(|i| *i < 4) {
        order.sort_by_key(|&n| n != i);
    }
    if a.affected.iter().all(|&c| c < 2) {
        ui.colored_label(
            GREEN,
            tr!(
                "Повторяющихся сигналов пока нет",
                "No recurring patterns yet"
            ),
        );
    }
    for i in order {
        if a.affected[i] == 0 {
            continue;
        }
        surface().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let (title, advice) = topics()[i];
            ui.colored_label(
                TEXT,
                tf!(
                    "{title} · {}/{} матчей · {} ходов",
                    "{title} · {}/{} games · {} turns",
                    a.affected[i],
                    a.games,
                    a.frequency[i]
                ),
            );
            ui.add(
                egui::ProgressBar::new(a.affected[i] as f32 / a.games as f32)
                    .fill(GOLD)
                    .desired_height(4.),
            );
            ui.label(advice);
            for r in book
                .games
                .values()
                .rev()
                .filter(|g| !g.reviews.is_empty())
                .take(10)
                .filter(|r| r.reviews.iter().any(|t| flags(t)[i]))
                .take(2)
            {
                let turns = r
                    .reviews
                    .iter()
                    .filter(|t| flags(t)[i])
                    .map(|t| t.turn.to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                ui.push_id((&r.session, &r.start, i), |ui| {
                    ui.collapsing(
                        tf!(
                            "{} · {} · ходы {turns}",
                            "{} · {} · turns {turns}",
                            r.date(),
                            crate::i18n::card(&r.hero_id, &r.hero)
                        ),
                        |ui| {
                            for t in r.reviews.iter().filter(|t| flags(t)[i]) {
                                t.show(ui, &format!("topic-{i}-{}", t.turn));
                            }
                        },
                    );
                });
            }
        });
    }
    hud::small(
        ui,
        tr!(
            "Сигналы помогают выбрать ходы для проверки. По логу нельзя установить причину поражения.",
            "Patterns help select turns to review. The log cannot establish why you lost."
        ),
    );
}

fn focus_turn(turns: &[Turn]) -> Option<&Turn> {
    turns
        .iter()
        .filter(|t| {
            t.option
                .as_ref()
                .zip(t.gold)
                .is_some_and(|(o, g)| (0..=g).contains(&o.cost) && !o.label().trim().is_empty())
        })
        .max_by_key(|t| (t.triple, t.gold, t.power.is_some()))
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::recruit::TurnOptions;

    #[test]
    fn groups_are_distinct_and_recent_breaks_ties() {
        let game = |gold, rolls| {
            let mut r = super::super::tests::sample();
            let t = &mut r.reviews[0];
            t.rules = VERSION;
            t.evidence = Some(Evidence {
                third: false,
                power: false,
                balance: gold,
                rolls,
                checkable: [true; 4],
                power_cost: None,
            });
            let copy = t.clone();
            r.reviews.push(copy);
            r
        };
        let a = game(false, true);
        let b = game(true, false);
        let c = game(true, true);
        assert_eq!(suggested(&[&a]), None);
        assert_eq!(suggested(&[&a, &b, &c]), Some(3));
        let legacy = super::super::tests::sample();
        assert_eq!(fraction(&[&a, &legacy, &c], 3), (2, 2));
    }
    #[test]
    fn typed_events_and_evidence_gate_all_four_topics() {
        use super::super::Kind::*;
        let mut t = super::super::tests::sample().reviews.remove(0);
        t.actions = vec!["Купил старое название".into()];
        t.kinds = Some(vec![Roll; 3]);
        t.gold = Some(2);
        t.power = Some("A".into());
        t.triple = true;
        assert_eq!(flags(&t), [true; 4]);
        t.kinds.as_mut().unwrap().push(Buy);
        t.triple = false;
        t.power = None;
        t.gold = Some(1);
        assert_eq!(flags(&t), [false; 4]);
        t.gold = None;
        t.kinds = Some(vec![Roll; 3]);
        assert_eq!(flags(&t), [false; 4]);
    }
    #[test]
    fn unavailable_and_frozen_thirds_do_not_count() {
        let c = RecruitCard {
            entity_id: 5,
            slot: 1,
            triple_id: Some(99),
            buy_cost: Some(3),
            card_id: Some("A".into()),
            ..Default::default()
        };
        let mut s = RecruitSnapshot {
            turn: 5,
            tier: Some(3),
            effective_health: Some(25),
            roll_cost: Some(1),
            gold: Some(3),
            upgrade: None,
            hero_power: None,
            board: vec![],
            shop: vec![c],
            hand_triples: vec![99, 99],
            excavation_ready: false,
            actions: TurnOptions::default(),
        };
        let review = |s: &RecruitSnapshot| Turn::review(s, vec![], &RecruitLog::default());
        let t = review(&s);
        assert!(t.triple);
        assert_eq!(t.option.unwrap().cost, 3);
        s.actions.frozen.push(5);
        let t = review(&s);
        assert!(!t.triple && t.option.is_none());
        s.actions.frozen.clear();
        s.actions.hand_size = 10;
        assert!(!review(&s).triple);
        s.gold = None;
        assert!(review(&s).option.is_none());
        use crate::recruit::{HeroPowerAction, PowerTargets};
        s.hero_power = Some(HeroPowerAction {
            card_id: "a".into(),
            name: "сила".into(),
            cost: Some(2),
        });
        s.actions.power_targets = PowerTargets::Untargeted;
        assert!(!flags(&review(&s))[1]);
        s.gold = Some(2);
        let t: Turn = serde_json::from_str(&serde_json::to_string(&review(&s)).unwrap()).unwrap();
        assert!(flags(&t)[1]);
        assert!(t.option.unwrap().label().contains("сила"));
        s.actions.power_targets = PowerTargets::Required(vec![]);
        assert!(!flags(&review(&s))[1]);
    }
    #[test]
    fn lesson_requires_a_funded_recorded_option() {
        let mut game = super::super::tests::sample();
        assert!(focus_turn(&game.reviews).is_none());
        game.reviews[0].option = Some(OptionAtEnd {
            facts: None,
            cost: 3,
            action: "Купить".into(),
        });
        assert!(focus_turn(&game.reviews).is_none());
        game.reviews[0].gold = Some(3);
        assert!(focus_turn(&game.reviews).is_some());
        game.reviews[0].gold = None;
        assert!(focus_turn(&game.reviews).is_none());
    }
    #[test]
    fn legacy_review_counts_only_observed_balances_and_distinct_games() {
        let mut game = super::super::tests::sample();
        let mut t: Turn = serde_json::from_str(
            r#"{"turn":3,"tier":2,"slots":3,"gold":2,"power":null,"triple":false,"actions":[]}"#,
        )
        .unwrap();
        assert!(t.option.is_none());
        t.option = Some(OptionAtEnd {
            facts: None,
            cost: 1,
            action: "Ролл".into(),
        });
        game.reviews.push(t.clone());
        t.gold = None;
        game.reviews.push(t);
        let a = Audit::of(std::iter::once(&game));
        assert_eq!((a.known, a.unspent, a.spendable), (2, 4, 1));
        assert_eq!((a.frequency[2], a.affected[2]), (2, 1));
    }
}
