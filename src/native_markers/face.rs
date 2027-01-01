//! Hover cards share a single raster between the game HUD and the companion.
use super::*;
use crate::hero_stats::CardFace;
use crate::hud::{BACKGROUND, GREEN, TEXT, WARN};

const MID: i32 = FACE_W / 2;
const WIDTH: i32 = FACE_W - 32;
const BODY: Color32 = Color32::from_rgb(21, 25, 40);

pub(super) fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT {
        left,
        top,
        right,
        bottom,
    }
}

// Cached catalogues have already lost the original bold tags and line breaks.
// Only consume leading keywords, never references in the middle of a sentence.
fn rules(text: &str) -> (Vec<&str>, Option<&str>, &str) {
    const KEYWORDS: &[&str] = &[
        "Стойкость",
        "Божественный щит",
        "Провокация",
        "Неистовство ветра",
        "Перерождение",
        "Токсичность",
        "Маскировка",
        "Магнетизм",
        "Ядовитость",
        "Яд",
        "Resilient",
        "Divine Shield",
        "Taunt",
        "Windfury",
        "Reborn",
        "Venomous",
        "Stealth",
        "Magnetic",
        "Poisonous",
    ];
    let mut body = text.trim();
    let mut traits = Vec::new();
    while let Some(&keyword) = KEYWORDS.iter().find(|&&k| {
        body.strip_prefix(k)
            .is_some_and(|tail| tail.is_empty() || tail.starts_with([' ', ',', '.', '\n']))
    }) {
        // Bound the badge area on malformed or unusually long descriptions.
        if traits.len() == 4 {
            break;
        }
        traits.push(keyword);
        body = body[keyword.len()..].trim_start_matches([' ', ',', '.', '\n']);
    }
    if let Some((start, rest)) = body.split_once(':')
        && [
            "Боевой клич",
            "Предсмертный хрип",
            "Начало боя",
            "Боевой раж",
            "Месть",
            "Активация",
            "Цель",
            "Чародейство",
            "Бешенство",
            "Сверхурон",
            "Battlecry",
            "Deathrattle",
            "Start of Combat",
            "Rally",
            "Avenge",
            "Activate",
            "Mission",
            "Spellcraft",
            "Frenzy",
            "Overkill",
        ]
        .iter()
        .any(|k| {
            start.strip_prefix(k).is_some_and(|s| {
                s.is_empty()
                    || s.starts_with([',', '('])
                    || s.starts_with(" (")
                    || s.starts_with(" и ")
                    || s.starts_with(" and ")
            })
        })
        && !start.contains('.')
    {
        return (traits, Some(start), rest.trim());
    }
    (traits, None, body)
}

// Measure with the same font, device scale and wrap rules used to draw.
pub(super) fn measure(
    dc: HDC,
    text: &str,
    size: i32,
    weight: u32,
    width: i32,
) -> io::Result<(i32, i32)> {
    if text.is_empty() {
        return Ok((0, 0));
    }
    let chars: Vec<_> = text.encode_utf16().collect();
    let mut bounds = scaled(rect(0, 0, width, 0));
    // SAFETY: DT_CALCRECT only measures the supplied UTF-16 slice in this DC.
    with_font(dc, size, weight, || unsafe {
        DrawTextW(
            dc,
            chars.as_ptr(),
            chars.len() as i32,
            &mut bounds,
            DT_NOPREFIX | DT_WORDBREAK | windows_sys::Win32::Graphics::Gdi::DT_CALCRECT,
        );
    })?;
    let ceil = |n| (n + SCALE - 1) / SCALE;
    Ok((ceil(bounds.right), ceil(bounds.bottom)))
}

pub(super) fn fit(
    dc: HDC,
    text: &str,
    weight: u32,
    width: i32,
    height: i32,
    max: i32,
) -> io::Result<(i32, i32)> {
    for size in (11..=max).rev() {
        let (w, h) = measure(dc, text, size, weight, width)?;
        if w <= width && h <= height {
            return Ok((size, h));
        }
    }
    Ok((11, height.max(0)))
}

fn diamond(dc: HDC, x: i32, y: i32, r: i32, c: Color32) -> io::Result<()> {
    enamel(
        dc,
        rect(x - r, y - r, x + r, y + r),
        r,
        tint(c, Color32::WHITE, 40),
        c,
    )
}

struct Tag<'a> {
    label: &'a str,
    width: i32,
}

fn tag_rows<'a>(dc: HDC, traits: &[&'a str], size: i32) -> io::Result<Vec<Vec<Tag<'a>>>> {
    let mut rows: Vec<Vec<Tag<'a>>> = Vec::new();
    let mut used = 0;
    for &label in traits {
        let width = measure(dc, label, size, FW_SEMIBOLD, WIDTH)?.0 + 24;
        if used == 0 || used + width > WIDTH {
            rows.push(Vec::new());
            used = 0;
        }
        rows.last_mut().unwrap().push(Tag { label, width });
        used += width + 6;
    }
    Ok(rows)
}

fn draw_tags(dc: HDC, rows: &[Vec<Tag<'_>>], mut y: i32, size: i32) -> io::Result<()> {
    for row in rows {
        let width = row.iter().map(|t| t.width + 6).sum::<i32>() - 6;
        let mut x = (FACE_W - width) / 2;
        for tag in row {
            let right = x + tag.width;
            enamel(
                dc,
                rect(x, y, right, y + 25),
                6,
                tint(BODY, GREEN, 53),
                tint(BODY, GREEN, 30),
            )?;
            enamel(
                dc,
                rect(x + 1, y + 1, right - 1, y + 24),
                5,
                tint(BODY, GREEN, 17),
                tint(BODY, GREEN, 9),
            )?;
            diamond(dc, x + 10, y + 13, 3, GREEN)?;
            draw_text(
                dc,
                tag.label,
                rect(x + 14, y, right - 4, y + 25),
                size,
                FW_SEMIBOLD,
                ink(GREEN),
            )?;
            x = right + 6;
        }
        y += 30;
    }
    Ok(())
}

fn artwork(
    canvas: &mut BitmapDc,
    art: Option<&[u8]>,
    name: &str,
    title_top: i32,
) -> io::Result<()> {
    let dc = canvas.mem;
    let end = (title_top + 22).min(FACE_W - 16);
    let bounds = rect(2, 2, FACE_W - 2, end);
    clipped(dc, cut_region(bounds, 10), || {
        if art.is_some_and(|p| {
            blit(
                dc,
                p,
                [ART_SIDE as i32; 2],
                rect(2, -27, FACE_W - 2, FACE_W - 31),
            )
        }) {
            return Ok(());
        }
        fill(dc, &bounds, ink(INDIGO))?;
        draw_text(
            dc,
            &name.chars().take(1).collect::<String>(),
            rect(0, 16, FACE_W, title_top),
            64,
            FW_SEMIBOLD,
            ink(LIGHT),
        )
    })?;
    // Fade the full-width illustration behind the title without stretching it.
    let stride = (FACE_W * SCALE) as usize;
    let inset = (2 * SCALE) as usize;
    let fade = (end.min(84) * SCALE) as usize;
    let bottom = (end * SCALE) as usize;
    let pixels = canvas.pixels()?;
    for (i, row) in pixels[..bottom * stride]
        .rchunks_exact_mut(stride)
        .take(fade)
        .enumerate()
    {
        let t = i as f32 / fade as f32;
        let opacity = (255. * t * t * (3. - 2. * t)) as u32;
        for pixel in &mut row[inset..stride - inset] {
            for (v, bg) in pixel.iter_mut().zip([BODY.b(), BODY.g(), BODY.r()]) {
                *v = ((u32::from(*v) * opacity + u32::from(bg) * (255 - opacity)) / 255) as u8;
            }
        }
    }
    Ok(())
}

fn heart(dc: HDC, x: i32, y: i32) -> io::Result<()> {
    let red = Color32::from_rgb(247, 100, 120);
    for dx in [-5, 5] {
        rounded(dc, &rect(x + dx - 6, y - 8, x + dx + 6, y + 4), 6, ink(red))?;
    }
    let lower = rect(x - 10, y - 10, x + 10, y + 10);
    clipped(dc, cut_region(lower, 10), || {
        fill(dc, &rect(x - 10, y, x + 10, y + 10), ink(red))
    })?;
    rounded(
        dc,
        &rect(x - 8, y - 6, x - 4, y - 3),
        2,
        ink(tint(red, Color32::WHITE, 62)),
    )
}

fn stats(dc: HDC, card: &CardFace, center: i32) -> io::Result<()> {
    let tribe = crate::i18n::tribe(&card.tribe);
    let inset = if let Some((attack, health)) = card.stats {
        swords(dc, 25, center, 11)?;
        heart(dc, FACE_W - 25, center)?;
        for (x, n, col) in [(51, attack, LIGHT), (FACE_W - 51, health, WARN)] {
            let s = n.to_string();
            let (size, _) = fit(dc, &s, FW_SEMIBOLD, 34, 38, 24)?;
            draw_text(
                dc,
                &s,
                rect(x - 17, center - 20, x + 17, center + 20),
                size,
                FW_SEMIBOLD,
                ink(col),
            )?;
        }
        69
    } else {
        diamond(dc, 34, center, 4, BRASS)?;
        diamond(dc, FACE_W - 34, center, 4, BRASS)?;
        44
    };
    let (size, _) = fit(dc, &tribe, FW_SEMIBOLD, FACE_W - 2 * inset, 38, 16)?;
    draw_label(
        dc,
        &tribe,
        rect(inset, center - 20, FACE_W - inset, center + 20),
        size,
        FW_SEMIBOLD,
        ink(TEXT),
        DT_WORDBREAK,
    )
}

fn panel(dc: HDC, h: i32, background: Color32) -> io::Result<()> {
    fill(dc, &rect(0, 0, FACE_W, h), ink(BACKGROUND))?;
    enamel(dc, rect(0, 0, FACE_W, h), 12, LIGHT, tint(BRASS, INK, 45))?;
    enamel(
        dc,
        rect(1, 1, FACE_W - 1, h - 1),
        11,
        background,
        background,
    )
}

pub(crate) fn render_face(card: &CardFace, art: Option<&[u8]>) -> io::Result<crate::art::Preview> {
    // Reuse the scratch DIB after resolving the portrait. Only the occupied
    // rows of either panel are kept in the texture.
    const MAX_H: i32 = 384;
    let mut canvas = BitmapDc::new(FACE_W * SCALE, MAX_H * SCALE)?;
    let dc = canvas.mem;
    let (traits, trigger, body) = rules(&card.text);
    let tag_size = if traits.len() > 2 { 13 } else { 15 };
    let rows = tag_rows(dc, &traits, tag_size)?;
    let tag_h = rows.len() as i32 * 30;
    let sentence;
    let body = if trigger.is_some()
        && let Some(first) = body.chars().next()
        && first.is_lowercase()
    {
        sentence = format!("{}{}", first.to_uppercase(), &body[first.len_utf8()..]);
        &sentence
    } else {
        body
    };
    let divider = 166;
    let (title_size, title_h) = fit(dc, &card.name, FW_SEMIBOLD, WIDTH, 52, 21)?;
    let title_top = divider - title_h - 8;
    let card_h = divider + 48 + tag_h;
    panel(dc, card_h, BODY)?;
    artwork(&mut canvas, art, &card.name, divider - 22)?;

    // Tier and spell cost sit on opposite sides of the illustration.
    enamel(dc, rect(12, 11, 61, 45), 8, LIGHT, BRASS)?;
    enamel(dc, rect(13, 12, 60, 44), 7, INDIGO, INK)?;
    draw_text(
        dc,
        &format!("T{}", card.tier),
        rect(13, 11, 60, 44),
        19,
        FW_SEMIBOLD,
        ink(LIGHT),
    )?;
    if let Some(price) = card.price {
        let accent = if card.health_price { WARN } else { LIGHT };
        rounded(dc, &rect(240, 10, 277, 47), 19, ink(accent))?;
        rounded(dc, &rect(242, 12, 275, 45), 17, ink(tint(INK, accent, 18)))?;
        draw_text(
            dc,
            &price.to_string(),
            rect(241, 9, 276, 46),
            21,
            FW_SEMIBOLD,
            ink(accent),
        )?;
    }
    draw_label(
        dc,
        &card.name,
        rect(16, title_top - 1, FACE_W - 16, divider - 8),
        title_size,
        FW_SEMIBOLD,
        ink(TEXT),
        DT_WORDBREAK,
    )?;
    for (l, r) in [(17, MID - 9), (MID + 9, FACE_W - 17)] {
        fill(
            dc,
            &rect(l, divider, r, divider + 1),
            ink(tint(BODY, BRASS, 65)),
        )?;
    }
    diamond(dc, MID, divider, 5, LIGHT)?;
    stats(dc, card, divider + 23)?;
    draw_tags(dc, &rows, divider + 43, tag_size)?;
    let mut pixels = vec![0u8; (FACE_W * card_h * 4) as usize];
    resolve(
        canvas.pixels()?,
        pixels.as_chunks_mut::<4>().0,
        FACE_W as usize,
        12,
    );
    let mut effect_h = 0;
    if !body.is_empty() || trigger.is_some() {
        let heading = trigger.unwrap_or(tr!("Эффект", "Effect"));
        let (size, h) = fit(dc, heading, FW_BOLD, WIDTH, 64, 18)?;
        let top = h + 24;
        let (body_size, body_h) = fit(dc, body, FW_SEMIBOLD, WIDTH, MAX_H - top - 16, 18)?;
        effect_h = top + body_h + 16;
        panel(dc, effect_h, INK)?;
        draw_label(
            dc,
            heading,
            rect(16, 14, FACE_W - 16, 14 + h),
            size,
            FW_BOLD,
            ink(LIGHT),
            DT_WORDBREAK,
        )?;
        draw_label(
            dc,
            body,
            rect(16, top, FACE_W - 16, top + body_h + 1),
            body_size,
            FW_SEMIBOLD,
            ink(TEXT),
            DT_WORDBREAK,
        )?;
        let start = pixels.len();
        pixels.resize(start + (FACE_W * effect_h * 4) as usize, 0);
        resolve(
            canvas.pixels()?,
            pixels[start..].as_chunks_mut::<4>().0,
            FACE_W as usize,
            12,
        );
    }
    Ok(crate::art::Preview {
        pixels,
        card_h,
        effect_h,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn standalone_keywords_and_triggers_leave_the_actual_effect_intact() {
        assert_eq!(
            rules("Стойкость Когда это существо атакуют"),
            (vec!["Стойкость"], None, "Когда это существо атакуют")
        );
        assert_eq!(
            rules("Провокация Божественный щит Предсмертный хрип: вы получаете карту."),
            (
                vec!["Провокация", "Божественный щит"],
                Some("Предсмертный хрип"),
                "вы получаете карту."
            )
        );
        assert_eq!(
            rules("Divine Shield, Windfury Rally: Remove Taunt."),
            (
                vec!["Divine Shield", "Windfury"],
                Some("Rally"),
                "Remove Taunt."
            )
        );
        assert_eq!(
            rules("Magnetic. Divine Shield Taunt"),
            (vec!["Magnetic", "Divine Shield", "Taunt"], None, "")
        );
        for line in [
            "Ваши «Предсмертные хрипы» срабатывают еще раз.",
            "Выберите эффект: +1/+1.",
            "Taunting",
            "",
        ] {
            assert_eq!(rules(line), (vec![], None, line));
        }
    }
}
