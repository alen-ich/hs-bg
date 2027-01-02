//! Outcome probabilities and damage cells in the top combat strip.
use super::{GREEN, MUTED, TEXT, WARN, ornament::INDIGO, tint};
use crate::battle::Impact;
use eframe::egui::{Color32, Pos2, Rect};

pub(crate) enum Item {
    Fill(Rect, Color32),
    Text {
        rect: Rect,
        text: String,
        size: f32,
        bold: bool,
        color: Color32,
    },
}

pub(crate) fn layout(
    area: Rect,
    values: [u32; 3],
    impact: Option<[Impact; 2]>,
    partial: bool,
) -> Vec<Item> {
    let mut items = Vec::with_capacity(26);
    let line = tint(INDIGO, MUTED, 23);
    let cell = |r: Rect, l: f32, t: f32, right: f32, bottom: f32| {
        let at = |x: f32, y: f32| Pos2::new(r.left() + r.width() * x, r.top() + r.height() * y);
        Rect::from_min_max(at(l, t), at(right, bottom))
    };
    let outcomes = if impact.is_some() {
        area.with_max_y(area.top() + (area.height() * 0.54).round())
    } else {
        area
    };
    let col = area.width() / 3.;
    let title_size = (outcomes.height() * if impact.is_some() { 0.30 } else { 0.22 })
        .min(col / 5.7)
        .clamp(10., 16.);
    let value_size = (outcomes.height() * if impact.is_some() { 0.47 } else { 0.41 })
        .min(col / 3.8)
        .clamp(12., 27.);
    let names = if col < 52. {
        [tr!("Поб.", "Win"), tr!("Нич.", "Tie"), tr!("Пор.", "Loss")]
    } else if col < 72. {
        [
            tr!("Победа", "Win"),
            tr!("Ничья", "Tie"),
            tr!("Пораж.", "Loss"),
        ]
    } else {
        [
            tr!("Победа", "Win"),
            tr!("Ничья", "Tie"),
            tr!("Поражение", "Loss"),
        ]
    };
    let approx = if partial { "≈" } else { "" };
    let mut total = 0;
    for (i, color) in [GREEN, MUTED, WARN].into_iter().enumerate() {
        let tile = cell(outcomes, i as f32 / 3., 0., (i + 1) as f32 / 3., 1.);
        if i > 0 {
            let rule = cell(tile, 0., 0.12, 1., 0.77);
            items.push(Item::Fill(rule.with_max_x(rule.left() + 1.), line));
        }
        items.push(Item::Text {
            rect: cell(tile, 0., 0., 1., 0.32),
            text: names[i].into(),
            size: title_size,
            bold: false,
            color: TEXT,
        });
        items.push(Item::Text {
            rect: cell(tile, 0., 0.32, 1., 0.86),
            text: format!("{approx}{}%", values[i]),
            size: value_size,
            bold: true,
            color,
        });
        let left = total;
        total += values[i];
        if total > left {
            items.push(Item::Fill(
                cell(outcomes, left as f32 / 100., 0.91, total as f32 / 100., 1.),
                color,
            ));
        }
    }
    let Some(impact) = impact else {
        return items;
    };
    let detail = area.with_min_y(outcomes.bottom() + 2.);
    let label_size = (detail.height() * 0.37).clamp(12., 16.);
    let number_size = (detail.height() * 0.41).clamp(13., 19.);
    let [enemy, player] = impact;
    let lethal = |impact: Impact| {
        let label = impact.lethal_label();
        if partial && impact.lethal_tenths.is_some() {
            format!("≈{label}")
        } else {
            label
        }
    };
    let columns = [
        (
            [
                tf!("{} врагу", "{} to enemy", enemy.damage_label()),
                lethal(enemy),
            ],
            GREEN,
        ),
        (
            [
                tr!("Ср. урон", "Avg. damage").into(),
                tr!("Летал за бой", "Fight lethal").into(),
            ],
            MUTED,
        ),
        (
            [
                tf!("{} вам", "{} to you", player.damage_label()),
                lethal(player),
            ],
            WARN,
        ),
    ];
    for (i, (texts, accent)) in columns.into_iter().enumerate() {
        let tile = cell(detail, i as f32 / 3., 0., (i + 1) as f32 / 3., 1.);
        if i != 1 {
            items.push(Item::Fill(tile, tint(INDIGO, accent, 8)));
        }
        for (row, text) in texts.into_iter().enumerate() {
            let y = row as f32 * 0.5;
            items.push(Item::Text {
                rect: cell(tile, 0., y, 1., y + 0.5),
                text,
                size: if i == 1 { label_size } else { number_size },
                bold: true,
                color: if row == 0 && i != 1 { TEXT } else { accent },
            });
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    #[test]
    fn damage_and_lethal_align_with_win_and_loss_at_all_sizes() {
        let impact = [
            Impact {
                damage_tenths: Some([84; 2]),
                lethal_tenths: Some([143; 2]),
            },
            Impact {
                damage_tenths: Some([22; 2]),
                lethal_tenths: Some([12; 2]),
            },
        ];
        for (width, height) in [(325., 72.), (545., 88.), (631., 94.)] {
            let area = Rect::from_min_size(Pos2::ZERO, vec2(width, height));
            let items = layout(area, [68, 9, 23], Some(impact), true);
            let locate = |label: &str| {
                items
                    .iter()
                    .find_map(|item| match item {
                        Item::Text { rect, text, .. } if text == label => Some(*rect),
                        _ => None,
                    })
                    .unwrap()
            };
            for [outcome, damage, lethal] in [
                ["≈68%", "8,4 врагу", "≈14,3%"],
                ["≈9%", "Ср. урон", "Летал за бой"],
                ["≈23%", "2,2 вам", "≈1,2%"],
            ] {
                let [top, middle, bottom] = [outcome, damage, lethal].map(locate);
                assert_eq!(top.center().x, middle.center().x);
                assert_eq!(middle.center().x, bottom.center().x);
                assert!(top.bottom() < middle.top() && middle.bottom() <= bottom.top());
                assert!(area.contains_rect(bottom));
            }
        }
    }

    #[test]
    fn partial_lethal_keeps_unknown_distinct_from_zero() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(545., 88.));
        let impact = [
            Impact::default(),
            Impact {
                lethal_tenths: Some([0; 2]),
                ..Default::default()
            },
        ];
        for (partial, expected) in [(true, "≈0%"), (false, "0%")] {
            let items = layout(area, [68, 9, 23], Some(impact), partial);
            let labels: Vec<_> = items
                .iter()
                .filter_map(|item| match item {
                    Item::Text { text, .. } => Some(text.as_str()),
                    _ => None,
                })
                .collect();
            assert!(labels.contains(&"—"));
            assert!(labels.contains(&expected));
            assert!(!labels.contains(&"≈—"));
        }
    }

    #[test]
    fn shop_percentages_have_no_damage_rows() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(240., 36.));
        let items = layout(area, [100, 0, 0], None, true);
        assert_eq!(
            items
                .iter()
                .filter(|item| matches!(item, Item::Text { .. }))
                .count(),
            6
        );
        assert!(
            items
                .iter()
                .any(|item| matches!(item,Item::Text{text,..} if text=="≈100%"))
        );
        assert!(
            items
                .iter()
                .any(|item| matches!(item,Item::Fill(r,GREEN) if *r == area.with_min_y(r.top())))
        );
        for item in &items {
            if let Item::Text { rect, .. } = item {
                assert!(area.contains_rect(*rect));
            }
        }
    }
}
