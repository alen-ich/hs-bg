//! One comparison for the portrait labels, the quick pick and the overview.
use super::*;
use crate::art::Art;
use egui::{RichText, Ui, vec2};

#[cfg(test)]
mod tests;

struct Offer<'a> {
    slot: u32,
    name: String,
    hero: Option<HeroContext<'a>>,
    stats: Placement,
}

pub(super) fn place(value: f64) -> String {
    let value = format!("{value:.2}");
    if crate::i18n::english() {
        value
    } else {
        value.replace('.', ",")
    }
}

impl Offer<'_> {
    fn missing(&self) -> Option<&'static str> {
        let h = self.hero.as_ref()?;
        h.power_tribe().filter(|t| h.lobby.get(*t) == Some(&false))
    }
    fn place(&self) -> String {
        self.stats.avg.map_or_else(|| "—".into(), place)
    }
    fn title(&self) -> String {
        tf!("№{} · {}", "#{} · {}", self.slot, self.name)
    }
    fn guide(&self, ui: &mut Ui, art: &Art, options: &[OptionRow<'_>], inspect: bool) {
        let Some(h) = &self.hero else { return };
        if let Some(power) = &h.stats.hero_power {
            let effect = if crate::i18n::english() {
                &power.text_en
            } else {
                &power.text_ru
            };
            if !effect.is_empty() {
                let mut label = tr!("Сила героя", "Hero Power").to_owned();
                if let Some(cost) = power.cost.filter(|&n| n > 0) {
                    label.push_str(&tf!(" · {cost} зол.", " · {cost} gold"));
                }
                ui.label(RichText::new(label).strong().color(GOLD));
                ui.label(effect);
            }
        }
        if let Some(t) = h.power_tribe() {
            let name = hud::tribe(t);
            match h.lobby.get(t) {
                Some(true) if options.is_empty() => hud::small(
                    ui,
                    tf!(
                        "{name} есть в лобби · нет подходящей сборки",
                        "{name} in lobby · no matching build"
                    ),
                ),
                Some(true) => hud::small(ui, tf!("{name} есть в лобби", "{name} in this lobby")),
                Some(false) => {
                    ui.colored_label(
                        WARN,
                        tf!("{name} · нет в лобби", "{name} · absent from lobby"),
                    );
                }
                None => hud::small(
                    ui,
                    tf!("{name} · ждём подтверждения", "{name} · not confirmed"),
                ),
            }
        } else {
            let types = TRIBES
                .iter()
                .filter(|(t, _)| h.lobby.get(*t) == Some(&true) && h.prefers(t))
                .map(|(t, _)| hud::tribe(t))
                .collect::<Vec<_>>();
            if !types.is_empty() {
                hud::small(ui, tf!("Подходят · {}", "Good fit · {}", types.join(", ")));
            } else if !h.lobby.values().any(|&v| v) {
                hud::small(ui, tr!("Расы лобби уточняются", "Checking lobby types"));
            }
        }
        if self.missing().is_some() {
            return;
        }
        if inspect
            && let Some(point) = h.curve(2).filter(|p| {
                (1..=6).contains(&p.recommended_tavern_tier)
                    && (50.0..=100.).contains(&p.pct_at_tier)
            })
        {
            let tier = point.recommended_tavern_tier;
            ui.label(
                RichText::new(tf!(
                    "Ход 2 · таверна {tier} в {:.0}% игр",
                    "Turn 2 · Tier {tier} in {:.0}% of games",
                    point.pct_at_tier
                ))
                .color(BLUE),
            );
        }
        for option in options.iter().take(if inspect { 2 } else { 1 }) {
            let title = crate::i18n::build(&option.build.title);
            let (title, color) = if option.reason.is_some() {
                (title, GREEN)
            } else {
                (
                    tf!("Вариант лобби · {title}", "Lobby option · {title}"),
                    MUTED,
                )
            };
            ui.label(RichText::new(title).strong().color(color));
            if inspect {
                if h.power_tribe().is_none()
                    && let Some(why) = &option.reason
                {
                    hud::small(ui, why);
                }
                option.portraits(ui, art, 42.);
            }
        }
    }
}

pub(in crate::overlay) struct Draft<'a> {
    rows: Vec<Offer<'a>>,
    comparable: bool,
    verified: bool,
}

#[derive(Clone, Copy)]
enum Metric {
    Average,
    Top4,
    First,
}

impl Metric {
    // Compare what the player actually sees. A rounding tie has no sole winner.
    fn key(self, p: &Placement) -> Option<i32> {
        let rate = |n: f64| {
            (0.0..=100.)
                .contains(&n)
                .then(|| n.round_ties_even() as i32)
        };
        match self {
            Self::Average => p
                .avg
                .filter(|x| (1.0..=8.).contains(x))
                .map(|x| -(x * 100.).round_ties_even() as i32),
            Self::Top4 => rate(p.top4?),
            Self::First => rate(p.first?),
        }
    }
}

impl Draft<'_> {
    fn at(&self, slot: u32) -> Option<&Offer<'_>> {
        self.rows.iter().find(|r| r.slot == slot)
    }
    fn leader(&self, metric: Metric, lobby: bool) -> Option<u32> {
        if !self.verified || !self.comparable || self.rows.len() < 2 {
            return None;
        }
        let mut highest = i32::MIN;
        let mut slot = None;
        for row in &self.rows {
            let key = metric.key(&row.stats)?;
            if lobby && row.missing().is_some() {
                continue;
            }
            if key > highest {
                highest = key;
                slot = Some(row.slot);
            } else if key == highest {
                slot = None;
            }
        }
        slot
    }
    pub(in crate::overlay) fn average(&self) -> Option<u32> {
        self.leader(Metric::Average, false)
    }
    pub(in crate::overlay) fn recommended(&self) -> Option<u32> {
        self.leader(Metric::Average, true)
    }
    fn marker(&self, row: &Offer<'_>) -> Marker {
        if Metric::Average.key(&row.stats).is_none() {
            return Marker {
                title: if row.hero.is_some() {
                    tr!("Мало данных", "Too few games")
                } else {
                    tr!("Нет рейтинга", "Unrated")
                }
                .into(),
                detail: tf!("От {} игр", "Min. {} games", crate::tavern_compass::SAMPLE),
                accent: Accent::Neutral,
            };
        }
        let top = hud::rate(row.stats.top4);
        let place = row.place();
        let avg = tf!("Ср. место {place}", "Avg. place {place}");
        let top4 = tf!("Топ-4 · {top}", "Top 4 · {top}");
        let (title, detail, accent) = if let Some(tribe) = row.missing() {
            (
                tf!("{} · нет в лобби", "{} · absent", hud::tribe(tribe)),
                avg,
                Accent::Neutral,
            )
        } else if self.recommended() == Some(row.slot) {
            let label = if self.average() == Some(row.slot) {
                tr!("Лучшее среднее", "Best average")
            } else {
                tr!("Совет для лобби", "Lobby pick")
            };
            (label.into(), format!("{place} · {top4}"), Accent::Buy)
        } else if self.leader(Metric::Top4, false) == Some(row.slot) {
            (
                tf!("Чаще в топ-4 · {top}", "Most top 4s · {top}"),
                avg,
                Accent::Bundle,
            )
        } else {
            (top4, avg, Accent::Neutral)
        };
        Marker {
            title,
            detail,
            accent,
        }
    }
    fn no_pick(&self) -> &'static str {
        if !self.verified {
            tr!("Патч пока не подтверждён", "Patch not verified yet")
        } else if !self.comparable
            || self.rows.len() < 2
            || self.rows.iter().any(|r| r.stats.avg.is_none())
        {
            tr!(
                "Не хватает общих данных для сравнения",
                "Not enough shared data to compare"
            )
        } else if self.rows.iter().all(|r| r.missing().is_some()) {
            tr!("В лобби нет нужных рас", "Required types are absent")
        } else {
            tr!("По среднему месту ничья", "Tied on average place")
        }
    }

    fn quick(
        &self,
        ui: &mut Ui,
        art: &Art,
        hover: Option<u32>,
        plates: bool,
        options: &[OptionRow<'_>],
    ) {
        let suggested = self.recommended();
        let inspect = hover.is_some();
        let Some(row) = hover.or(suggested).and_then(|slot| self.at(slot)) else {
            ui.colored_label(GOLD, self.no_pick());
            self.table(ui, art);
            hud::small(
                ui,
                tr!("Наведи на героя для разбора", "Hover a hero for details"),
            );
            return;
        };
        let active = suggested == Some(row.slot);
        let label = if !active {
            tr!("Разбор героя", "Hero details")
        } else if self.average() == suggested {
            tr!("Лучшее среднее место", "Best average place")
        } else {
            tr!("Совет для лобби", "Lobby pick")
        };
        let place = row.place();
        let top = hud::rate(row.stats.top4);
        let reason = if row.stats.avg.is_some() {
            tf!(
                "Среднее место {place}  ·  Топ-4 {top}",
                "Average place {place}  ·  Top 4 {top}"
            )
        } else {
            self.no_pick().into()
        };
        hud::Action {
            label: label.into(),
            title: row.title(),
            card_id: row.hero.as_ref().map(|h| h.stats.hero_id.clone()),
            budget: None,
            reasons: vec![reason],
            color: if active { GREEN } else { BLUE },
        }
        .show_brief(ui, art);
        if !inspect {
            if let Some(excluded) = self.average().and_then(|n| self.at(n))
                && let Some(t) = excluded.missing()
            {
                hud::small(
                    ui,
                    tf!(
                        "№{} лидирует по месту, но в лобби нет нужной расы ({})",
                        "#{} leads on average but lacks its type ({})",
                        excluded.slot,
                        hud::tribe(t)
                    ),
                );
            } else if let Some(other) = self.leader(Metric::Top4, true).and_then(|n| self.at(n))
                && other.slot != row.slot
            {
                let title = other.title();
                let rate = hud::rate(other.stats.top4);
                ui.label(
                    RichText::new(tf!(
                        "{title} чаще в топ-4 · {rate}",
                        "{title} reaches top 4 more often · {rate}"
                    ))
                    .color(BLUE),
                );
            }
        }
        row.guide(ui, art, options, inspect);
        if !plates && !inspect {
            self.table(ui, art);
        }
        hud::small(ui, tr!("[3] Сравнить героев", "[3] Compare heroes"));
    }

    fn overview(&self, ui: &mut Ui, art: &Art) {
        ui.label(
            RichText::new(tr!("Сравнение героев", "Compare heroes"))
                .strong()
                .color(GOLD),
        );
        self.table(ui, art);
        if self.recommended().is_none() {
            ui.colored_label(GOLD, self.no_pick());
        } else {
            hud::small(
                ui,
                tr!(
                    "Чем ниже среднее место, тем лучше.",
                    "Lower average place is better."
                ),
            );
        }
    }

    fn table(&self, ui: &mut Ui, art: &Art) {
        let leaders = [
            self.average(),
            self.leader(Metric::Top4, false),
            self.leader(Metric::First, false),
        ];
        let size = egui::TextStyle::Body
            .resolve(ui.style())
            .size
            .clamp(12., 16.);
        let narrow = ui.available_width() < 17. * size;
        let labels = [
            tr!("Место", "Avg."),
            tr!("Топ-4", "Top 4"),
            tr!("Топ-1", "1st"),
        ];
        let columns = |ui: &Ui, r: Rect, row: Option<&Offer<'_>>| {
            let cell = (size * 3.3).min(r.width() / 3.);
            let values =
                row.map(|o| [o.place(), hud::rate(o.stats.top4), hud::rate(o.stats.first)]);
            for i in 0..3 {
                let center = r.right_center() - vec2((2.5 - i as f32) * cell, 0.);
                let value = values.as_ref().map_or(labels[i], |arr| arr[i].as_str());
                let best = row.is_some_and(|o| leaders[i] == Some(o.slot));
                let color = if best {
                    [GREEN, BLUE, GOLD][i]
                } else if row.is_some() {
                    TEXT
                } else {
                    MUTED
                };
                ui.painter().text(
                    center,
                    egui::Align2::CENTER_CENTER,
                    value,
                    hud::semibold(size * 0.87),
                    color,
                );
                if best {
                    ui.painter().hline(
                        center.x - 10. ..=center.x + 10.,
                        center.y + size * 0.66,
                        (1.5, color),
                    );
                }
            }
            r.with_max_x(r.right() - cell * 3.)
        };
        let band = |ui: &mut Ui, h| {
            ui.allocate_exact_size(vec2(ui.available_width(), h), egui::Sense::hover())
                .0
        };
        let header = band(ui, size * 1.45);
        let left = columns(ui, header, None);
        if left.width() >= 47. {
            meta_ui::clipped(ui, left, tr!("Герой", "Hero"), size * 0.9, MUTED);
        }
        for row in &self.rows {
            let r = band(ui, size * if narrow { 3.55 } else { 2.8 });
            let active = self.recommended() == Some(row.slot);
            if active {
                ui.painter()
                    .rect_filled(r, 5, hud::tint(hud::SURFACE, GREEN, 10));
            }
            let left = columns(
                ui,
                if narrow {
                    r.with_min_y(r.top() + size * 1.65)
                } else {
                    r
                },
                Some(row),
            );
            let mut label = if narrow {
                r.with_max_y(r.top() + size * 1.65)
            } else {
                left
            };
            if label.width() > size * 8.
                && let Some(h) = &row.hero
            {
                let pic = Rect::from_center_size(
                    label.left_center() + vec2(size, 0.),
                    Vec2::splat(size * 1.65),
                );
                meta_ui::portrait(ui, art, Some(&h.stats.hero_id), &row.name, pic);
                label.min.x = pic.right() + 4.;
            }
            let color = if active { GREEN } else { TEXT };
            super::super::builds::text(
                ui,
                label,
                &row.title(),
                hud::semibold(size * 0.86),
                color,
                if narrow { 1 } else { 2 },
            );
        }
    }
}

impl Overlay {
    pub(in crate::overlay) fn hero_comparison(&self, ui: &mut Ui) {
        let draft = self.hero_draft();
        let options = self
            .hovered_hero
            .or_else(|| draft.recommended())
            .and_then(|slot| draft.at(slot)?.hero.as_ref())
            .map(|h| self.offer_builds(h))
            .unwrap_or_default();
        draft.quick(ui, &self.art, self.hovered_hero, self.hero_plates, &options);
    }
    pub(in crate::overlay) fn hero_overview(&self, ui: &mut Ui) {
        let draft = self.hero_draft();
        draft.overview(ui, &self.art);
        self.hero_source(ui);
        if let Some(row) = self
            .hovered_hero
            .or_else(|| draft.recommended())
            .and_then(|s| draft.at(s))
            && let Some(h) = &row.hero
        {
            ui.label(RichText::new(row.title()).color(BLUE));
            self.samples(ui, h.stats);
        }
        hud::small(ui, tr!("[1] К совету", "[1] Back to advice"));
    }
    pub(in crate::overlay) fn hero_draft(&self) -> Draft<'_> {
        let pick = &self.log.game.pick;
        let verified = !self.stats.patch_unverified();
        let mix = self.sources();
        let baseline = self.manacost.heroes().map_or(4.5, |(_, h)| h.baseline);
        let rows = pick
            .offers
            .iter()
            .map(|(&slot, id)| {
                let hero = self.stats.hero(pick.build, id);
                let name = hero.map_or_else(
                    || crate::i18n::card(id, self.log.game.recruit.hero_name(id)),
                    |h| crate::i18n::card(&h.hero_id, hud::hero_name(h, crate::i18n::english())),
                );
                let hero = hero.filter(|_| verified).map(|h| self.offer_context(h));
                let stats = hero
                    .as_ref()
                    .map(|h| {
                        let (tc, mc) = self.observations(&h.stats.hero_id);
                        mix.placement(tc, mc, baseline)
                    })
                    .unwrap_or_default();
                Offer {
                    slot,
                    name,
                    hero,
                    stats,
                }
            })
            .collect();
        Draft {
            rows,
            comparable: mix.tc > 0. || mix.mc > 0.,
            verified,
        }
    }

    pub(in crate::overlay) fn hero_markers(&self, game: Rect) -> Vec<(Rect, Marker)> {
        if !self.settings.hero_labels
            || self.stats.patch_unverified()
            || (self.compass.current.is_none() && self.manacost.heroes().is_none())
        {
            return vec![];
        }
        self.hero_draft().markers(game)
    }
}

impl Draft<'_> {
    fn markers(&self, game: Rect) -> Vec<(Rect, Marker)> {
        let slots: Vec<_> = self.rows.iter().map(|row| row.slot).collect();
        let Some(rects) = hud::hero_rects(game, &slots) else {
            return vec![];
        };
        self.rows
            .iter()
            .zip(rects)
            .map(|(row, rect)| (rect, self.marker(row)))
            .collect()
    }
}
