//! The automatic page follows confirmed client phases, never individual log lines.
use super::*;
use crate::hero_log::MatchLog;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    Heroes,
    Tavern(u32),
    Discover(Option<u32>),
    Timewarp(Option<u32>),
    Combat,
    Result,
}

impl Phase {
    pub(super) fn shows_previous_odds(self, enabled: bool, fight: u32) -> bool {
        enabled && matches!(self, Self::Tavern(turn) if fight.checked_add(1) == Some(turn))
    }

    pub(super) fn current(game: &MatchLog) -> Option<Self> {
        if game.pick.visible() {
            return Some(Self::Heroes);
        }
        if game.hud_result().is_some() {
            return Some(Self::Result);
        }
        if game.recruit.hud_choices().is_some() {
            return Some(Self::Discover(game.recruit.choice_id));
        }
        match game.hud_view()? {
            RecruitView::Tavern(s) if game.recruit.spatial_shop_ready() => {
                Some(Self::Tavern(s.turn))
            }
            RecruitView::Combat(_) => Some(Self::Combat),
            RecruitView::Timewarp(shop) => Some(Self::Timewarp(shop.visit)),
            _ => None,
        }
    }

    fn keys(self) -> Vec<(&'static str, &'static str)> {
        let builds = ("2", tr!("Сборки", "Builds"));
        match self {
            Self::Tavern(_) => vec![
                builds,
                ("3", tr!("План", "Plan")),
                ("4", tr!("Продажа", "Sell")),
            ],
            Self::Heroes => vec![builds, ("3", tr!("Все герои", "All heroes"))],
            Self::Discover(_) | Self::Timewarp(_) => {
                vec![("3", tr!("Все варианты", "All options"))]
            }
            Self::Combat => vec![("3", tr!("Подробности боя", "Combat details"))],
            Self::Result => vec![
                ("3", tr!("Последний стол", "Last board")),
                ("Ctrl+Shift+M", tr!("Окно", "Window")),
            ],
        }
    }

    fn heading(self) -> (&'static str, hud::ornament::Glyph, Color32) {
        use hud::ornament::Glyph;
        match self {
            Self::Heroes => (tr!("Выбор героя", "Hero selection"), Glyph::Heart, GOLD),
            Self::Tavern(_) => (tr!("Таверна", "Tavern"), Glyph::Tavern, GOLD),
            Self::Discover(_) => (tr!("Раскопка", "Discover"), Glyph::Cards, GREEN),
            Self::Timewarp(_) => ("Timewarp", Glyph::Coins, BLUE),
            Self::Combat => (tr!("Бой", "Combat"), Glyph::Swords, WARN),
            Self::Result => (tr!("Итог матча", "Match result"), Glyph::Route, GOLD),
        }
    }
}

impl HudPages {
    pub(super) fn follow(&mut self, enabled: bool, game_id: u64, phase: Option<Phase>) {
        if !enabled {
            self.last_phase = None;
        } else if let Some(phase) = phase
            && self.last_phase != Some((game_id, phase))
        {
            // Waiting for options between purchases is not a phase transition.
            self.last_phase = Some((game_id, phase));
            self.select(Tab::Match, 0);
        }
    }
}

impl Overlay {
    pub(super) fn compact_hint(&self, phase: Option<Phase>) -> Marker {
        let mut title = phase
            .map_or(self.hud.tab.key().1, |p| p.heading().0)
            .to_string();
        let mut detail = tr!("Подробности · Ctrl+Shift+M", "Details · Ctrl+Shift+M").to_string();
        if !self.usable() {
            title = tr!("Загрузка матча", "Loading match").into();
        } else if self.hidden() {
            detail = tr!("3 · Открыть совет", "3 · Reveal advice").into();
        } else if self.hud.tab == Tab::Meta || self.hud.tab == Tab::Sales {
            title = self.hud.tab.key().1.into();
        } else if let Some((offers, Some(snapshot))) = self.log.game.recruit.hud_choices()
            && let Some((card, why)) = self.discover_pick(offers, snapshot)
        {
            title = tf!("Бери №{} · {}", "Pick #{} · {}", card.slot, self.name(card));
            detail = why;
        } else if let Some(Phase::Heroes) = phase
            && let Some(slot) = self.hovered_hero.or_else(|| self.best_slot())
            && let Some(id) = self.log.game.pick.offers.get(&slot)
            && let Some(hero) = self.stats.hero(self.log.game.pick.build, id)
        {
            let name = crate::i18n::card(id, hud::hero_name(hero, crate::i18n::english()));
            title = format!("№{slot} · {name}");
            let context = self.offer_context(hero);
            if let Some(option) = self.offer_builds(&context).first() {
                detail = option.label();
            } else if !self.stats.patch_unverified()
                && let Some(note) = context.tribe_note()
            {
                detail = note;
            }
        } else if let Some(Phase::Tavern(turn)) = phase
            && let Some(RecruitView::Tavern(s)) = self.log.game.hud_view()
        {
            title = tf!("Ход {turn}", "Turn {turn}");
            if self.settings.show_purchase && !self.minimal() {
                let hero = self.hero_context();
                let action = self.brief_action(s, &self.turn.first(s, self.advice(hero.as_ref())));
                title = action.summary();
                if let Some(fact) = action.reasons.first() {
                    detail.clone_from(fact);
                } else if let Some((_, left)) = action.budget {
                    detail = tf!("Останется {left} зол.", "{left} gold left");
                }
            }
            if let Some(card) = s.shop.iter().find(|c| Some(c.entity_id) == self.hovered) {
                detail = format!("№{} · {}", card.slot, self.name(card));
            } else if self.log.game.recruit.spatial_shop_ready()
                && let Some((card, cost)) = s.activations().next()
            {
                let slot = card.slot;
                detail = tf!(
                    "Активация №{slot} · {cost} зол. · {}",
                    "Activate #{slot} · {cost} gold · {}",
                    self.name(card)
                );
            }
        }
        Marker {
            title,
            detail,
            accent: Accent::Neutral,
        }
    }

    pub(super) fn draw_context(&self, ui: &mut egui::Ui, phase: Phase) {
        let game = &self.log.game;
        if !matches!(phase, Phase::Tavern(_)) {
            let (title, icon, color) = phase.heading();
            hud::phase_heading(ui, title, icon, color);
        }
        if self.hidden() {
            self.draw_match(ui, true);
            return;
        }
        match phase {
            Phase::Heroes => self.hero_comparison(ui),
            Phase::Tavern(_) => self.draw_match(ui, true),
            Phase::Discover(_) => {
                if let Some((offers, Some(s))) = game.recruit.hud_choices()
                    && let Some((card, why)) = self.discover_pick(offers, s)
                {
                    self.focus_card(
                        ui,
                        tf!("Бери №{}", "Pick #{}", card.slot),
                        self.name(card).to_owned(),
                        card.card_id.clone(),
                        vec![why],
                        GREEN,
                    );
                } else {
                    hud::small(
                        ui,
                        tr!("Пока нет надёжной рекомендации", "No reliable pick yet"),
                    );
                }
            }
            Phase::Timewarp(_) => {
                if let Some(RecruitView::Timewarp(shop)) = game.hud_view() {
                    self.context_timewarp(ui, shop);
                }
            }
            Phase::Combat => {
                if let Some(RecruitView::Combat(Some(s))) = game.hud_view() {
                    hud::line(
                        ui,
                        tf!(
                            "Ход {}  ·  На столе {} / 7",
                            "Turn {}  ·  Board {} / 7",
                            s.turn,
                            s.board.len()
                        ),
                        TEXT,
                    );
                }
                if self.settings.show_opponents {
                    if let Some(o) = game.recruit.hud_opponent() {
                        let strongest = o
                            .cards
                            .iter()
                            .filter(|c| c.attack.is_some())
                            .max_by_key(|c| c.attack);
                        if let Some(c) = strongest {
                            let atk = number(c.attack);
                            let hp = number(c.health);
                            self.focus_card(
                                ui,
                                tf!(
                                    "Соперник №{} · Макс. атака",
                                    "Opponent #{} · Highest attack",
                                    o.player
                                ),
                                self.name(c).to_owned(),
                                c.card_id.clone(),
                                vec![tf!(
                                    "{atk}/{hp}  ·  На столе {} / 7",
                                    "{atk}/{hp}  ·  Board {} / 7",
                                    o.cards.len()
                                )],
                                WARN,
                            );
                        } else {
                            hud::small(
                                ui,
                                tf!(
                                    "Соперник №{} · {} на столе",
                                    "Opponent #{} · {} on board",
                                    o.player,
                                    o.cards.len()
                                ),
                            );
                        }
                    } else {
                        hud::small(
                            ui,
                            tr!("Ждём данные о сопернике…", "Waiting for opponent data…"),
                        );
                    }
                }
            }
            Phase::Result => {
                if let Some((result, snapshot)) = game.hud_result() {
                    let mut details = vec![];
                    if let Some(s) = snapshot {
                        details.push(tf!(
                            "Ход {}  ·  Таверна {}",
                            "Turn {}  ·  Tier {}",
                            s.turn,
                            number(s.tier)
                        ));
                    }
                    let place = game.recruit.placement().filter(|_| game.recruit.complete);
                    let title =
                        place.map_or_else(|| result.to_owned(), |n| tf!("{n} место", "Place {n}"));
                    self.focus_card(
                        ui,
                        tr!("Результат", "Result").into(),
                        title,
                        None,
                        details,
                        if place.is_some_and(|n| n <= 4) {
                            GREEN
                        } else {
                            GOLD
                        },
                    );
                    if game.recruit.complete {
                        crate::history::highlight(ui, &game.recruit.reviews, true);
                    }
                }
            }
        }
        if !matches!(phase, Phase::Heroes | Phase::Tavern(_)) {
            hud::phase_keys(ui, &phase.keys());
        }
    }

    fn focus_card(
        &self,
        ui: &mut egui::Ui,
        label: String,
        title: String,
        card_id: Option<String>,
        reasons: Vec<String>,
        color: Color32,
    ) {
        hud::Action {
            label,
            title,
            card_id,
            budget: None,
            reasons,
            color,
        }
        .show(ui, &self.art);
    }

    fn context_timewarp(&self, ui: &mut egui::Ui, shop: &TimewarpShop) {
        let balance = number(shop.chronum);
        hud::line(ui, tf!("Хронумы · {balance}", "Chronums · {balance}"), BLUE);
        if !self.settings.show_purchase || self.minimal() {
            return;
        }
        let ranked = candidates(
            shop,
            self.manacost.timewarp.as_ref(),
            self.hero_context().as_ref(),
            &self.plan.focus,
        );
        let slots = best_bundle(&ranked, shop.chronum);
        let Some(first) = ranked.iter().find(|c| Some(&c.card.slot) == slots.first()) else {
            hud::small(ui, tr!("Нет подходящего набора", "No suitable bundle"));
            return;
        };
        let mut details = Vec::new();
        if let Some((cost, budget)) = first.card.buy_cost.zip(shop.chronum) {
            details.push(tf!(
                "{cost} хрон. · останется {}",
                "{cost} Chronums · {} left",
                budget - cost
            ));
        }
        if slots.len() > 1 {
            let rest = slots[1..]
                .iter()
                .map(|n| tf!("№{n}", "#{n}"))
                .collect::<Vec<_>>()
                .join(", ");
            details.push(tf!("Затем {rest}", "Then {rest}"));
        } else if let Some(why) = first.reason.first() {
            details.push((*why).into());
        }
        self.focus_card(
            ui,
            tf!("Сначала №{}", "First #{}", first.card.slot),
            self.name(first.card).to_owned(),
            first.card.card_id.clone(),
            details,
            BLUE,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previous_percentages_are_optional_and_only_for_the_next_shop() {
        assert!(Phase::Tavern(6).shows_previous_odds(true, 5));
        assert!(!Phase::Tavern(6).shows_previous_odds(false, 5));
        for phase in [
            Phase::Heroes,
            Phase::Tavern(5),
            Phase::Tavern(7),
            Phase::Combat,
            Phase::Discover(None),
            Phase::Timewarp(None),
            Phase::Result,
        ] {
            assert!(!phase.shows_previous_odds(true, 5));
        }
    }

    #[test]
    fn phase_controls_fit_small_and_large_panels_in_both_languages() {
        use crate::i18n::{self, Language};
        let ctx = egui::Context::default();
        hud::install(&ctx);
        for language in [Language::English, Language::Russian] {
            i18n::set(language);
            for (font_size, scale) in [(13, 0.65), (19, 0.65), (19, 1.3)] {
                let width = WIDTH * scale;
                let _ = ctx.run(Default::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let content = ui.vertical(|ui| {
                            ui.set_width(width);
                            hud::style(
                                ui,
                                &Settings {
                                    font_size,
                                    ..Default::default()
                                },
                                scale,
                            );
                            for phase in [
                                Phase::Heroes,
                                Phase::Tavern(1),
                                Phase::Discover(None),
                                Phase::Timewarp(None),
                                Phase::Combat,
                                Phase::Result,
                            ] {
                                let (title, icon, color) = phase.heading();
                                hud::phase_heading(ui, title, icon, color);
                                hud::phase_keys(ui, &phase.keys());
                            }
                        });
                        assert!(
                            content.response.rect.width() <= width + 1.,
                            "expected {width}, got {:?}",
                            content.response.rect
                        );
                    });
                });
            }
        }
    }

    #[test]
    fn manual_pages_survive_rerolls_but_not_new_phases() {
        let mut h = HudPages::default();
        h.follow(true, 8, Some(Phase::Heroes));
        h.select(Tab::Meta, 12);
        h.select(Tab::Meta, 12);
        h.follow(true, 8, Some(Phase::Heroes));
        assert_eq!((h.tab, h.meta_page), (Tab::Meta, 1));
        for phase in [
            Phase::Tavern(5),
            Phase::Discover(Some(1)),
            Phase::Discover(Some(2)),
            Phase::Tavern(5),
            Phase::Timewarp(Some(1)),
            Phase::Combat,
            Phase::Tavern(6),
            Phase::Tavern(7),
            Phase::Result,
        ] {
            h.follow(true, 8, Some(phase));
            assert_eq!((h.tab, h.meta_page), (Tab::Match, 0));
            h.select(Tab::Action, 0);
            h.follow(true, 8, None);
            h.follow(true, 8, Some(phase));
            assert_eq!(h.tab, Tab::Action);
        }
        h.follow(true, 9, Some(Phase::Result));
        assert_eq!(h.tab, Tab::Match);
        h.select(Tab::Sales, 0);
        h.follow(false, 9, Some(Phase::Combat));
        assert_eq!(h.tab, Tab::Sales);
    }
}
