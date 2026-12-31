//! Shared timing and geometry for the build browser and click-through HUD.
use crate::{art::Preview, native_markers::FACE_W};
use eframe::egui::{Context, Id, Rect, pos2, vec2};
use std::time::Duration;

const DELAY: f64 = 0.30;
const FADE: f64 = 0.12;

#[derive(Clone, Copy)]
struct Hover {
    source: Id,
    pass: u64,
    since: f64,
}

pub(crate) fn opacity(ctx: &Context, source: Id) -> u8 {
    let pass = ctx.cumulative_pass_nr();
    let now = ctx.input(|i| i.time);
    let key = Id::new("card-hover").with(ctx.viewport_id());
    let elapsed = ctx.data_mut(|d| {
        let state = d.get_temp_mut_or_insert_with(key, || Hover {
            source,
            pass,
            since: now,
        });
        if source != state.source || pass > state.pass + 1 {
            state.since = now;
        }
        state.pass = pass;
        state.source = source;
        now - state.since
    });
    if elapsed < DELAY {
        ctx.request_repaint_after(Duration::from_secs_f64(DELAY - elapsed));
        return 0;
    }
    if elapsed < DELAY + FADE {
        ctx.request_repaint();
    }
    (((elapsed - DELAY) / FADE).clamp(0., 1.) * 255.).round() as u8
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Layout {
    pub card: Rect,
    pub effect: Option<Rect>,
}

// Reserve room for the text from the first frame so the card stays put
// when the delay expires. All coordinates can be negative on a second display.
pub(crate) fn place(
    area: Rect,
    anchor: Rect,
    blocked: &[Rect],
    face: Option<&Preview>,
    footer: f32,
) -> Option<Layout> {
    let free = |r: Rect| {
        area.contains_rect(r)
            && !r.expand(3.).intersects(anchor)
            && !blocked.iter().any(|b| b.intersects(r.expand(3.)))
    };
    let mut compact = None;
    // Without catalogue data retain the original portrait-only sizes.
    let scaled;
    let sizes: &[(f32, f32)] = if let Some(face) = face {
        scaled = [288., 256., 224., 200., 180., 160.]
            .map(|w| (w, (face.card_h as f32 * w / FACE_W as f32).ceil() + footer));
        &scaled
    } else {
        &[(256., 334.), (222., 282.), (220., 244.)]
    };
    for &(width, height) in sizes {
        let scale = width / FACE_W as f32;
        let size = vec2(width, height);
        let effect_size = vec2(
            width,
            (face.map_or(0, |f| f.effect_h) as f32 * scale).ceil(),
        );
        let max = area.max - size;
        if max.x < area.left() || max.y < area.top() {
            continue;
        }
        let top = anchor.top().clamp(area.top(), max.y);
        let x = (anchor.center().x - width / 2.)
            .round()
            .clamp(area.left(), max.x);
        let positions = [
            pos2(anchor.right() + 8., top),
            pos2(anchor.left() - width - 8., top),
            pos2(x, anchor.bottom() + 8.),
            pos2(x, anchor.top() - size.y - 8.),
            pos2(x, anchor.top() - size.y - effect_size.y - 13.),
            area.min,
            pos2(max.x, area.top()),
            pos2(area.left(), max.y),
            max,
        ];
        let edges = blocked
            .iter()
            .flat_map(|b| [area.left(), max.x].map(|x| pos2(x, b.bottom().ceil() + 5.)));
        for pos in positions.into_iter().chain(edges) {
            let card = Rect::from_min_size(pos, size);
            if !free(card) {
                continue;
            }
            let layout = Layout { card, effect: None };
            if effect_size.y == 0. {
                return Some(layout);
            }
            compact.get_or_insert(layout);
            let y = (card.center().y - effect_size.y / 2.)
                .round()
                .min(area.bottom() - effect_size.y)
                .max(area.top());
            for origin in [
                pos2(card.right() + 8., y),
                pos2(card.left() - width - 8., y),
                pos2(card.left(), card.bottom() + 5.),
            ] {
                let effect = Rect::from_min_size(origin, effect_size);
                if free(effect) {
                    return Some(Layout {
                        card,
                        effect: Some(effect),
                    });
                }
            }
        }
    }
    compact
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prefers_free_side_then_stacks_without_covering_source() {
        let face = Preview {
            pixels: vec![],
            card_h: 244,
            effect_h: 152,
        };
        for (w, x, dir) in [(1000., 10., 1), (1000., 940., -1), (380., 10., 0)] {
            let area = Rect::from_min_size(pos2(-w, 5.), vec2(w, 610.));
            let anchor = Rect::from_min_size(pos2(x - w, 20.), vec2(48., 48.));
            let layout = place(area, anchor, &[], Some(&face), 0.).unwrap();
            let effect = layout.effect.unwrap();
            let card = layout.card;
            for r in [card, effect] {
                assert!(area.contains_rect(r) && !anchor.intersects(r));
            }
            assert!(!card.intersects(effect));
            match dir {
                1 => assert!(effect.left() > card.right()),
                -1 => assert!(effect.right() < card.left()),
                _ => assert!(effect.top() > card.bottom()),
            }
        }
    }

    #[test]
    fn avoids_game_field_and_skips_empty_text() {
        let mut face = Preview {
            pixels: vec![],
            card_h: 274,
            effect_h: 196,
        };
        for (w, h) in [(1366., 768.), (1920., 1080.), (3440., 1440.)] {
            let area = Rect::from_min_size(pos2(-w, 0.), vec2(w, h));
            let blocked = crate::spatial::protected(area);
            let anchor = Rect::from_min_size(area.min, vec2(600., 180.));
            let layout = place(area, anchor, &blocked, Some(&face), 30.).unwrap();
            for panel in [layout.card, layout.effect.unwrap()] {
                assert!(blocked.iter().all(|b| !b.intersects(panel)));
            }
            face.effect_h = 0;
            assert!(
                place(area, anchor, &blocked, Some(&face), 30.)
                    .unwrap()
                    .effect
                    .is_none()
            );
            face.effect_h = 196;
        }
    }
}
