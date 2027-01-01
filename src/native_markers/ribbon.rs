//! The pinned build uses the same tile rectangles for drawing and hit testing.
use super::face::{fit, rect};
use super::*;
use crate::hud::{BORDER, GREEN, TEXT};
use crate::planner::State;

fn pin(dc: HDC, y: i32) -> io::Result<()> {
    use windows_sys::Win32::Graphics::Gdi::{CreatePolygonRgn, WINDING};
    let points = [
        (11, 8),
        (16, 1),
        (13, -2),
        (16, -3),
        (20, -6),
        (20, -9),
        (28, -1),
        (25, -1),
        (22, 3),
        (21, 6),
        (18, 3),
    ]
    .map(|(x, dy)| POINT {
        x: x * SCALE,
        y: (y + dy) * SCALE,
    });
    // SAFETY: CreatePolygonRgn copies the vertices and clipped frees the region.
    let region = unsafe { CreatePolygonRgn(points.as_ptr(), points.len() as i32, WINDING) };
    clipped(dc, region, || {
        fill(dc, &rect(10, y - 10, 29, y + 9), ink(LIGHT))
    })
}

impl MarkerSpec {
    pub(crate) fn ribbon_tile(&self, i: usize) -> RECT {
        let edge = |k: usize| 7 + (self.width - 14) * k as i32 / self.icons.len() as i32;
        let (header, footer) = match self.height {
            0..=131 => (23, 4),
            132..=179 => (28, 24),
            180..=219 => (34, 29),
            _ => (53, 34),
        };
        rect(edge(i) + 2, header, edge(i + 1) - 2, self.height - footer)
    }
}

fn header(dc: HDC, spec: &MarkerSpec, filled: usize, total: usize) -> io::Result<()> {
    let top = spec.ribbon_tile(0).top;
    let right = spec.width - 70;
    let title = &spec.marker.title;
    pin(dc, top / 2 + 1)?;
    let parts = title.split_once(" · ").or_else(|| title.split_once(" - "));
    if top >= 50
        && let Some((family, style)) = parts
    {
        draw_text(
            dc,
            family,
            rect(33, 3, right, 28),
            19,
            FW_SEMIBOLD,
            ink(LIGHT),
        )?;
        draw_text(
            dc,
            style,
            rect(33, 26, right, top - 3),
            15,
            FW_SEMIBOLD,
            ink(TEXT),
        )?;
    } else {
        draw_text(
            dc,
            title,
            rect(33, 1, right, top),
            (top - 9).min(18),
            FW_SEMIBOLD,
            ink(LIGHT),
        )?;
    }
    draw_text(
        dc,
        &format!("{filled} / {total}"),
        rect(right, 0, spec.width - 9, top - 3),
        (top - 9).min(18),
        FW_SEMIBOLD,
        ink(spec.marker.accent.color()),
    )?;
    let ticks = total.clamp(1, 10) as i32;
    for i in 0..ticks {
        let x = |n: i32| right + 6 + 48 * n / ticks;
        let y = top / 2 + (top / 2).min(14) - 4;
        let done = (i as usize + 1) * total <= filled * ticks as usize;
        fill(
            dc,
            &rect(x(i), y, x(i + 1) - 2, y + 3),
            ink(if done { GREEN } else { tint(INDIGO, TEXT, 30) }),
        )?;
    }
    Ok(())
}

fn portrait(dc: HDC, icon: &Icon, art: RECT) -> io::Result<()> {
    let width = art.right - art.left;
    let height = art.bottom - art.top;
    let side = width.max(height);
    let x = art.left + (width - side) / 2;
    let y = art.top + (height - side) / 6;
    clipped(dc, cut_region(art, 4), || {
        if icon
            .bitmap
            .as_deref()
            .is_some_and(|p| blit(dc, p, [ART_SIDE as i32; 2], rect(x, y, x + side, y + side)))
        {
            return Ok(());
        }
        fill(dc, &art, ink(INDIGO))?;
        draw_text(
            dc,
            &icon.initials,
            art,
            (height / 2).clamp(12, 32),
            FW_SEMIBOLD,
            ink(LIGHT),
        )
    })?;
    if icon.tier > 0 {
        let x = art.left + 3;
        let y = art.top + 2;
        let d = (height / 3).clamp(18, 25);
        enamel(dc, rect(x, y, x + d, y + d), 6, LIGHT, BRASS)?;
        let badge = rect(x + 1, y + 1, x + d - 1, y + d - 1);
        enamel(
            dc,
            badge,
            5,
            Color32::from_rgb(153, 93, 211),
            Color32::from_rgb(67, 25, 113),
        )?;
        draw_text(
            dc,
            &icon.tier.to_string(),
            badge,
            d * 2 / 3,
            FW_SEMIBOLD,
            ink(TEXT),
        )?;
    }
    if icon.accent != Accent::Fit && width >= 46 {
        let slot;
        let (status, label) = if height >= 68 {
            (
                rect(art.left, art.bottom - 19, art.right, art.bottom),
                icon.status.as_str(),
            )
        } else {
            let short = match icon.pin_state {
                Some(State::Shop(n)) => {
                    slot = tf!("№{n}", "#{n}");
                    &slot
                }
                Some(State::Substitute) => "≈",
                Some(State::Board) => "✓",
                Some(State::Hand) => tr!("Рука", "Hand"),
                _ => &icon.status,
            };
            (
                rect(
                    (art.right - 36).max(art.left + 22),
                    art.top,
                    art.right,
                    art.top + 18,
                ),
                short,
            )
        };
        fill(dc, &status, ink(INK))?;
        draw_text(dc, label, status, 13, FW_SEMIBOLD, ink(icon.accent.color()))?;
    }
    Ok(())
}

pub(super) fn paint(dc: HDC, spec: &MarkerSpec, filled: usize, total: usize) -> io::Result<()> {
    header(dc, spec, filled, total)?;
    for (i, icon) in spec.icons.iter().enumerate() {
        let tile = spec.ribbon_tile(i);
        let edge = if icon.highlighted {
            LIGHT
        } else if icon.accent == Accent::Fit {
            BORDER
        } else {
            icon.accent.color()
        };
        let background = if icon.highlighted {
            tint(INDIGO, BRASS, 26)
        } else {
            INDIGO
        };
        rounded(dc, &tile, 6, ink(edge))?;
        let pad = if icon.highlighted { 2 } else { 1 };
        let inside = rect(
            tile.left + pad,
            tile.top + pad,
            tile.right - pad,
            tile.bottom - pad,
        );
        rounded(dc, &inside, 5, ink(background))?;
        let width = tile.right - tile.left - 6;
        let height = tile.bottom - tile.top;
        let caption = if height < 110 {
            (height - 26).clamp(32, 46)
        } else {
            59
        };
        // DrawTextW wraps at spaces but treats a hyphenated name as one word.
        let name = icon.name.replace('-', "-\n");
        let (size, _) = fit(
            dc,
            &name,
            FW_SEMIBOLD,
            width,
            caption - 2,
            if height < 90 { 14 } else { 16 },
        )?;
        let bottom = tile.bottom - caption;
        portrait(dc, icon, RECT { bottom, ..inside })?;
        draw_label(
            dc,
            &name,
            rect(tile.left + 3, bottom, tile.right - 3, tile.bottom - 1),
            size,
            FW_SEMIBOLD,
            ink(if icon.highlighted { LIGHT } else { TEXT }),
            DT_WORDBREAK,
        )?;
    }
    let y = spec.ribbon_tile(0).bottom;
    if spec.height - y > 5 {
        fill(dc, &rect(12, y + 3, spec.width - 12, y + 4), ink(BORDER))?;
        let size = if spec.height >= 180 { 15 } else { 14 };
        let mut detail = spec.marker.detail.as_str();
        while let Some((shorter, _)) = detail.rsplit_once("   /   ") {
            let (width, _) = super::face::measure(dc, detail, size, FW_SEMIBOLD, 16384)?;
            if width <= spec.width - 22 {
                break;
            }
            detail = shorter;
        }
        draw_text(
            dc,
            detail,
            rect(11, y + 3, spec.width - 11, spec.height - 1),
            size,
            FW_SEMIBOLD,
            ink(TEXT),
        )?;
    }
    Ok(())
}
