use eframe::egui::{Color32, Pos2, Rect, Vec2};
use serde::{Deserialize, Serialize};

use crate::recruit::RecruitCard;

/// Convert a painted rectangle to native client pixels, excluding everything
/// outside the game. Keep disjoint rectangles disjoint rather than using a bbox.
pub(crate) fn pixel_region(
    rect: Rect,
    game: Rect,
    scale: f32,
    [w, h]: [i32; 2],
) -> Option<[i32; 4]> {
    if !scale.is_finite() || scale <= 0.0 || w <= 0 || h <= 0 || !rect.is_finite() {
        return None;
    }
    let clipped = rect.intersect(game);
    if !clipped.is_positive() {
        return None;
    }
    let min = (clipped.min - game.min) * scale;
    let max = (clipped.max - game.min) * scale;
    let left = (min.x.floor() as i32).clamp(0, w);
    let top = (min.y.floor() as i32).clamp(0, h);
    let right = (max.x.ceil() as i32).clamp(0, w);
    let bottom = (max.y.ceil() as i32).clamp(0, h);
    (right > left && bottom > top).then_some([left, top, right, bottom])
}

/// Relative to the game client, measured against a 1920x1080 recruit view.
/// Spacing is proportional to height so the row stays centered at wider aspect ratios.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct RowLayout {
    pub(crate) center_x: f32,
    pub(crate) label_y: f32,
    pub(crate) step_h: f32,
}

impl Default for RowLayout {
    fn default() -> Self {
        Self {
            center_x: 0.5,
            label_y: 0.263,
            step_h: 0.1296,
        }
    }
}

impl RowLayout {
    pub(crate) fn timewarp_default() -> Self {
        // Unverified starting estimate. Spatial Timewarp labels are opt-in until calibrated.
        Self {
            center_x: 0.5,
            label_y: 0.29,
            step_h: 0.19,
        }
    }

    pub(crate) fn normalized(self, defaults: Self) -> Self {
        let clamp = |value: f32, fallback: f32, low: f32, high: f32| {
            if value.is_finite() {
                value.clamp(low, high)
            } else {
                fallback
            }
        };
        Self {
            center_x: clamp(self.center_x, defaults.center_x, 0.25, 0.75),
            label_y: clamp(self.label_y, defaults.label_y, 0.06, 0.88),
            step_h: clamp(self.step_h, defaults.step_h, 0.065, 0.32),
        }
    }

    /// Refuse ambiguous/gapped slot lists: a misplaced purchase marker is worse than no marker.
    pub(crate) fn placements(self, game: Rect, cards: &[RecruitCard]) -> Option<Vec<Rect>> {
        let n = cards.len();
        if !(1..=8).contains(&n)
            || cards
                .iter()
                .enumerate()
                .any(|(i, c)| c.slot != i as u32 + 1 || c.card_id.is_none())
        {
            return None;
        }
        if game.width() < 400.0 || game.height() < 250.0 {
            return None;
        }
        // Cap by width for narrow windows; never overlap neighboring labels.
        let step = (game.height() * self.step_h).min(game.width() * 0.8 / n as f32);
        let width = (step - 6.0).min(156.0 * (game.height() / 1080.0).clamp(0.8, 1.3));
        if width < 44.0 {
            return None;
        }
        let height = (game.height() * 0.036).clamp(30.0, 44.0);
        let center_x = game.left() + game.width() * self.center_x;
        let y = game.top() + game.height() * self.label_y;
        let rects: Vec<_> = (0..n)
            .map(|i| {
                let x = center_x + (i as f32 - (n - 1) as f32 / 2.0) * step;
                Rect::from_center_size(Pos2::new(x, y), Vec2::new(width, height))
            })
            .collect();
        rects
            .iter()
            .all(|rect| game.contains_rect(*rect))
            .then_some(rects)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Accent {
    Neutral,
    Fit,
    Pair,
    Synergy,
    Buy,
    Bundle,
    Unaffordable,
}

impl Accent {
    pub(crate) fn color(self) -> Color32 {
        match self {
            Self::Neutral => Color32::from_rgb(180, 200, 222),
            Self::Fit => crate::hud::GOLD,
            Self::Pair => Color32::from_rgb(195, 158, 255),
            Self::Synergy => Color32::from_rgb(255, 172, 106),
            Self::Buy => crate::hud::GREEN,
            Self::Bundle => crate::hud::BLUE,
            Self::Unaffordable => Color32::from_rgb(156, 166, 180),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Marker {
    pub(crate) title: String,
    pub(crate) detail: String,
    pub(crate) accent: Accent,
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cards(n: usize) -> Vec<RecruitCard> {
        (1..=n)
            .map(|i| RecruitCard {
                slot: i as u32,
                card_id: Some(format!("CARD_{i}")),
                ..Default::default()
            })
            .collect()
    }
    #[test]
    fn matches_measured_five_slot_row_and_scales() {
        let layout = RowLayout::default();
        let game = Rect::from_min_size(Pos2::ZERO, Vec2::new(1920.0, 1080.0));
        let r = layout.placements(game, &cards(5)).unwrap();
        for (rect, x) in r.iter().zip([680.0, 820.0, 960.0, 1100.0, 1240.0]) {
            assert!((rect.center().x - x).abs() < 1.0);
            assert!(!rect.intersects(Rect::from_min_max(
                Pos2::new(0., 306.),
                Pos2::new(1920., 1080.)
            )));
        }
        let small = layout
            .placements(
                Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 720.)),
                &cards(7),
            )
            .unwrap();
        assert!(
            small
                .windows(2)
                .all(|pair| pair[0].right() < pair[1].left())
        );
        assert!((small[3].center().x - 640.0).abs() < 0.1);
    }
    #[test]
    fn rejects_incomplete_or_ambiguous_row() {
        let game = Rect::from_min_size(Pos2::ZERO, Vec2::new(1920., 1080.));
        let mut c = cards(3);
        c[1].slot = 3;
        assert!(RowLayout::default().placements(game, &c).is_none());
        c[1].slot = 2;
        c[1].card_id = None;
        assert!(RowLayout::default().placements(game, &c).is_none());
    }

    #[test]
    fn native_region_clips_and_rounds_each_rectangle_independently() {
        let game = Rect::from_min_size(Pos2::new(10., 20.), Vec2::new(1280., 720.));
        let panel = Rect::from_min_max(Pos2::new(22.2, 32.2), Pos2::new(310.1, 300.1));
        let marker = Rect::from_min_max(Pos2::new(600., 190.), Pos2::new(690., 220.));
        assert_eq!(
            pixel_region(panel, game, 1.5, [1920, 1080]),
            Some([18, 18, 451, 421])
        );
        assert_eq!(
            pixel_region(marker, game, 1.5, [1920, 1080]),
            Some([885, 255, 1020, 300])
        );
        assert_eq!(
            pixel_region(
                Rect::from_min_max(Pos2::new(1280., 725.), Pos2::new(1320., 800.)),
                game,
                1.5,
                [1920, 1080]
            ),
            Some([1905, 1057, 1920, 1080])
        );
        assert_eq!(
            pixel_region(
                Rect::from_min_size(Pos2::new(1500., 800.), Vec2::splat(20.)),
                game,
                1.5,
                [1920, 1080]
            ),
            None
        );
        assert_eq!(pixel_region(panel, game, f32::NAN, [1920, 1080]), None);
    }
}
