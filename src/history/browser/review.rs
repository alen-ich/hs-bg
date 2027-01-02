use super::*;

pub(in crate::history) struct Review {
    pub(super) id: String,
    turn: u32,
    practice: Option<u32>,
    answer: Option<usize>,
    last_board: bool,
}

fn focus(t: &Turn) -> Option<(&'static str, &'static str)> {
    let flags = coach::flags(t);
    [0, 1, 3, 2]
        .into_iter()
        .find(|&i| flags[i])
        .map(|i| coach::topics()[i])
}
pub(super) fn topic(t: &Turn) -> Option<&'static str> {
    focus(t).map(|(title, _)| title)
}

pub(super) fn initial(r: &Record) -> Option<&Turn> {
    r.reviews
        .iter()
        .rev()
        .find(|t| topic(t).is_some())
        .or_else(|| coach::focus_turn(&r.reviews))
        .or_else(|| {
            r.reviews
                .iter()
                .rev()
                .find(|t| t.episodes.iter().any(coach::playable))
        })
        .or_else(|| r.reviews.last())
}

impl Review {
    pub(in crate::history) fn new(id: &str, turn: u32) -> Self {
        Self {
            id: id.to_owned(),
            turn,
            practice: None,
            answer: None,
            last_board: false,
        }
    }

    pub(super) fn draw(&mut self, ui: &mut Ui, art: &Art, r: &Record) -> bool {
        if ui.button(tr!("← Назад", "← Back")).clicked() {
            return true;
        }
        surface().inner_margin(12).show(ui, |ui| {
            ui.set_width(ui.available_width());
            game_header(ui, art, r);
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(
                    &mut self.last_board,
                    false,
                    tr!("Разбор по ходам", "Turn review"),
                );
                ui.selectable_value(
                    &mut self.last_board,
                    true,
                    tr!("Последний стол", "Last board"),
                );
            });
            if self.last_board {
                board(ui, art, r);
                return;
            }
            ui.separator();
            hud::small(
                ui,
                tr!(
                    "Выбери ход. Золотым отмечены ситуации для разбора.",
                    "Choose a turn. Gold marks moments worth reviewing."
                ),
            );
            let previous = self.turn;
            ui.horizontal_wrapped(|ui| {
                for turn in &r.reviews {
                    let mut label = RichText::new(turn.turn.to_string()).font(hud::semibold(15.));
                    let reason = topic(turn);
                    if reason.is_some() {
                        label = label.color(GOLD);
                    }
                    let response = ui.selectable_value(&mut self.turn, turn.turn, label);
                    if let Some(reason) = reason {
                        response.on_hover_text(reason);
                    }
                }
            });
            if previous != self.turn {
                self.practice = None;
                self.answer = None;
            }
        });
        if self.last_board {
            return false;
        }
        let Some(t) = r.reviews.iter().find(|t| t.turn == self.turn) else {
            return true;
        };
        surface().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut episodes = t
                .episodes
                .iter()
                .filter(|e| r.build.is_some() && coach::playable(e))
                .collect::<Vec<_>>();
            episodes.sort_by_key(|e| e.moment);
            if !episodes.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(tr!("Самопроверка", "Practice"));
                    for (i, e) in episodes.iter().enumerate() {
                        let n = i + 1;
                        if ui
                            .selectable_value(
                                &mut self.practice,
                                Some(e.moment),
                                tf!("Эпизод {n}", "Decision {n}"),
                            )
                            .changed()
                        {
                            self.answer = None;
                        }
                    }
                    if self.practice.is_some()
                        && ui.button(tr!("К разбору", "Back to review")).clicked()
                    {
                        self.practice = None;
                        self.answer = None;
                    }
                });
                ui.separator();
            }
            if let Some(e) = episodes
                .into_iter()
                .find(|e| Some(e.moment) == self.practice)
            {
                coach::exercise(ui, art, r, t, e, &mut self.answer);
                return;
            }
            turn_summary(ui, t);
        });
        ui.collapsing(
            tr!("Все ходы и действия", "All turns and actions"),
            |ui| {
                coach::review(ui, r);
                for t in &r.reviews {
                    t.show(ui, &self.id);
                }
            },
        );
        false
    }
}

fn turn_summary(ui: &mut Ui, t: &Turn) {
    ui.horizontal_wrapped(|ui| {
        ui.heading(tf!("Ход {}", "Turn {}", t.turn));
        if let Some(tier) = t.tier {
            ui.label(tf!("Таверна {tier}", "Tier {tier}"));
        }
        if t.evidence.is_some() || t.tier.is_some() {
            ui.label(tf!("Стол {}/7", "Board {}/7", t.slots));
        }
    });
    if !t.actions.is_empty() {
        hud::small(ui, tr!("Записанные действия", "Recorded actions"));
        ui.label(action_list(t));
    }
    if t.evidence.is_some() && t.kinds.is_none() {
        hud::small(
            ui,
            tr!(
                "Часть действий могла не попасть в журнал.",
                "Some actions may be missing from the log."
            ),
        );
    }
    let Some(gold) = t.gold else {
        hud::small(
            ui,
            tr!(
                "Конец хода не записан. Остаток золота неизвестен.",
                "Turn end missing. Remaining gold is unknown."
            ),
        );
        return;
    };
    ui.separator();
    ui.colored_label(
        GOLD,
        tf!(
            "Перед боем осталось {gold} зол.",
            "Gold left before combat · {gold}"
        ),
    );
    if t.triple {
        ui.label(tr!(
            "Можно было купить третью копию. Она осталась без заморозки.",
            "A third copy was affordable and not frozen."
        ));
    }
    if let Some(power) = &t.power {
        let name = i18n::name(power);
        ui.label(tf!(
            "Была доступна сила героя «{name}».",
            "Hero Power available · {name}"
        ));
    }
    if coach::flags(t)[3] {
        ui.label(tr!(
            "Три или больше обновлений без покупки.",
            "Three or more refreshes without buying."
        ));
    }
    if let Some(o) = t
        .option
        .as_ref()
        .filter(|o| (0..=gold).contains(&o.cost) && !o.label().trim().is_empty())
    {
        let left = gold - o.cost;
        ui.colored_label(
            hud::BLUE,
            tf!(
                "Доступное действие · {} за {} зол.",
                "Available action · {} for {} gold",
                o.label(),
                o.cost
            ),
        );
        hud::small(
            ui,
            tf!(
                "После действия осталось бы {left} зол.",
                "You would have {left} gold left."
            ),
        );
    }
    if let Some((text, advice)) = focus(t) {
        ui.separator();
        ui.colored_label(GREEN, tf!("На будущее · {text}", "Next time · {text}"));
        ui.label(advice);
    }
}
