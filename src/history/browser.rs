//! Browsing is read-only. Only an explicit change of session goal is persisted.
use super::*;
use crate::{i18n, meta_ui};
use egui::Color32;
use time::Date;
use windows_sys::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};

mod review;
pub(super) use review::Review;
#[cfg(test)]
mod tests;

#[derive(Default, Copy, Clone, Debug, PartialEq, Eq, Hash)]
enum Period {
    Today,
    Week,
    #[default]
    All,
}

fn local_day() -> Date {
    // SAFETY: GetLocalTime writes one SYSTEMTIME. Session timestamps use the same local clock.
    let mut now = std::mem::MaybeUninit::<SYSTEMTIME>::uninit();
    let local = unsafe {
        GetLocalTime(now.as_mut_ptr());
        now.assume_init()
    };
    Date::from_calendar_date(
        local.wYear as i32,
        (local.wMonth as u8).try_into().unwrap(),
        local.wDay as u8,
    )
    .unwrap()
}
impl Period {
    fn includes(self, game: &Record, today: Date) -> bool {
        if self == Self::All {
            return true;
        }
        let Some(day) = game.day() else { return false };
        let age = (today - day).whole_days();
        match self {
            Self::Today => age == 0,
            Self::Week => (0..7).contains(&age),
            Self::All => true,
        }
    }
}

#[derive(Default)]
pub(super) struct Browser {
    period: Period,
    group: Option<String>,
    review: Option<Review>,
    expanded: Option<String>,
    groups_shown: usize,
}

fn group_key(game: &Record, heroes: bool) -> &str {
    if heroes {
        &game.hero_id
    } else {
        i18n::build_key(&game.composition)
    }
}
fn group_name(game: &Record, heroes: bool) -> String {
    if heroes {
        i18n::card(&game.hero_id, &game.hero)
    } else {
        i18n::build(&game.composition)
    }
}

fn placement(place: Option<u8>) -> (String, Color32) {
    let color = match place {
        Some(1) => GOLD,
        Some(2..=4) => GREEN,
        _ => MUTED,
    };
    (place.map_or_else(|| "—".into(), |p| format!("#{p}")), color)
}

fn summary(ui: &mut Ui, stats: &Stats) {
    surface().inner_margin(12).show(ui,|ui|{
        ui.set_width(ui.available_width());
        ui.columns(4,|cols|{
            for (col,(label,value,color)) in cols.iter_mut().zip([
                (tr!("Матчи","Games"),stats.games.to_string(),TEXT),
                (tr!("Ср. место","Avg. place"),stats.avg(),GOLD),
                (tr!("Топ-4","Top 4"),stats.top4(),GREEN),
                (tr!("Победы","Wins"),stats.wins.to_string(),TEXT),
            ]){
                col.label(RichText::new(label).size(13.).color(MUTED));
                col.label(RichText::new(value).font(hud::semibold(22.)).color(color));
            }
        });
        if stats.places!=stats.games {hud::small(ui,tf!("Места известны в {} из {} партий. Среднее и топ-4 рассчитаны по ним.","Placements known for {} of {} games. Only those count towards average and top 4.",stats.places,stats.games));}
    });
}

impl History {
    pub(crate) fn scroll_key(&self) -> egui::Id {
        egui::Id::new((
            self.page,
            self.browser.period,
            &self.browser.group,
            self.browser.review.as_ref().map(|r| &r.id),
        ))
    }

    pub(super) fn show_browser(&mut self, ui: &mut Ui, art: &Art, builds: &[Build]) {
        let browser = &mut self.browser;
        let today = local_day();
        let previous = (self.page, browser.period);
        ui.horizontal_wrapped(|ui| {
            for (i, name) in [
                tr!("Партии", "Games"),
                tr!("Герои", "Heroes"),
                tr!("Сборки", "Builds"),
                tr!("Тренер", "Coach"),
            ]
            .into_iter()
            .enumerate()
            {
                ui.selectable_value(&mut self.page, i, name);
            }
            let free = ui.available_size_before_wrap().x;
            if free > 360. {
                ui.add_space(free - 330.);
            } else {
                ui.end_row();
            }
            for (p, name) in [
                (Period::Today, tr!("Сегодня", "Today")),
                (Period::Week, tr!("7 дней", "7 days")),
                (Period::All, tr!("Всё время", "All time")),
            ] {
                ui.selectable_value(&mut browser.period, p, name);
            }
        });
        if previous != (self.page, browser.period) {
            *browser = Browser {
                period: browser.period,
                ..Default::default()
            };
            self.shown = 0;
            self.trainer = Default::default();
        }
        if let Some(review) = &mut browser.review {
            if let Some(game) = self.data.games.get(&review.id) {
                if review.draw(ui, art, game) {
                    browser.review = None;
                }
                return;
            }
            browser.review = None;
        }
        let heroes = self.page == 1;
        let games: Vec<_> = self
            .data
            .games
            .iter()
            .rev()
            .filter(|(_, r)| {
                browser.period.includes(r, today)
                    && browser
                        .group
                        .as_ref()
                        .is_none_or(|g| group_key(r, heroes) == g)
            })
            .collect();
        if browser.group.is_some() {
            ui.horizontal_wrapped(|ui| {
                if ui.button(tr!("← К списку", "← Back to list")).clicked() {
                    browser.group = None;
                    browser.expanded = None;
                    self.shown = 0;
                }
                if let Some((_, r)) = games.first() {
                    ui.heading(group_name(r, heroes));
                }
            });
            if browser.group.is_none() {
                return;
            }
        }
        if games.is_empty() {
            ui.label(tr!(
                "За этот период нет завершённых партий. Выбери другой период.",
                "No completed games in this period. Choose another date range."
            ));
            return;
        }
        let mut stats = Stats::default();
        for (_, game) in &games {
            stats.add(game);
        }
        summary(ui, &stats);
        if self.page == 3 {
            let mut goal = self.data.goal;
            let practicing = surface()
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    self.trainer
                        .panel(ui, art, &games, &mut goal, &mut browser.review)
                })
                .inner;
            if !practicing {
                coach::show(ui, &games, goal, &mut browser.review);
            }
            if goal != self.data.goal {
                Arc::make_mut(&mut self.data).goal = goal;
                self.dirty = true;
            }
        } else if self.page != 0 && browser.group.is_none() {
            browser.groups(ui, art, &games, heroes, builds);
        } else {
            if stats.signals.iter().any(|n| *n >= 2) {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .selectable_label(
                            false,
                            RichText::new(tr!(
                                "Повторяющиеся ситуации → Тренер",
                                "Recurring patterns → Coach"
                            ))
                            .color(hud::BLUE),
                        )
                        .clicked()
                    {
                        self.page = 3;
                        browser.group = None;
                        browser.expanded = None;
                        self.shown = 0;
                    }
                });
            }
            let limit = self.shown.max(12);
            for (id, r) in games.iter().take(limit) {
                ui.push_id(id, |ui| browser.game(ui, art, id, r));
            }
            if games.len() > limit && ui.button(tr!("Ещё 12 матчей", "12 more games")).clicked()
            {
                self.shown = limit + 12;
            }
        }
    }
}

fn board(ui: &mut Ui, art: &Art, r: &Record) {
    if r.board.is_empty() {
        hud::small(
            ui,
            tr!(
                "В последней записи нет существ.",
                "No minions in the last snapshot."
            ),
        );
    } else {
        hud::small(ui, tr!("Последний известный стол", "Last recorded board"));
        strip(
            ui,
            art,
            &r.board,
            |c| {
                art.display(c.card_id.as_deref())
                    .map_or_else(|| r.name(c), |f| &f.name)
            },
            None,
        );
    }
}

fn game_header(ui: &mut Ui, art: &Art, r: &Record) {
    let (place, col) = placement(r.place);
    let name = group_name(r, true);
    ui.horizontal(|ui| {
        ui.label(RichText::new(place).font(hud::semibold(22.)).color(col));
        meta_ui::small_portrait(ui, art, Some(&r.hero_id), &name, 44.);
        ui.vertical(|ui| {
            if ui.available_width() < 450. {
                ui.strong(name);
                ui.colored_label(hud::BLUE, group_name(r, false));
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(name);
                    ui.colored_label(hud::BLUE, group_name(r, false));
                });
            }
            let tier = r.tier.map_or_else(|| "—".into(), |n| n.to_string());
            hud::small(
                ui,
                tf!(
                    "{}  ·  ход {}  ·  таверна {tier}",
                    "{}  ·  turn {}  ·  tier {tier}",
                    r.date(),
                    r.turn
                ),
            );
        });
    });
}

impl Browser {
    fn game(&mut self, ui: &mut Ui, art: &Art, id: &str, r: &Record) {
        surface().inner_margin(11).show(ui, |ui| {
            ui.set_width(ui.available_width());
            game_header(ui, art, r);
            let expanded = self.expanded.as_deref() == Some(id);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_label(
                        expanded,
                        if expanded {
                            tr!("Скрыть стол", "Hide board")
                        } else {
                            tr!("Показать стол", "Show board")
                        },
                    )
                    .clicked()
                {
                    self.expanded = (!expanded).then(|| id.to_owned());
                }
                if let Some(t) = review::initial(r) {
                    if ui
                        .button(RichText::new(tr!("Разобрать партию", "Review game")).color(GOLD))
                        .clicked()
                    {
                        self.review = Some(Review::new(id, t.turn));
                    }
                    if let Some(topic) = review::topic(t) {
                        hud::small(ui, tf!("Ход {} · {topic}", "Turn {} · {topic}", t.turn));
                    }
                } else {
                    hud::small(ui, tr!("Нет записи ходов", "No turns recorded"));
                }
            });
            if self.expanded.as_deref() == Some(id) {
                if r.board.is_empty() || r.reviews.is_empty() {
                    board(ui, art, r);
                } else {
                    hud::small(
                        ui,
                        tr!(
                            "Последний стол · наведи на карту для подробностей",
                            "Last board · hover over a card for details"
                        ),
                    );
                    crate::companion::compact_board(ui, art, &r.board, |c| {
                        art.display(c.card_id.as_deref())
                            .map_or_else(|| r.name(c), |f| &f.name)
                    });
                }
            }
        });
    }

    fn groups(
        &mut self,
        ui: &mut Ui,
        art: &Art,
        games: &Games<'_>,
        heroes: bool,
        builds: &[Build],
    ) {
        let mut groups = BTreeMap::new();
        for &(_, game) in games {
            let entry = groups
                .entry(group_key(game, heroes))
                .or_insert_with(|| (game, Stats::default()));
            if game.place.is_some() && (entry.1.best.is_none() || game.place < entry.1.best) {
                entry.0 = game;
            }
            entry.1.add(game);
        }
        let mut rows: Vec<_> = groups.into_iter().collect();
        rows.sort_by_key(|(_, (_, stats))| std::cmp::Reverse(stats.games));
        if !heroes {
            hud::small(
                ui,
                tr!(
                    "Сборка определяется по последнему столу. Если её не удалось определить, показана раса или направление.",
                    "Builds are inferred from the last board. When uncertain, the main type or direction is shown."
                ),
            );
        }
        let limit = self.groups_shown.max(12);
        for &(key, (sample, ref stats)) in rows.iter().take(limit) {
            ui.push_id(key, |ui| {
                surface().inner_margin(11).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        let name = group_name(sample, heroes);
                        if heroes {
                            meta_ui::small_portrait(ui, art, Some(key), &name, 42.);
                        }
                        ui.strong(name);
                        let (best, col) = placement(stats.best);
                        ui.colored_label(col, tf!("Лучшее место {best}", "Best finish {best}"));
                        if ui
                            .button(tf!("Партии ({}) →", "Games ({}) →", stats.games))
                            .clicked()
                        {
                            self.group = Some(key.to_owned());
                        }
                    });
                    if !heroes {
                        let (core, cards) = representatives(sample, builds);
                        if !cards.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                hud::small(
                                    ui,
                                    if core {
                                        tr!("Ключевые карты", "Core cards")
                                    } else {
                                        tr!("Пример стола", "Example board")
                                    },
                                );
                                for c in cards {
                                    let name = art
                                        .display(c.card_id.as_deref())
                                        .map_or_else(|| sample.name(c), |f| &f.name);
                                    meta_ui::small_portrait(
                                        ui,
                                        art,
                                        c.card_id.as_deref(),
                                        name,
                                        38.,
                                    );
                                }
                            });
                        }
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(GOLD, tf!("Ср. место {}", "Avg. place {}", stats.avg()));
                        ui.colored_label(GREEN, tf!("Топ-4 {}", "Top 4 {}", stats.top4()));
                        ui.label(tf!("Побед {}", "Wins {}", stats.wins));
                        if stats.places < stats.games {
                            hud::small(
                                ui,
                                tf!("Известно мест · {}", "Known places · {}", stats.places),
                            );
                        }
                    });
                })
            });
        }
        if rows.len() > limit && ui.button(tr!("Показать ещё", "Show more")).clicked() {
            self.groups_shown = limit + 12;
        }
    }
}

fn representatives<'a>(sample: &'a Record, builds: &[Build]) -> (bool, Vec<&'a RecruitCard>) {
    if sample.matched
        && let Some(b) = builds
            .iter()
            .find(|b| i18n::build_key(&b.title) == group_key(sample, false))
    {
        let cards: Vec<_> = b
            .core
            .iter()
            .filter_map(|key| {
                sample
                    .board
                    .iter()
                    .find(|c| b.matches_card(key, c.card_id.as_deref(), sample.name(c)))
            })
            .take(5)
            .collect();
        if !cards.is_empty() {
            return (true, cards);
        }
    }
    (false, sample.board.iter().take(7).collect())
}
