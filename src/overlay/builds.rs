//! Build browsing inside the bounded HUD. Only the star accepts mouse clicks.
use super::*;
use crate::{compositions::Build, meta_ui, planner::State, windows::ClientBounds};
use egui::{Sense, Ui, vec2};

fn is_core(build: Option<&Build>, card: &RecruitCard, name: &str) -> bool {
    !card.spell && build.is_some_and(|b| b.has_core(card.card_id.as_deref(), name))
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

fn text(ui: &Ui, rect: Rect, value: &str, font: egui::FontId, color: Color32, lines: usize) {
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

impl BuildRow<'_> {
    fn draw(&self, ui: &mut Ui, input: &mut BuildUi) -> bool {
        let b = self.build;
        let font = egui::TextStyle::Body.resolve(ui.style()).size;
        let w = ui.available_width();
        let side = portrait_size(w, b.core.len(), font);
        let (r, _) = ui.allocate_exact_size(vec2(w, 44. + side), Sense::hover());
        let star = Rect::from_min_size(r.right_top() - vec2(40., 0.), vec2(40., 40.));
        let hot = input.over(star);
        input.interactive |= hot;
        let response = ui
            .interact(star, ui.id().with(("pin-build", &b.title)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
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
        if hot {
            p.rect_filled(star.shrink(1.), 6, hud::tint(hud::SURFACE, GOLD, 20));
        }
        meta_ui::draw_star(ui, star.center(), self.pinned, hot);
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
            let (tag, color) = match self.states[i] {
                State::Shop(slot) => (format!("№{slot}"), GOLD),
                State::Board => (String::new(), GREEN),
                State::Hand => (tr!("Р", "H").to_owned(), BLUE),
                _ => continue,
            };
            let band = Rect::from_min_size(rect.right_bottom() - vec2(24., 15.), vec2(24., 15.));
            p.rect_filled(band, 4, color);
            if self.states[i] == State::Board {
                let c = band.center();
                p.add(egui::Shape::line(
                    vec![c + vec2(-5., 0.), c + vec2(-1.5, 3.5), c + vec2(5., -3.5)],
                    egui::Stroke::new(2.2_f32, hud::BACKGROUND),
                ));
                continue;
            }
            p.text(
                band.center(),
                egui::Align2::CENTER_CENTER,
                tag,
                hud::semibold(11.),
                hud::BACKGROUND,
            );
        }
        if input.over(r) {
            input.detail = Some((b.title.clone(), hovered));
        }
        hot && response.clicked()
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

    fn build_row<'a>(&'a self, b: &'a Build) -> BuildRow<'a> {
        let tavern = match self.log.game.hud_view() {
            Some(RecruitView::Tavern(s))
                if self.usable()
                    && !self.hidden()
                    && matches!(Phase::current(&self.log.game), Some(Phase::Tavern(_))) =>
            {
                Some(s)
            }
            _ => None,
        };
        let states = b
            .core
            .iter()
            .map(|key| {
                let Some(s) = tavern else {
                    return State::Missing;
                };
                let matches = |c: &RecruitCard| {
                    !c.spell && b.matches_card(key, c.card_id.as_deref(), self.match_name(c))
                };
                if s.board.iter().any(matches) {
                    State::Board
                } else if s.actions.hand_minions.iter().any(matches) {
                    State::Hand
                } else if let Some(c) = s.shop.iter().find(|c| matches(c)) {
                    State::Shop(c.slot)
                } else {
                    State::Missing
                }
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

    pub(super) fn hud_recommendation(&mut self, ui: &mut Ui) {
        if self.minimal()
            || !self.settings.widgets.direction_enabled()
            || self.suggested_title().is_none()
        {
            return;
        }
        self.draw_builds(ui, false);
    }
    pub(super) fn hud_meta(&mut self, ui: &mut Ui) {
        self.draw_builds(ui, true);
    }
    fn draw_builds(&mut self, ui: &mut Ui, meta: bool) {
        let mut input = std::mem::take(&mut self.build_ui);
        let clicked = self.build_list(ui, meta, &mut input);
        self.build_ui = input;
        if let Some(title) = clicked {
            let active = self.usable()
                && (self.log.game.pick.visible() || self.log.game.hud_view().is_some());
            self.pinned_build
                .toggle(title, active.then_some(self.log.game.id));
            self.build_ui.detail = None;
            ui.ctx().request_repaint();
        }
    }

    fn build_list(&self, ui: &mut Ui, meta: bool, input: &mut BuildUi) -> Option<String> {
        let Some(snapshot) = self.builds.snapshot() else {
            ui.label(self.builds.status());
            return None;
        };
        let suggested = self.suggested_title();
        let rows = if meta {
            let hero = self
                .hero_context()
                .filter(|_| self.stats.live_patch() == Some(&snapshot.patch));
            let mut rows = ranked_builds(
                &snapshot.rows,
                self.usable().then_some(self.log.game.recruit.lobby_races()),
                hero.as_ref(),
            );
            let first = self.pinned_build.title().or(suggested);
            if let Some(i) = rows.iter().position(|b| Some(b.title.as_str()) == first) {
                rows[..=i].rotate_right(1);
            }
            let pages = self.hud.page_count(rows.len());
            let page = self.hud.meta_page.min(pages - 1);
            if pages > 1 {
                hud::line(ui, format!("{}/{}    [2] →", page + 1, pages), TEXT);
            }
            if self.builds.failure().is_some() {
                hud::small(ui, tr!("Сохранённые данные", "Saved data"));
            } else if !self.usable()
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
            rows.into_iter()
                .skip(page * self.hud.page_size())
                .take(self.hud.page_size())
                .collect::<Vec<_>>()
        } else {
            vec![self.highlighted_build()?]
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
        } else if meta {
            hud::small(ui, tr!("★ Закрепить", "★ Pin"));
        }
        clicked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Build {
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
