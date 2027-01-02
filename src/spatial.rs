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

/// Client-local geometry in egui points or physical pixels. The board stays
/// centred when the client has side margins or letterboxing.
pub(crate) fn field_height(game: Rect) -> f32 {
    game.height().min(game.width() * 0.75)
}

pub(crate) fn tavern_action(game: Rect, offset: f32) -> Rect {
    let center = game.center() + Vec2::new(offset, -0.463) * field_height(game);
    Rect::from_center_size(center, Vec2::new(120., 36.))
}

/// Keep panels outside the leaderboard, tavern controls, card rows, timer
/// and resource tray. Prefer the requested side, then the wider gutter.
pub(crate) fn gutter(game: Rect, right: bool, min_width: f32) -> Option<Rect> {
    let h = field_height(game);
    let mid = game.center().x;
    [right, !right].into_iter().find_map(|side| {
        let mut r = game.shrink(5.);
        r.max.y = game.bottom() - game.height() * 0.1;
        if side {
            r.min.x = (mid + h * 0.67).ceil();
        } else {
            r.max.x = (mid - h * 0.695).floor();
        }
        (r.width() >= min_width && r.height() >= 160.).then_some(r)
    })
}

pub(crate) fn protected(game: Rect) -> [Rect; 4] {
    let h = field_height(game);
    let center = game.center();
    let at = |x, y| center + Vec2::new(x, y) * h;
    [
        // Active field including shop, portraits, refresh and turn timer.
        Rect::from_min_max(at(-0.695, -0.415), at(0.67, 0.345)),
        // Hand, gold, hero and settings.
        Rect::from_min_max(at(-0.32, 0.345), at(0.67, 0.5)),
        // Friends and chat.
        Rect::from_min_max(at(-0.695, 0.425), at(-0.32, 0.5)),
        // Client controls at the screen edges are outside the centered field.
        game.with_min_y(game.bottom() - game.height() * 0.1),
    ]
}

/// Cursor hit testing is independent of the visual height of a shop label.
pub(crate) fn shop_hover(game: Rect, slot: Rect, cursor: Pos2) -> bool {
    let h = field_height(game);
    let y = game.center().y - h * 0.5;
    Rect::from_min_max(
        Pos2::new(slot.left() - 3., y + h * 0.26),
        Pos2::new(slot.right() + 3., y + h * 0.452),
    )
    .contains(cursor)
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
            label_y: 0.266,
            step_h: 0.1296,
        }
    }
}

impl RowLayout {
    // Estimated centered Discover row. Independent of the tavern and Timewarp rows.
    pub(crate) fn discover_default() -> Self {
        Self {
            center_x: 0.5,
            label_y: 0.789,
            step_h: 0.382,
        }
    }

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
            step_h: clamp(self.step_h, defaults.step_h, 0.065, 0.42),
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
        self.slot_rects(game, n)
    }

    pub(crate) fn slot_rects(self, game: Rect, n: usize) -> Option<Vec<Rect>> {
        if !(1..=8).contains(&n) || game.width() < 400.0 || game.height() < 250.0 {
            return None;
        }
        // Cap by width for narrow windows; never overlap neighboring labels.
        let h = field_height(game);
        let discover = self == Self::discover_default();
        let pitch = if discover && n == 4 {
            0.29
        } else {
            self.step_h
        };
        let step = (h * pitch).min(
            if discover {
                h * 1.18
            } else {
                game.width() * 0.8
            } / n as f32,
        );
        let width = (step - 6.0).min(156.0 * (game.height() / 1080.0).clamp(0.8, 1.3));
        if width < 44.0 {
            return None;
        }
        let height = if self == Self::default() {
            (h * 0.020).clamp(20., 32.)
        } else {
            (h * 0.040).clamp(40., 54.)
        };
        let center_x = game.left() + game.width() * self.center_x;
        let y = game.center().y + h * (self.label_y - 0.5);
        let rects: Vec<_> = (0..n)
            .map(|i| {
                let x = center_x + (i as f32 - (n - 1) as f32 / 2.0) * step;
                // The left Discover option has a Hide button below it.
                // Use the thin gap between the button and the hand.
                if discover && x < center_x - h * 0.28 {
                    Rect::from_center_size(
                        Pos2::new(x, game.center().y + h * 0.338),
                        Vec2::new(width, (h * 0.026).clamp(20., 32.)),
                    )
                } else {
                    Rect::from_center_size(Pos2::new(x, y), Vec2::new(width, height))
                }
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
    fn rails_clear_playfield_including_negative_origins_and_high_dpi() {
        for (w, h) in [
            (800, 600),
            (1024, 768),
            (1280, 720),
            (1366, 768),
            (1920, 1080),
            (2560, 1440),
            (3440, 1440),
            (3840, 2160),
        ] {
            for dpi in [1., 1.25, 1.5, 2.] {
                let game = Rect::from_min_size(
                    Pos2::new(-1700., 120.),
                    Vec2::new(w as f32, h as f32) / dpi,
                );
                for right in [true, false] {
                    if let Some(rail) = gutter(game, right, 190.) {
                        assert!(game.contains_rect(rail));
                        assert!(
                            protected(game)
                                .iter()
                                .all(|r| !rail.shrink(0.1).intersects(*r))
                        );
                    } else {
                        assert!(w <= 1366 || dpi > 1.);
                    }
                }
            }
        }
    }

    #[test]
    fn shop_gap_and_hover_match_full_hd_reference() {
        let game = Rect::from_min_size(Pos2::ZERO, Vec2::new(1920., 1080.));
        let slots = RowLayout::default().placements(game, &cards(5)).unwrap();
        assert!(shop_hover(game, slots[1], Pos2::new(821., 455.)));
        assert!(!shop_hover(game, slots[1], Pos2::new(820., 215.)));
        assert!(!shop_hover(game, slots[1], Pos2::new(820., 595.)));
        assert!(!shop_hover(game, slots[1], Pos2::new(960., 410.)));
        assert!(slots[1].top() > 275. && slots[1].bottom() < 300.);
    }

    #[test]
    fn discover_labels_follow_centered_slots_and_reject_gaps() {
        let layout = RowLayout::discover_default();
        for size in [
            Vec2::new(1280., 720.),
            Vec2::new(1920., 1080.),
            Vec2::new(3440., 1440.),
        ] {
            let game = Rect::from_min_size(Pos2::ZERO, size);
            let rects = layout.placements(game, &cards(3)).unwrap();
            assert_eq!(rects[1].center().x, game.center().x);
            assert!(
                rects
                    .iter()
                    .all(|r| r.top() > size.y * 0.75 && r.bottom() < size.y * 0.855)
            );
            assert!(rects.windows(2).all(|r| r[0].right() < r[1].left()));
            let mut incomplete = cards(3);
            incomplete.remove(1);
            assert!(layout.placements(game, &incomplete).is_none());
        }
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
        assert_eq!(small[3].height(), 20.0);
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
