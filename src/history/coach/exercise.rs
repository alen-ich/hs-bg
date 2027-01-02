//! Show only the information available before the decision until an answer is chosen.
use crate::{
    art::Art,
    history::{
        Kind, Record, Turn,
        episode::{Choice, Episode},
    },
    hud::{self, BLUE, GOLD, MUTED, RAISED, TEXT, semibold},
    meta_ui,
};
use eframe::egui::{self, Color32, Rect, RichText, Sense, Ui, vec2};

fn board(ui: &mut Ui, art: &Art, e: &Episode) {
    if e.board.is_empty() {
        hud::small(ui, tr!("Стол пуст", "Empty board"));
        return;
    }
    let gap = 6.;
    let columns = ((ui.available_width() + gap) / 103.).floor().max(1.) as usize;
    let width = ((ui.available_width() + gap) / columns.min(e.board.len()) as f32 - gap)
        .min(184.)
        .floor();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.horizontal_wrapped(|ui| {
            for (i, label) in e.board.iter().enumerate() {
                let id = e.board_ids.get(i).and_then(Option::as_deref);
                let (title, stats) = label
                    .trim()
                    .rsplit_once(' ')
                    .filter(|(_, s)| s.contains('/'))
                    .unwrap_or((label, ""));
                let name = crate::i18n::card(id.unwrap_or_default(), title);
                let mut caption =
                    egui::text::LayoutJob::simple(name.clone(), semibold(13.), TEXT, width - 2.);
                caption.halign = egui::Align::Center;
                caption.wrap.max_rows = 2;
                let text = ui.painter().layout_job(caption);
                let (tile, hit) =
                    ui.allocate_exact_size(vec2(width, 73. + text.size().y), Sense::hover());
                let face =
                    Rect::from_center_size(tile.center_top() + vec2(0., 26.), vec2(52., 52.));
                meta_ui::portrait(ui, art, id, &name, face);
                let band = tile
                    .with_min_y(face.bottom() + 1.)
                    .with_max_y(face.bottom() + 20.);
                meta_ui::centered(ui, band, stats, 13., GOLD);
                ui.painter().galley(band.center_bottom(), text, TEXT);
                meta_ui::card_preview(&hit, face, art, id, &name, None);
            }
        });
    });
}

fn icon(ui: &Ui, art: &Art, c: &Choice, name: &str, face: Rect) {
    let glyph = match c.kind {
        Kind::Roll => "⟳",
        Kind::Upgrade => "↑",
        _ => return meta_ui::portrait(ui, art, c.id.as_deref(), name, face),
    };
    ui.painter()
        .rect_filled(face, 7, hud::tint(RAISED, GOLD, 10));
    ui.painter().text(
        face.center(),
        egui::Align2::CENTER_CENTER,
        glyph,
        semibold(22.),
        GOLD,
    );
}

fn choices(ui: &mut Ui, art: &Art, e: &Episode, skip: Option<usize>) -> Option<usize> {
    let mut clicked = None;
    let gap = 8.;
    let cols = ((ui.available_width() + gap) / 232.).floor().clamp(1., 3.) as usize;
    let width = ((ui.available_width() + gap) / cols as f32 - gap).floor();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        ui.horizontal_wrapped(|ui| {
            for (i, c) in e.choices.iter().enumerate() {
                if skip.is_some_and(|answer| i == answer || i == e.picked) {
                    continue;
                }
                let name = c.display_name();
                let mut job = egui::text::LayoutJob::simple(
                    name.clone(),
                    semibold(14.),
                    TEXT,
                    (width - 70.).max(1.),
                );
                job.wrap.max_rows = 2;
                let text = ui.painter().layout_job(job);
                let height = (text.size().y + 38.).max(62.);
                let (r, hit) = ui.allocate_exact_size(vec2(width, height), Sense::click());
                let hit = hit.on_hover_cursor(egui::CursorIcon::PointingHand);
                if hit.clicked() {
                    clicked = Some(i);
                }
                let p = ui.painter();
                p.rect_filled(
                    r,
                    8,
                    if hit.hovered() {
                        hud::tint(RAISED, BLUE, 16)
                    } else {
                        RAISED
                    },
                );
                if hit.hovered() || hit.has_focus() {
                    p.rect_stroke(r, 8, (1., BLUE), egui::StrokeKind::Inside);
                }
                let face = Rect::from_center_size(r.left_center() + vec2(31., 0.), vec2(44., 44.));
                icon(ui, art, c, &name, face);
                let title = Rect::from_min_max(r.min + vec2(62., 7.), r.max - vec2(8., 31.));
                p.galley(
                    title.left_center() - vec2(0., text.mesh_bounds.center().y),
                    text,
                    TEXT,
                );
                let slot = c
                    .slot
                    .map_or(String::new(), |s| tf!("№{s}  ·  ", "#{s}  ·  "));
                p.text(
                    title.left_bottom() + vec2(0., 11.),
                    egui::Align2::LEFT_CENTER,
                    tf!("{slot}{} зол.", "{slot}{} gold", c.cost),
                    semibold(13.),
                    GOLD,
                );
                if c.id.is_some() {
                    meta_ui::card_preview(&hit, face, art, c.id.as_deref(), &name, None);
                } else {
                    hit.on_hover_text(name);
                }
            }
        });
    });
    clicked
}

fn result(
    ui: &mut Ui,
    art: &Art,
    gold: i32,
    c: &Choice,
    label: &str,
    accent: Color32,
    reason: &str,
) {
    egui::Frame::new()
        .inner_margin(12)
        .corner_radius(8)
        .fill(hud::tint(RAISED, accent, 7))
        .stroke((1., hud::tint(RAISED, accent, 48)))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(label).font(semibold(14.)).color(accent));
            let name = c.display_name();
            ui.horizontal(|ui| {
                let (face, hit) = ui.allocate_exact_size(vec2(44., 44.), Sense::hover());
                icon(ui, art, c, &name, face);
                if c.id.is_some() {
                    meta_ui::card_preview(&hit, face, art, c.id.as_deref(), &name, None);
                }
                let title = c
                    .slot
                    .map_or_else(|| name.clone(), |s| tf!("№{s} · {name}", "#{s} · {name}"));
                ui.add(
                    egui::Label::new(RichText::new(title).font(semibold(16.)).color(TEXT)).wrap(),
                );
            });
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(MUTED, tf!("Цена {} зол.", "Cost {} gold", c.cost));
                ui.colored_label(
                    GOLD,
                    tf!("Останется {} зол.", "{} gold left", gold - c.cost),
                );
            });
            if !reason.is_empty() {
                hud::small(ui, reason);
            }
        });
}

pub(in crate::history) fn exercise(
    ui: &mut Ui,
    art: &Art,
    r: &Record,
    t: &Turn,
    e: &Episode,
    answer: &mut Option<usize>,
) {
    ui.horizontal_wrapped(|ui| {
        let hero = crate::i18n::card(&r.hero_id, &r.hero);
        meta_ui::small_portrait(ui, art, Some(&r.hero_id), &hero, 32.);
        ui.strong(hero);
        ui.colored_label(MUTED, tf!("Ход {}", "Turn {}", t.turn));
        if let Some(tier) = e.tier {
            ui.colored_label(MUTED, tf!("Таверна {tier}", "Tier {tier}"));
        }
        ui.colored_label(GOLD, tf!("{} зол.", "{} gold", e.gold));
    });
    board(ui, art, e);
    ui.separator();
    let Some(index) = answer.filter(|&i| i < e.choices.len()) else {
        ui.strong(tr!("Как бы вы сыграли?", "What would you play?"));
        *answer = choices(ui, art, e, None);
        return;
    };
    let now = &e.choices[index];
    let played = &e.choices[e.picked];
    let same = index == e.picked;
    if same {
        result(
            ui,
            art,
            e.gold,
            played,
            tr!("Ваш выбор совпал с игрой", "Same as in game"),
            BLUE,
            &played.display_reason(),
        );
    } else {
        let a = now.display_reason();
        let b = played.display_reason();
        let one = |ui: &mut Ui| {
            result(
                ui,
                art,
                e.gold,
                now,
                tr!("Ваш выбор", "Your choice"),
                BLUE,
                if a == b { "" } else { &a },
            )
        };
        let two = |ui: &mut Ui| {
            result(
                ui,
                art,
                e.gold,
                played,
                tr!("В матче", "In game"),
                GOLD,
                if a == b { "" } else { &b },
            )
        };
        if ui.available_width() >= 580. {
            ui.columns(2, |cols| {
                one(&mut cols[0]);
                two(&mut cols[1]);
            });
        } else {
            one(ui);
            two(ui);
        }
        if a == b && !a.is_empty() {
            hud::small(ui, a);
        }
    }
    ui.push_id((&r.hero_id, t.turn, e.moment), |ui| {
        let others = e.choices.len().saturating_sub(if same { 1 } else { 2 });
        if others > 0 {
            ui.collapsing(
                tf!(
                    "Сравнить другие варианты ({others})",
                    "Compare other options ({others})"
                ),
                |ui| {
                    if let Some(i) = choices(ui, art, e, Some(index)) {
                        *answer = Some(i);
                    }
                },
            );
        }
        if ui.button(tr!("Выбрать заново", "Choose again")).clicked() {
            *answer = None;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{self, Language};

    #[test]
    fn practice_hides_the_pick_then_compares_only_two_actions() {
        let record = crate::history::tests::sample();
        let art = Art::new(None);
        let mut e:Episode=serde_json::from_value(serde_json::json!({
            "rules":1,"moment":1,"gold":6,"tier":2,"board":["Rat 3/2","Pirate 1/7"],"picked":2,
            "choices":[
                {"kind":"Buy","name":"Bubble Gunner","cost":3,"slot":1,"reason":"Можно усилить стол без продажи. Останется 3 зол."},
                {"kind":"Roll","name":"","cost":0,"reason":"Новый выбор неизвестен. Останется 6 зол."},
                {"kind":"Upgrade","name":"Поднять таверну до Т3","cost":5,"reason":"Следующее обновление даст доступ к новому уровню. Останется 1 зол."}
            ]
        })).unwrap();
        for lang in [Language::Russian, Language::English] {
            i18n::set(lang);
            for width in [360., 590., 900.] {
                let ctx = egui::Context::default();
                hud::install(&ctx);
                let frame = |e: &Episode, mut answer: Option<usize>| {
                    let mut labels = Vec::new();
                    let out = ctx.run(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(
                                egui::Pos2::ZERO,
                                vec2(width, 1200.),
                            )),
                            ..Default::default()
                        },
                        |ctx| {
                            egui::CentralPanel::default().show(ctx, |ui| {
                                hud::style(
                                    ui,
                                    &crate::settings::Settings {
                                        font_size: 19,
                                        ..Default::default()
                                    },
                                    1.,
                                );
                                let max = ui.available_width();
                                exercise(ui, &art, &record, &record.reviews[0], e, &mut answer);
                                assert!(
                                    ui.min_rect().width() <= max + 1.,
                                    "{width} {}",
                                    ui.min_rect().width()
                                );
                            });
                        },
                    );
                    for s in out.shapes {
                        if let egui::Shape::Text(t) = s.shape {
                            labels.push(t.galley.text().to_owned());
                        }
                    }
                    labels.join("\n")
                };
                let before = frame(&e, None);
                let actual = tr!("В матче", "In game");
                assert!(!before.contains(actual));
                assert!(before.contains(&e.choices[1].display_name()));
                let after = frame(&e, Some(0));
                assert!(after.contains(actual) && after.contains(tr!("Ваш выбор", "Your choice")));
                assert!(after.contains(tr!("Останется 3 зол.", "3 gold left")));
                assert!(after.contains(tr!("Останется 1 зол.", "1 gold left")));
                assert!(!after.contains(&e.choices[1].display_name()));
                let same = frame(&e, Some(e.picked));
                assert!(same.contains(tr!("Ваш выбор совпал с игрой", "Same as in game")));
                let other = e.choices[2].reason.clone();
                e.choices[2].reason = e.choices[0].reason.clone();
                assert_eq!(
                    frame(&e, Some(0))
                        .matches(&e.choices[0].display_reason())
                        .count(),
                    1
                );
                e.choices[2].reason = other;
            }
        }
        i18n::set(Language::Russian);
    }
}
