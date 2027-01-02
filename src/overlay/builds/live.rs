//! Live comparisons and the pinned checklist share the same cards and click targets.
use super::*;
use crate::planner::Progress;

pub(super) fn capacity(height: f32, font: f32) -> usize {
    let size = font.clamp(13., 16.);
    ((height - 14. * size) / (10. * size)).floor().clamp(1., 3.) as usize
}

pub(super) struct Page<'a> {
    pub cards: &'a [BuildRow<'a>],
    pub shop: &'a [RecruitCard],
    pub progress: Option<&'a Progress>,
    pub pivot: Option<BuildRow<'a>>,
    pub patch: &'a str,
    pub page: usize,
    pub pages: usize,
    pub height: f32,
}

fn band(ui: &mut Ui, h: f32) -> Rect {
    ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover())
        .0
}

fn line(ui: &mut Ui, value: &str, size: f32, color: Color32, lines: usize) {
    let r = band(ui, size * 1.38 * lines as f32);
    text(ui, r, value, egui::FontId::proportional(size), color, lines);
}

fn count(row: &BuildRow<'_>, state: State) -> usize {
    row.states.iter().filter(|&&s| s == state).count()
}

fn summary(row: &BuildRow<'_>) -> String {
    let total = row.states.len();
    if total == 0 {
        return tr!("Нет данных об основе", "Core unavailable").into();
    }
    let board = count(row, State::Board);
    let hand = count(row, State::Hand);
    let owned = board + hand;
    tf!(
        "Есть {owned} из {total}  ·  {board} на столе  ·  {hand} в руке",
        "Own {owned}/{total}  ·  {board} on board  ·  {hand} in hand"
    )
}

fn offers<'a>(row: &'a BuildRow<'_>) -> impl Iterator<Item = (u32, &'a str)> {
    row.states
        .iter()
        .zip(&row.build.core)
        .filter_map(|(state, key)| match *state {
            State::Shop(slot) if slot > 0 => Some((slot, key.as_str())),
            _ => None,
        })
}

fn shared_offer(rows: &[BuildRow<'_>]) -> Option<u32> {
    if rows.len() < 2 {
        return None;
    }
    rows.iter()
        .flat_map(offers)
        .map(|(slot, _)| slot)
        .map(|slot| {
            (
                rows.iter()
                    .filter(|r| r.states.contains(&State::Shop(slot)))
                    .count(),
                slot,
            )
        })
        .filter(|(n, _)| *n >= 2)
        .max_by_key(|&(n, slot)| (n, std::cmp::Reverse(slot)))
        .map(|(_, slot)| slot)
}

fn offer_label(shop: &[RecruitCard], slot: u32, key: &str) -> String {
    let name = crate::i18n::name(key);
    let mut label = tf!("№{slot} · {name}", "#{slot} · {name}");
    if let Some(c) = shop.iter().find(|c| c.slot == slot) {
        if let Some(hp) = c.health_cost {
            label.push_str(&tf!(" · {hp} ОЗ", " · {hp} HP"));
        } else if let Some(g) = c.buy_cost.or(c.short_cost).filter(|&g| g >= 0) {
            label.push_str(&tf!(" · {g} зол.", " · {g} gold"));
        }
    }
    label
}

fn cue(row: &BuildRow<'_>, common: Option<u32>, shop: &[RecruitCard]) -> (String, Color32) {
    if let Some((slot, key)) = offers(row).find(|(slot, _)| Some(*slot) != common) {
        let card = offer_label(shop, slot, key);
        return (tf!("Лавка {card}", "Shop {card}"), GOLD);
    }
    let find = |state| {
        row.states
            .iter()
            .position(|&s| s == state)
            .map(|i| crate::i18n::name(&row.build.core[i]))
    };
    if let Some(key) = find(State::Missing) {
        (tf!("Ищем · {key}", "Missing · {key}"), MUTED)
    } else if let Some(key) = find(State::Hand) {
        (tf!("В руке · {key}", "In hand · {key}"), BLUE)
    } else if common.is_some_and(|slot| row.states.contains(&State::Shop(slot))) {
        (
            tr!("Не хватает одной карты из лавки", "One shop card away").into(),
            GOLD,
        )
    } else if !row.states.is_empty() {
        (tr!("Основа на столе", "Core on board").into(), GREEN)
    } else {
        (String::new(), MUTED)
    }
}

impl BuildRow<'_> {
    fn live_header(&self, ui: &mut Ui, input: &mut BuildUi, size: f32, accent: Color32) -> bool {
        let r = band(ui, size * 3.9);
        let star = Rect::from_min_size(r.right_top() - vec2(40., 0.), Vec2::splat(40.));
        let title = crate::i18n::build(&self.build.title);
        let tag = if self.pinned {
            tr!("Закреплено", "Pinned")
        } else if self.suggested {
            tr!("Совет для твоего стола", "Suggested for your board")
        } else {
            tr!("Вариант сборки", "Build option")
        };
        let top = r.with_max_y(r.top() + size * 1.25).with_max_x(star.left());
        text(
            ui,
            top.with_max_x(top.right() - 24.),
            tag,
            hud::semibold(size * 0.85),
            accent,
            1,
        );
        if self.build.tier.is_some() {
            hud::tier_badge(
                ui,
                Rect::from_center_size(top.right_center() - vec2(11., 0.), Vec2::splat(20.)),
                self.build.tier.as_deref(),
            );
        }
        let area = r.with_min_y(top.bottom()).with_max_x(star.left());
        text(ui, area, &title, hud::semibold(size), TEXT, 2);
        if input.over(area) {
            input.detail = Some((self.build.title.clone(), None));
        }
        line(ui, &summary(self), size * 0.91, accent, 1);
        self.star(ui, input, star)
    }

    fn icons(&self, ui: &mut Ui, input: &mut BuildUi, size: f32) {
        if self.states.is_empty() {
            return;
        }
        let side = portrait_size(ui.available_width(), self.states.len(), size).min(size * 2.35);
        let strip = band(ui, side);
        for (i, key) in self.build.core.iter().enumerate() {
            let rect = Rect::from_min_size(
                strip.min + vec2(i as f32 * (side + 3.), 0.),
                Vec2::splat(side),
            );
            meta_ui::build_portrait(
                ui,
                self.art,
                self.build.id(key),
                &crate::i18n::name(key),
                rect,
            );
            meta_ui::status_badge(ui, rect, self.states[i]);
            if input.over(rect) {
                input.detail = Some((self.build.title.clone(), Some(i)));
            }
        }
    }

    fn checklist(&self, ui: &mut Ui, input: &mut BuildUi, size: f32, progress: Option<&Progress>) {
        for (i, (key, state)) in self.build.core.iter().zip(&self.states).enumerate() {
            let r = band(ui, size * 1.93);
            let portrait = Rect::from_min_size(r.min, Vec2::splat(r.height()));
            let label = crate::i18n::name(key);
            meta_ui::portrait(ui, self.art, self.build.id(key), &label, portrait);
            let substitute = progress
                .and_then(|p| p.pieces.get(i))
                .is_some_and(|p| p.state == State::Substitute);
            let state = if substitute && *state == State::Missing {
                State::Substitute
            } else {
                *state
            };
            let color = match state {
                State::Board => GREEN,
                State::Hand => BLUE,
                State::Shop(_) => GOLD,
                State::Substitute => Color32::from_rgb(202, 184, 255),
                State::Missing => MUTED,
            };
            let tag = ui.painter().text(
                r.right_center(),
                egui::Align2::RIGHT_CENTER,
                state.label(),
                hud::semibold(size * 0.83),
                color,
            );
            let area = r
                .with_min_x(portrait.right() + 5.)
                .with_max_x(tag.left() - 4.);
            meta_ui::clipped(ui, area, &label, size * 0.93, TEXT);
            if input.over(r) {
                input.detail = Some((self.build.title.clone(), Some(i)));
            }
        }
    }
}

impl Page<'_> {
    pub(super) fn show(&self, ui: &mut Ui, input: &mut BuildUi) -> Option<String> {
        input.detail = None;
        let size = egui::TextStyle::Body
            .resolve(ui.style())
            .size
            .min((ui.available_width() / 19.).clamp(12., 16.))
            .min((self.height / 36.).max(12.));
        let guide = self.cards.first().filter(|c| c.pinned);
        let common = shared_offer(self.cards);
        let mut clicked = None;
        let top = ui.cursor().top();
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 2.;
            for row in self.cards {
                let accent = if row.pinned {
                    GOLD
                } else if row.suggested {
                    GREEN
                } else {
                    BLUE
                };
                let frame = egui::Frame::new()
                    .fill(hud::tint(hud::ornament::INK, accent, 9))
                    .inner_margin(egui::Margin::symmetric(8, 5))
                    .corner_radius(6)
                    .show(ui, |ui| {
                        if row.live_header(ui, input, size, accent) {
                            clicked = Some(row.build.title.clone());
                        }
                        if !row.pinned {
                            row.icons(ui, input, size);
                            let (hint, color) = cue(row, common, self.shop);
                            line(ui, &hint, size * 0.92, color, 1);
                        }
                    });
                let r = frame.response.rect.shrink2(vec2(0., 4.));
                ui.painter().vline(r.left() + 1., r.y_range(), (2., accent));
                ui.add_space(3.);
            }
            let offer = if let Some(row) = guide {
                offers(row).next()
            } else {
                common.and_then(|slot| self.cards.iter().flat_map(offers).find(|(n, _)| *n == slot))
            };
            if let Some((slot, key)) = offer {
                let heading = if guide.is_some() {
                    tr!("В лавке сейчас", "In the shop")
                } else if self.cards.len() == 2 {
                    tr!("Для обеих сборок", "Fits both builds")
                } else if self
                    .cards
                    .iter()
                    .all(|r| r.states.contains(&State::Shop(slot)))
                {
                    tr!("Для всех трёх сборок", "Fits all three builds")
                } else {
                    tr!("Подходит двум сборкам", "Fits two builds")
                };
                ui.label(
                    egui::RichText::new(heading)
                        .font(hud::semibold(size * 0.92))
                        .color(GOLD),
                );
                line(ui, &offer_label(self.shop, slot, key), size, TEXT, 1);
            }
            if let Some(row) = guide {
                ui.add_space(2.);
                ui.label(
                    egui::RichText::new(tr!("Основа сборки", "Core cards"))
                        .font(hud::semibold(size * 0.92))
                        .color(GOLD),
                );
                row.checklist(ui, input, size, self.progress);
            }
            let remaining = self.height - (ui.cursor().top() - top) - size * 10.;
            let detail = input.detail.as_ref().and_then(|(title, i)| {
                self.cards
                    .iter()
                    .find(|c| &c.build.title == title)
                    .map(|c| (c, *i))
            });
            if let Some((row, Some(i))) = detail
                && remaining >= 152.
            {
                row.explain(ui, self.patch, Some(i));
            } else if let Some((row, Some(i))) = detail {
                let key = &row.build.core[i];
                let label = crate::i18n::name(key);
                line(
                    ui,
                    &format!("{} · {label}", row.states[i].label()),
                    size * 0.92,
                    GOLD,
                    1,
                );
                if remaining > size * 3.
                    && let Some(face) = row.art.display(row.build.id(key))
                {
                    line(
                        ui,
                        &face.text,
                        size * 0.9,
                        TEXT,
                        ((remaining / size - 1.5) / 1.3).clamp(1., 4.) as usize,
                    );
                }
            } else if let Some(row) = guide.or_else(|| detail.map(|d| d.0))
                && remaining > size * 2.
            {
                self.notes(ui, row, size, remaining);
            } else if remaining > size * 4.
                && let Some(first) = self.cards.iter().find(|r| r.suggested)
            {
                let state = if first.states.contains(&State::Board) {
                    State::Board
                } else {
                    State::Hand
                };
                let found = first
                    .build
                    .core
                    .iter()
                    .zip(&first.states)
                    .filter(|(_, s)| **s == state)
                    .take(2)
                    .map(|(key, _)| crate::i18n::name(key))
                    .collect::<Vec<_>>();
                if !found.is_empty() {
                    let mut reason = format!("{} · {}", state.label(), found.join(", "));
                    let extra = count(first, state) - found.len();
                    if extra > 0 {
                        reason.push_str(&format!(" +{extra}"));
                    }
                    line(ui, &reason, size * 0.9, GREEN, 2);
                }
            }
            ui.add_space(3.);
            let footer = band(ui, size * 1.38);
            let mut end = footer.right();
            if self.pages > 1 {
                let nav = format!("{} / {}    [2] →", self.page + 1, self.pages);
                let r = ui.painter().text(
                    footer.right_center(),
                    egui::Align2::RIGHT_CENTER,
                    nav,
                    hud::semibold(size * 0.88),
                    MUTED,
                );
                end = r.left() - 5.;
            }
            let hint = if guide.is_some() {
                tr!("★ Снять закрепление", "★ Unpin build")
            } else {
                tr!("☆ Закрепить сборку", "☆ Pin build")
            };
            meta_ui::clipped(ui, footer.with_max_x(end), hint, size * 0.88, GOLD);
        });
        clicked
    }

    fn notes(&self, ui: &mut Ui, row: &BuildRow<'_>, size: f32, remaining: f32) {
        let b = row.build;
        let caption = |ui: &mut Ui, s: &str, color| {
            ui.label(
                egui::RichText::new(s)
                    .font(hud::semibold(size * 0.92))
                    .color(color),
            );
        };
        if row.pinned
            && let Some(next) = &self.pivot
        {
            let other = next.build;
            let lost = b
                .core
                .iter()
                .zip(&row.states)
                .filter(|(k, state)| **state == State::Board && !other.has_core(b.id(k), k))
                .map(|(k, _)| crate::i18n::name(k))
                .collect::<Vec<_>>();
            let have = count(next, State::Board) + count(next, State::Hand);
            let total = next.states.len();
            caption(
                ui,
                &tf!(
                    "Возможен переход · есть {have} из {total}",
                    "Consider switching · own {have}/{total}"
                ),
                BLUE,
            );
            line(ui, &crate::i18n::build(&other.title), size, TEXT, 1);
            if let Some((slot, key)) = offers(next).next() {
                line(ui, &offer_label(self.shop, slot, key), size * 0.9, GOLD, 1);
            }
            if !lost.is_empty() {
                line(
                    ui,
                    &tf!(
                        "Вне новой основы · {}",
                        "Outside new core · {}",
                        lost.join(", ")
                    ),
                    size * 0.9,
                    MUTED,
                    if remaining >= size * 7. { 2 } else { 1 },
                );
            }
            return;
        }
        if row.pinned
            && let Some(p) = self.progress
            && let Some(sub) = p.pieces.iter().find(|p| p.state == State::Substitute)
        {
            line(
                ui,
                &tf!(
                    "Замена · {}",
                    "Substitute · {}",
                    crate::i18n::name(&sub.name)
                ),
                size * 0.9,
                BLUE,
                1,
            );
        }
        if let Some(plan) = b.guide.as_ref().and_then(|guide| guide.plan.as_ref()) {
            let steps = plan.steps();
            let have = count(row, State::Board) + count(row, State::Hand);
            let stage = if !row.pinned || have < 2 {
                0
            } else if have == row.states.len() {
                2
            } else {
                1
            };
            let heading = [
                tr!("Когда переходить", "When to commit"),
                tr!("Дальше", "Next steps"),
                tr!("Как усилить стол", "How to improve"),
            ][stage];
            caption(ui, heading, GOLD);
            line(
                ui,
                &steps[stage],
                size * 0.92,
                TEXT,
                if remaining > size * 6. { 3 } else { 2 },
            );
        } else if let Some(tip) = meta_ui::strategy(b, self.patch) {
            caption(ui, tr!("Как играть", "Strategy"), GOLD);
            line(ui, tip, size * 0.92, TEXT, 3);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{self, Language};

    fn row<'a>(b: &'a Build, art: &'a crate::art::Art, pinned: bool) -> BuildRow<'a> {
        let states = b
            .core
            .iter()
            .map(|k| match b.id(k) {
                Some("BG37_011" | "BG37_012") => State::Board,
                Some("BG31_301") => State::Hand,
                Some("BG26_ICC_901") => State::Shop(3),
                _ => State::Missing,
            })
            .collect();
        BuildRow {
            build: b,
            art,
            pinned,
            suggested: !pinned && b.title == "Dragonstorm Lords",
            states,
        }
    }

    #[test]
    fn pinned_page_then_each_other_build_exactly_once() {
        let mut hud = HudPages {
            guide_page: true,
            rows_per_page: Some(2),
            ..Default::default()
        };
        hud.select(Tab::Meta, 6);
        for range in [0..1, 1..3, 3..5, 5..6, 0..1] {
            assert_eq!(hud.build_range(6), range);
            hud.select(Tab::Meta, 6);
        }
        hud.clamp(1);
        assert_eq!(hud.build_range(1), 0..1);
        assert_eq!(hud.build_range(0), 0..0);
        hud.guide_page = false;
        assert_eq!(hud.build_range(6), 0..2);
    }

    #[test]
    fn live_star_pins_from_a_later_page_and_unpins_from_the_guide() {
        let ctx = egui::Context::default();
        hud::install(&ctx);
        let b = super::super::tests::sample();
        let art = crate::art::Art::new(None);
        let mut pin = crate::planner::BuildPin::default();
        let mut hud = HudPages {
            meta_page: 2,
            tab: Tab::Meta,
            ..Default::default()
        };
        for pinned in [false, true] {
            let cards = [row(&b, &art, pinned)];
            let page = Page {
                cards: &cards,
                shop: &[],
                progress: None,
                pivot: None,
                patch: "",
                page: hud.meta_page,
                pages: 4,
                height: 540.,
            };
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
                let mut clicked = None;
                let _ = ctx.run(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default()
                            .frame(egui::Frame::NONE)
                            .show(ctx, |ui| {
                                let r = ui
                                    .vertical(|ui| {
                                        ui.set_width(310.);
                                        hud::style(ui, &Settings::default(), 1.);
                                        clicked = page.show(ui, &mut input);
                                    })
                                    .response
                                    .rect;
                                assert!(r.width() <= 311. && r.height() <= 430., "{r:?}");
                            });
                    },
                );
                (input.interactive, clicked)
            };
            assert_eq!(frame(Pos2::new(20., 90.), None), (false, None));
            let star = Pos2::new(286., 20.);
            assert_eq!(frame(star, None), (true, None));
            assert_eq!(frame(star, Some(true)), (true, None));
            let clicked = frame(star, Some(false)).1.unwrap();
            assert_eq!(clicked, b.title);
            pin.toggle(clicked, Some(7));
            hud.meta_page = 0;
            assert_eq!(pin.title().is_some(), !pinned);
        }
    }

    #[test]
    fn compare_and_pin_counts_exclude_offers_and_substitutes() {
        let mut b = super::super::tests::sample();
        let art = crate::art::Art::new(None);
        b.core[4] = "Shared".into();
        let mut a = row(&b, &art, false);
        a.states = vec![
            State::Board,
            State::Hand,
            State::Substitute,
            State::Missing,
            State::Shop(3),
        ];
        assert!(summary(&a).starts_with("Есть 2 из 5"));
        let mut other = row(&b, &art, false);
        other.states[4] = State::Shop(3);
        let mut rows = [a, other];
        assert_eq!(shared_offer(&rows), Some(3));
        assert!(cue(&rows[0], Some(3), &[]).0.contains("Card 4"));
        rows[1].states[4] = State::Hand;
        assert_eq!(shared_offer(&rows), None);
        let c = RecruitCard {
            slot: 3,
            health_cost: Some(2),
            buy_cost: Some(0),
            ..Default::default()
        };
        assert_eq!(offer_label(&[c], 3, "Shared"), "№3 · Shared · 2 ОЗ");
    }

    #[test]
    #[ignore = "uses a local catalogue and cached portraits to write HUD previews"]
    fn export_live_builds() {
        let root = std::path::PathBuf::from(std::env::var_os("HS_BG_TEST_PORTRAITS").unwrap());
        let mut db: crate::hero_stats::Aliases = serde_json::from_slice(
            &std::fs::read(std::env::var_os("HS_BG_TEST_NAMES").unwrap()).unwrap(),
        )
        .unwrap();
        for (id, label) in [
            ("BG37_011", "Чешуйчатый властитель"),
            ("BG37_012", "Сумеречная путешественница"),
            ("BG31_301", "Искусный инженер"),
            ("BG26_ICC_901", "Чародейка драккари"),
            ("BG32_821", "Кудесник Скверны"),
            ("BG37_318", "Эклектичный музыкант"),
        ] {
            db.ru_names.entry(id.into()).or_insert_with(|| label.into());
        }
        let db = std::sync::Arc::new(db);
        i18n::catalogue(Some(&db));
        let builds = crate::tavern_compass::guides::bundled(&db, "37.2");
        let find = |name| builds.iter().find(|b| b.title == name).unwrap();
        let dragons = find("Dragonstorm Lords");
        let mixed = find("Musician Menagerie");
        let shop = [RecruitCard {
            slot: 3,
            buy_cost: Some(3),
            ..Default::default()
        }];
        for lang in [Language::Russian, Language::English] {
            i18n::set(lang);
            for pinned in [false, true] {
                let ctx = egui::Context::default();
                hud::install(&ctx);
                let mut art = crate::art::Art::new(Some(root.clone()));
                let ids = [dragons, mixed]
                    .into_iter()
                    .flat_map(|b| b.core.iter().filter_map(|k| b.id(k)))
                    .collect::<Vec<_>>();
                for id in &ids {
                    assert!(root.join(format!("card-{id}.jpg")).exists());
                    art.texture(id);
                }
                for _ in 0..300 {
                    art.poll(&ctx);
                    if ids.iter().all(|id| art.texture(id).is_some()) {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                let mut cards = vec![row(dragons, &art, pinned)];
                if !pinned {
                    cards.push(row(mixed, &art, false));
                }
                let page = Page {
                    cards: &cards,
                    shop: &shop,
                    progress: None,
                    pivot: None,
                    patch: "37.2",
                    page: 0,
                    pages: 5,
                    height: 650.,
                };
                let mode = if pinned { "guide" } else { "compare" };
                let file = format!("target/builds-{mode}-{}.jpg", tr!("ru", "en"));
                crate::native_markers::preview::build_image(
                    &ctx,
                    &|ui| {
                        page.show(ui, &mut BuildUi::default());
                    },
                    &file,
                );
            }
        }
    }
}
