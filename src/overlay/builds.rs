//! Build browsing inside the bounded HUD. Only the star accepts mouse clicks.
use super::*;
use crate::{compositions::Build, meta_ui, planner::State, windows::ClientBounds};
use egui::{Sense, Ui, vec2};

mod live;

fn is_core(build: Option<&Build>, card: &RecruitCard, name: &str) -> bool {
    !card.spell && build.is_some_and(|b| b.has_core(card.card_id.as_deref(), name))
}

fn finishing_cards(
    s: &RecruitSnapshot,
    b: &Build,
    db: &crate::hero_stats::Aliases,
    races: &std::collections::BTreeMap<String, bool>,
) -> Vec<String> {
    let mut cards = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for key in b.core.iter().chain(&b.synergy) {
        let Some(id) = b.id(key).filter(|&id| seen.insert(id)) else {
            continue;
        };
        let Some(item) = db.pool.iter().find(|m| m.id == id) else {
            continue;
        };
        if !crate::tavern::available(item, Some(races)) {
            continue;
        }
        let state = meta_ui::guide_state(s, |c| {
            !c.spell
                && c.card_id.as_deref().is_some_and(|card| {
                    item.golden.as_deref() == Some(card) || b.matches_card(key, Some(card), "")
                })
        });
        let slot = match state {
            State::Shop(slot) => Some(slot),
            State::Missing => None,
            _ => continue,
        };
        let Some(tier) = db.faces.get(id).map(|f| f.tier).filter(|t| *t > 0) else {
            continue;
        };
        let later = s.tier.is_some_and(|t| i32::from(tier) > t);
        let rank = (
            slot.is_none(),
            later,
            !b.core.contains(key),
            if later { tier } else { 0 },
        );
        cards.push((rank, id, slot, tier, key));
    }
    cards.sort_by_key(|c| c.0);
    cards
        .into_iter()
        .take(2)
        .map(|(_, id, slot, tier, key)| {
            let name = db.localized_name(id).unwrap_or(key);
            if let Some(slot) = slot {
                tf!("Лавка №{slot} · {name}", "Shop #{slot} · {name}")
            } else {
                tf!("Ищи · Т{tier} {name}", "Look for · T{tier} {name}")
            }
        })
        .collect()
}

#[derive(Default)]
pub(super) struct BuildUi {
    cursor: Option<Pos2>,
    pub(super) interactive: bool,
    tab: Tab,
    detail: Option<(String, Option<usize>)>,
}

impl BuildUi {
    pub(super) fn begin(
        &mut self,
        bounds: Option<ClientBounds>,
        cursor: Option<[i32; 2]>,
        dpi: f32,
        tab: Tab,
    ) {
        self.interactive = false;
        self.cursor = bounds.zip(cursor).and_then(|(b, [x, y])| {
            let [left, top] = b.origin();
            let [w, h] = b.size();
            let (x, y) = (x - left, y - top);
            ((0..w).contains(&x) && (0..h).contains(&y))
                .then(|| Pos2::new(x as f32 / dpi, y as f32 / dpi))
        });
        if self.tab != tab || self.cursor.is_none() {
            self.detail = None;
        }
        self.tab = tab;
    }

    pub(super) fn over(&self, rect: Rect) -> bool {
        self.cursor.is_some_and(|p| rect.contains(p))
    }
}

pub(super) fn row_height(font: f32) -> f32 {
    44. + (font * 4.).clamp(48., 64.) + 6.
}

fn portrait_size(width: f32, count: usize, font: f32) -> f32 {
    ((width + 3.) / count.max(1) as f32 - 3.)
        .min((font * 4.).clamp(48., 64.))
        .max(1.)
}

pub(super) fn text(
    ui: &Ui,
    rect: Rect,
    value: &str,
    font: egui::FontId,
    color: Color32,
    lines: usize,
) {
    let mut job =
        egui::text::LayoutJob::simple(value.to_owned(), font, color, rect.width().max(1.));
    job.wrap.max_rows = lines;
    let galley = ui.painter().layout_job(job);
    ui.painter()
        .with_clip_rect(rect.intersect(ui.clip_rect()))
        .galley(
            rect.left_center() - vec2(0., galley.size().y / 2.),
            galley,
            color,
        );
}

struct BuildRow<'a> {
    build: &'a Build,
    art: &'a crate::art::Art,
    pinned: bool,
    suggested: bool,
    states: Vec<State>,
}

#[cfg(test)]
pub(super) fn sample_footer(ui: &mut Ui, build: &Build, art: &crate::art::Art, count: usize) {
    BuildRow {
        build,
        art,
        pinned: true,
        suggested: false,
        states: vec![],
    }
    .match_footer(ui, &mut BuildUi::default(), count);
}

impl BuildRow<'_> {
    fn match_footer(&self, ui: &mut Ui, input: &mut BuildUi, board: usize) -> bool {
        let size = egui::TextStyle::Body
            .resolve(ui.style())
            .size
            .clamp(12., 16.);
        let title = crate::i18n::build(&self.build.title);
        let (title, color) = if self.pinned {
            (title, GOLD)
        } else {
            (tf!("Совет · {title}", "Suggested · {title}"), GREEN)
        };
        let count = ui.painter().layout_no_wrap(
            tf!("Стол {board}/7", "Board {board}/7"),
            hud::semibold(size * 0.9),
            MUTED,
        );
        let width = ui.available_width();
        let available = (width - 40.).max(1.);
        let layout = |w: f32| {
            ui.painter()
                .layout(title.clone(), hud::semibold(size * 0.93), color, w)
        };
        let mut name = layout((available - count.size().x - 6.).max(1.));
        let stacked = name.rows.len() > 2;
        if stacked {
            name = layout(available);
        }
        let height = name.size().y.max(40.);
        let (r, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let star = Rect::from_center_size(r.left_center() + vec2(20., 0.), Vec2::splat(40.));
        ui.painter().galley(
            star.right_center() - vec2(0., name.size().y / 2.),
            name,
            color,
        );
        if stacked {
            hud::small(ui, tf!("На столе {board} из 7", "Board {board}/7"));
        } else {
            ui.painter().galley(
                r.right_center() - vec2(count.size().x, count.size().y / 2.),
                count,
                MUTED,
            );
        }
        self.star(ui, input, star)
    }

    fn star(&self, ui: &mut Ui, input: &mut BuildUi, star: Rect) -> bool {
        let hot = input.over(star);
        input.interactive |= hot;
        let response = ui
            .interact(
                star,
                ui.id().with(("pin-build", &self.build.title)),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if hot {
            ui.painter()
                .rect_filled(star.shrink(1.), 6, hud::tint(hud::SURFACE, GOLD, 20));
        }
        meta_ui::draw_star(ui, star.center(), self.pinned, hot);
        hot && response.clicked()
    }

    fn draw(&self, ui: &mut Ui, input: &mut BuildUi) -> bool {
        let b = self.build;
        let font = egui::TextStyle::Body.resolve(ui.style()).size;
        let w = ui.available_width();
        let side = portrait_size(w, b.core.len(), font);
        let (r, _) = ui.allocate_exact_size(vec2(w, 44. + side), Sense::hover());
        let star = Rect::from_min_size(r.right_top() - vec2(40., 0.), vec2(40., 40.));
        let accent = if self.pinned {
            GOLD
        } else if self.suggested {
            GREEN
        } else {
            TEXT
        };
        let p = ui.painter();
        if self.suggested || self.pinned || input.over(r) {
            p.rect_filled(r, 7, hud::tint(hud::SURFACE, accent, 9));
        }
        let badge = Rect::from_center_size(r.min + vec2(12., 20.), Vec2::splat(23.));
        hud::tier_badge(ui, badge, b.tier.as_deref());
        text(
            ui,
            Rect::from_min_max(r.min + vec2(27., 0.), star.left_bottom()),
            &crate::i18n::build(&b.title),
            hud::semibold(font.clamp(13., 15.)),
            accent,
            2,
        );
        let mut hovered = None;
        for (i, key) in b.core.iter().enumerate() {
            let rect =
                Rect::from_min_size(r.min + vec2(i as f32 * (side + 3.), 42.), Vec2::splat(side));
            let label = crate::i18n::name(key);
            meta_ui::build_portrait(ui, self.art, b.id(key), &label, rect);
            if input.over(rect) {
                hovered = Some(i);
                p.rect_stroke(
                    rect,
                    6,
                    egui::Stroke::new(1.5_f32, TEXT),
                    egui::StrokeKind::Inside,
                );
            }
            meta_ui::status_badge(ui, rect, self.states[i]);
        }
        if input.over(r) {
            input.detail = Some((b.title.clone(), hovered));
        }
        self.star(ui, input, star)
    }

    fn explain(&self, ui: &mut Ui, patch: &str, hovered: Option<usize>) {
        let b = self.build;
        ui.separator();
        if let Some(i) = hovered.filter(|&i| i < b.core.len()) {
            let key = &b.core[i];
            let id = b.id(key);
            let face = self.art.display(id);
            let label = crate::i18n::name(key);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 76.), Sense::hover());
            let portrait = Rect::from_min_size(r.min, Vec2::splat(74.));
            meta_ui::portrait(ui, self.art, id, &label, portrait);
            let info = r.with_min_x(portrait.right() + 6.);
            text(
                ui,
                info.with_max_y(info.bottom() - 20.),
                &label,
                hud::semibold(14.),
                TEXT,
                3,
            );
            meta_ui::clipped(
                ui,
                info.with_min_y(info.bottom() - 20.),
                &self.states[i].label(),
                13.,
                GOLD,
            );
            if let Some(face) = face {
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 68.), Sense::hover());
                text(ui, r, &face.text, egui::FontId::proportional(14.), TEXT, 4);
            }
        } else {
            if let Some(plan) = b.guide.as_ref().and_then(|g| g.plan.as_ref()) {
                ui.label(
                    egui::RichText::new(tr!("Когда переходить", "When to commit"))
                        .size(13.)
                        .color(GOLD),
                );
                ui.label(egui::RichText::new(&plan.steps()[0]).size(14.).color(TEXT));
            }
            if let Some(tip) = meta_ui::strategy(b, patch) {
                ui.label(egui::RichText::new(tip).size(14.).color(GREEN));
            }
            for (key, state) in b.core.iter().zip(&self.states) {
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 17.), Sense::hover());
                let split = r.right() - 72.;
                meta_ui::clipped(
                    ui,
                    r.with_max_x(split - 3.),
                    &crate::i18n::name(key),
                    14.,
                    TEXT,
                );
                meta_ui::clipped(
                    ui,
                    r.with_min_x(split),
                    &state.label(),
                    13.,
                    if matches!(state, State::Shop(_)) {
                        GOLD
                    } else {
                        hud::MUTED
                    },
                );
            }
        }
    }
}

impl Overlay {
    pub(super) fn waiting_build(&self, ui: &mut Ui, title: &str) {
        ui.colored_label(
            GOLD,
            tf!("Закреплено · {}", "Pinned · {}", crate::i18n::build(title)),
        );
        // No lobby or ownership information yet. Show the chosen core as a reference.
        if let Some(build) = self
            .builds
            .snapshot()
            .and_then(|s| s.rows.iter().find(|b| b.title == title))
        {
            let names: Vec<_> = build
                .core
                .iter()
                .map(|key| crate::i18n::name(key))
                .collect();
            ui.horizontal_wrapped(|ui| {
                for (key, name) in build.core.iter().zip(&names) {
                    meta_ui::small_portrait(ui, &self.art, build.id(key), name, 42.);
                }
            });
            hud::small(ui, names.join(" · "));
        }
    }

    fn suggested_title(&self) -> Option<&str> {
        if self.hidden()
            || self.pinned_build.title().is_some()
            || !matches!(Phase::current(&self.log.game), Some(Phase::Tavern(_)))
        {
            return None;
        }
        Some(&self.plan.pivot.as_ref()?.title)
    }

    pub(super) fn highlighted_build(&self) -> Option<&Build> {
        let title = self
            .pinned_build
            .title()
            .or_else(|| self.suggested_title())?;
        self.builds
            .snapshot()?
            .rows
            .iter()
            .find(|b| b.title == title && b.allowed(self.log.game.recruit.lobby_races()))
    }

    fn match_name<'a>(&'a self, c: &'a RecruitCard) -> &'a str {
        c.card_id
            .as_deref()
            .and_then(|id| self.stats.card_name(self.log.game.pick.build, id))
            .unwrap_or_else(|| self.log.game.recruit.card_name(c))
    }

    pub(super) fn core_card(&self, build: Option<&Build>, card: &RecruitCard) -> bool {
        is_core(build, card, self.match_name(card))
    }

    fn build_tavern(&self) -> Option<&RecruitSnapshot> {
        match self.log.game.hud_view() {
            Some(RecruitView::Tavern(s))
                if self.usable()
                    && self.log.game.recruit.spatial_shop_ready()
                    && !self.hidden()
                    && matches!(Phase::current(&self.log.game), Some(Phase::Tavern(_))) =>
            {
                Some(s)
            }
            _ => None,
        }
    }

    pub(super) fn fit_build_pages(&mut self, height: f32, font: f32) {
        self.hud.fit(height, font);
        let live = self.build_tavern().is_some();
        let guide = live && self.plan.pinned.is_some();
        if self.hud.guide_page != guide {
            self.hud.meta_page = 0;
            self.hud.guide_page = guide;
        }
        if live {
            self.hud.rows_per_page = Some(live::capacity(height, font));
        }
    }

    fn build_row<'a>(&'a self, b: &'a Build) -> BuildRow<'a> {
        let tavern = self.build_tavern();
        let states = b
            .core
            .iter()
            .map(|key| {
                let Some(s) = tavern else {
                    return State::Missing;
                };
                meta_ui::guide_state(s, |c| {
                    b.matches_card(key, c.card_id.as_deref(), self.match_name(c))
                })
            })
            .collect();
        BuildRow {
            build: b,
            art: &self.art,
            pinned: self.pinned_build.title() == Some(&b.title),
            suggested: self.suggested_title() == Some(&b.title),
            states,
        }
    }

    pub(super) fn hud_match_footer(&mut self, ui: &mut Ui) {
        if self.minimal() {
            return;
        }
        let mut input = std::mem::take(&mut self.build_ui);
        let clicked = self.draw_match_footer(ui, &mut input);
        self.build_ui = input;
        self.toggle_build(ui, clicked);
    }
    fn draw_match_footer(&self, ui: &mut Ui, input: &mut BuildUi) -> Option<String> {
        let s = self.build_tavern()?;
        let board = s.board.len();
        let enabled = if self.pinned_build.title().is_some() {
            self.settings.widgets.build_enabled()
        } else {
            self.settings.widgets.direction_enabled()
        };
        if let Some(b) = self.highlighted_build().filter(|_| enabled) {
            let clicked = self.build_row(b).match_footer(ui, input, board);
            if board >= 4
                && let Some(db) = self.art.catalogue.as_deref()
            {
                for line in finishing_cards(s, b, db, self.log.game.recruit.lobby_races()) {
                    ui.add(egui::Label::new(egui::RichText::new(line).small().color(MUTED)).wrap());
                }
            }
            clicked.then(|| b.title.clone())
        } else if enabled
            && self.pinned_build.title().is_none()
            && let Some(line) = self.plan.focus.development()
        {
            ui.add(egui::Label::new(egui::RichText::new(line).color(GREEN)).wrap());
            None
        } else {
            hud::small(ui, tf!("На столе {board} из 7", "Board {board}/7"));
            None
        }
    }
    pub(super) fn hud_meta(&mut self, ui: &mut Ui) {
        let mut input = std::mem::take(&mut self.build_ui);
        let clicked = self.build_list(ui, &mut input);
        self.build_ui = input;
        self.toggle_build(ui, clicked);
    }
    fn toggle_build(&mut self, ui: &Ui, clicked: Option<String>) {
        if let Some(title) = clicked {
            let active = self.usable()
                && (self.log.game.pick.visible() || self.log.game.hud_view().is_some());
            self.pinned_build
                .toggle(title, active.then_some(self.log.game.id));
            self.hud.meta_page = 0;
            self.build_ui.detail = None;
            ui.ctx().request_repaint();
        }
    }

    fn build_list(&self, ui: &mut Ui, input: &mut BuildUi) -> Option<String> {
        let Some(snapshot) = self.builds.snapshot() else {
            ui.label(self.builds.status());
            return None;
        };
        let suggested = self.suggested_title();
        let rows = {
            let hero = self
                .hero_context()
                .filter(|_| self.stats.live_patch() == Some(&snapshot.patch));
            let mut rows = ranked_builds(
                &snapshot.rows,
                self.usable().then_some(self.log.game.recruit.lobby_races()),
                hero.as_ref(),
            );
            let tavern = self.build_tavern();
            if let Some(s) = tavern {
                // Stable ties retain hero and tier priority from ranked_builds.
                rows.sort_by_cached_key(|b| {
                    std::cmp::Reverse(crate::planner::build_fit(s, b, |c| self.match_name(c)))
                });
            }
            // A suggested switch is the first option after the pinned guide.
            if self.hud.guide_page
                && let Some(next) = &self.plan.pivot
                && let Some(i) = rows.iter().position(|b| b.title == next.title)
            {
                rows[..=i].rotate_right(1);
            }
            let first = self.pinned_build.title().or(suggested);
            if let Some(i) = rows.iter().position(|b| Some(b.title.as_str()) == first) {
                rows[..=i].rotate_right(1);
            }
            let pages = self.hud.page_count(rows.len());
            let page = self.hud.meta_page.min(pages - 1);
            if pages > 1 && tavern.is_none() {
                hud::line(ui, format!("{}/{}    [2] →", page + 1, pages), TEXT);
            }
            if !self.usable()
                || self
                    .log
                    .game
                    .recruit
                    .lobby_races()
                    .values()
                    .filter(|&&v| v)
                    .count()
                    != 5
            {
                hud::small(ui, tr!("Лобби уточняется", "Checking lobby"));
            }
            if rows.is_empty() {
                hud::small(
                    ui,
                    tr!("Для этого лобби сборок нет", "No builds for this lobby"),
                );
            }
            let visible = &rows[self.hud.build_range(rows.len())];
            if let Some(s) = tavern
                && !visible.is_empty()
            {
                let cards = visible
                    .iter()
                    .map(|b| self.build_row(b))
                    .collect::<Vec<_>>();
                let pivot = rows
                    .get(1)
                    .filter(|b| {
                        cards[0].pinned
                            && self.plan.pivot.as_ref().is_some_and(|p| p.title == b.title)
                    })
                    .map(|b| self.build_row(b));
                return live::Page {
                    cards: &cards,
                    shop: &s.shop,
                    progress: self.plan.pinned.as_ref(),
                    pivot,
                    patch: &snapshot.patch.patch_version,
                    page,
                    pages,
                    height: self.hud.build_height,
                }
                .show(ui, input);
            }
            visible.to_vec()
        };
        let mut clicked = None;
        let mut detail = None;
        for b in rows {
            let row = self.build_row(b);
            if row.suggested {
                let label = ui.colored_label(GREEN, tr!("Совет", "Suggested"));
                if input.over(label.rect) {
                    input.detail = Some((b.title.clone(), None));
                }
            }
            if row.draw(ui, input) {
                clicked = Some(b.title.clone());
            }
            if input
                .detail
                .as_ref()
                .is_some_and(|(title, _)| title == &b.title)
            {
                detail = Some(row);
            }
        }
        if let Some(row) = detail {
            if input.interactive {
                hud::line(
                    ui,
                    if row.pinned {
                        tr!("Снять закрепление", "Unpin build")
                    } else {
                        tr!("Закрепить сборку", "Pin build")
                    },
                    GOLD,
                );
            }
            row.explain(
                ui,
                &snapshot.patch.patch_version,
                input.detail.as_ref().and_then(|(_, i)| *i),
            );
        } else {
            hud::small(ui, tr!("★ Закрепить", "★ Pin"));
        }
        clicked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finishing_cards_prefer_shop_slots_and_skip_owned_and_unavailable_minions() {
        let mut b = sample();
        b.core = vec!["Admiral".into(), "Captain".into(), "Corsair".into()];
        b.synergy = vec!["Blade".into(), "Admiral".into()];
        let mut db: crate::hero_stats::Aliases =
            serde_json::from_str(r#"{"names":{},"skins":{}}"#).unwrap();
        for (key, tier) in [("Admiral", 6), ("Captain", 6), ("Corsair", 5), ("Blade", 4)] {
            b.card_ids.insert(key.into(), key.into());
            db.pool.push(crate::hero_stats::PoolMinion {
                id: key.into(),
                golden: Some(format!("gold-{key}")),
                races: vec![if key == "Captain" { "UNDEAD" } else { "PIRATE" }.into()],
            });
            db.faces.insert(
                key.into(),
                crate::hero_stats::CardFace {
                    tier,
                    name: key.into(),
                    tribe: String::new(),
                    text: String::new(),
                    stats: None,
                    price: None,
                    health_price: false,
                },
            );
        }
        let card = |id: &str| RecruitCard {
            card_id: Some(id.into()),
            slot: 3,
            ..Default::default()
        };
        let mut s = RecruitSnapshot {
            turn: 7,
            tier: Some(4),
            gold: Some(0),
            effective_health: Some(20),
            upgrade: None,
            roll_cost: None,
            hero_power: None,
            board: vec![],
            shop: vec![],
            excavation_ready: false,
            hand_triples: vec![],
            actions: Default::default(),
        };
        let races = [("UNDEAD".into(), false)].into();
        assert_eq!(
            finishing_cards(&s, &b, &db, &races),
            ["Ищи · Т4 Blade", "Ищи · Т5 Corsair"]
        );
        s.tier = Some(6);
        s.shop.push(card("Blade"));
        assert_eq!(
            finishing_cards(&s, &b, &db, &races),
            ["Лавка №3 · Blade", "Ищи · Т6 Admiral"]
        );
        s.board.push(card("gold-Blade"));
        s.actions.hand_minions.push(card("Corsair"));
        assert_eq!(finishing_cards(&s, &b, &db, &races), ["Ищи · Т6 Admiral"]);
        s.board.push(card("Admiral_G"));
        assert!(finishing_cards(&s, &b, &db, &races).is_empty());
    }

    #[test]
    fn match_footer_keeps_long_build_names_and_board_count_inside_the_panel() {
        let mut build = sample();
        build.title = "Dragonstorm Lords".into();
        let art = crate::art::Art::new(None);
        let row = BuildRow {
            build: &build,
            art: &art,
            pinned: true,
            suggested: false,
            states: vec![],
        };
        for width in [148., 195., 310.] {
            let ctx = egui::Context::default();
            hud::install(&ctx);
            let frame = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(width);
                            hud::style(ui, &Default::default(), 1.);
                            row.match_footer(ui, &mut BuildUi::default(), 6);
                        });
                    });
            });
            let mut found = (false, false);
            for shape in frame.shapes {
                if let egui::Shape::Text(t) = shape.shape {
                    assert!(
                        t.pos.x + t.galley.size().x <= width + 1.,
                        "{width} {}",
                        t.galley.text()
                    );
                    assert!(!t.galley.elided);
                    found.0 |= t.galley.text() == crate::i18n::build(&build.title);
                    found.1 |= matches!(t.galley.text(), "На столе 6 из 7" | "Стол 6/7");
                }
            }
            assert_eq!(found, (true, true));
        }
    }

    #[test]
    #[ignore = "renders the quick advice panel using a locally cached portrait"]
    fn export_match_advice() {
        use crate::i18n::{self, Language};
        let dir = std::path::PathBuf::from(std::env::var_os("HS_BG_TEST_PORTRAITS").unwrap());
        for language in [Language::Russian, Language::English] {
            i18n::set(language);
            let ctx = egui::Context::default();
            hud::install(&ctx);
            let mut art = crate::art::Art::new(Some(dir.clone()));
            let card = super::super::brief::sample_purchase();
            let id = card.card_id.as_deref().unwrap();
            assert!(dir.join(format!("card-{id}.jpg")).is_file());
            art.texture(id);
            for _ in 0..200 {
                art.poll(&ctx);
                if art.texture(id).is_some() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(art.texture(id).is_some());
            let mut b = sample();
            b.title = "Dragonstorm Lords".into();
            let row = BuildRow {
                build: &b,
                art: &art,
                pinned: true,
                suggested: false,
                states: vec![],
            };
            crate::native_markers::preview::match_image(
                &ctx,
                &|ui| {
                    hud::match_header(ui, 9, Some(5), Some(4));
                    card.show_brief(ui, &art);
                    row.match_footer(ui, &mut BuildUi::default(), 6);
                },
                &format!("target/match-advice-{}.jpg", tr!("ru", "en")),
            );
        }
    }

    pub(super) fn sample() -> Build {
        Build {
            title: "Mechs - Divine Shield".into(),
            guide: None,
            description: Some("Play spells to buff Divine Shields".into()),
            tier: Some("B".into()),
            race: Some("MECHANICAL"),
            difficulty: None,
            card_ids: Default::default(),
            core: (1..=5).map(|i| format!("Card {i}")).collect(),
            synergy: vec![],
            commit: vec![],
        }
    }

    #[test]
    fn unpinned_core_matches_all_shop_copies_but_not_spells_or_unrelated_ids() {
        let mut b = sample();
        b.card_ids.insert("Card 5".into(), "BG37_178".into());
        let mut c = RecruitCard {
            card_id: Some("BG37_178_G".into()),
            ..Default::default()
        };
        assert!(is_core(Some(&b), &c, "Другое имя"));
        assert!(!is_core(None, &c, "Card 5"));
        c.spell = true;
        assert!(!is_core(Some(&b), &c, "Card 5"));
        c.spell = false;
        c.card_id = Some("UNRELATED".into());
        assert!(!is_core(Some(&b), &c, "Card 5"));
        assert!(is_core(Some(&b), &c, "Card 2"));
    }

    #[test]
    fn all_five_portraits_fit_and_only_the_star_takes_clicks() {
        let ctx = egui::Context::default();
        hud::install(&ctx);
        let build = sample();
        assert!(meta_ui::strategy(&build, "").unwrap().contains("щитом"));
        let art = crate::art::Art::new(None);
        let row = BuildRow {
            art: &art,
            build: &build,
            pinned: false,
            suggested: true,
            states: vec![
                State::Board,
                State::Hand,
                State::Shop(3),
                State::Missing,
                State::Missing,
            ],
        };
        let w = 210.;
        assert!(portrait_size(w, 4, 12.) >= 48.);
        assert!(portrait_size(w, 5, 12.) >= 39.);
        let frame = |pos: Pos2, press: Option<bool>| {
            let mut events = vec![egui::Event::PointerMoved(pos)];
            if let Some(pressed) = press {
                events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                });
            }
            let mut input = BuildUi {
                cursor: Some(pos),
                ..Default::default()
            };
            let mut clicked = false;
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| {
                            let rect = ui
                                .vertical(|ui| {
                                    ui.set_width(w);
                                    hud::style(ui, &Settings::default(), 0.8);
                                    clicked = row.draw(ui, &mut input);
                                    row.explain(ui, "", input.detail.as_ref().and_then(|d| d.1));
                                })
                                .response
                                .rect;
                            assert!(rect.width() <= w + 1., "{rect:?}");
                            assert!(rect.height() < 275., "{rect:?}");
                        });
                },
            );
            (input.interactive, clicked, input.detail.and_then(|d| d.1))
        };
        let card = Pos2::new(190., 62.);
        assert_eq!(frame(card, None), (false, false, Some(4)));
        assert_eq!(frame(card, Some(true)), (false, false, Some(4)));
        assert_eq!(frame(card, Some(false)), (false, false, Some(4)));
        let star = Pos2::new(174., 20.);
        assert_eq!(frame(star, None), (true, false, None));
        assert_eq!(frame(star, Some(true)), (true, false, None));
        assert_eq!(frame(star, Some(false)), (true, true, None));
    }
}
