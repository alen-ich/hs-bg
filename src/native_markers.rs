use crate::hud::tint;
use eframe::egui::Color32;
use std::{io, ptr, sync::Arc};

use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT, SIZE},
    Graphics::Gdi::{
        ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS,
        CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreateRoundRectRgn,
        CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DT_CENTER,
        DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, DeleteDC,
        DeleteObject, DrawTextW, FW_NORMAL, FW_SEMIBOLD, FillRect, FillRgn, GetDC, HALFTONE,
        HBITMAP, HDC, HGDIOBJ, OUT_DEFAULT_PRECIS, ReleaseDC, SRCCOPY, SelectObject, SetBkMode,
        SetBrushOrgEx, SetStretchBltMode, SetTextColor, StretchDIBits, TRANSPARENT,
    },
    UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, SW_HIDE, SW_SHOWNOACTIVATE, ShowWindow, ULW_COLORKEY,
        UpdateLayeredWindow, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_EX_TRANSPARENT, WS_POPUP,
    },
};

use crate::{
    art::ART_SIDE,
    hud::ornament::{BRASS, INDIGO, INK, LIGHT},
    spatial::{Accent, Marker},
};

// Four widgets, one preview, two move labels and seven solo opponent tags.
const MAX_MARKERS: usize = 14;
const MAX_WIDTH: i32 = 360;
const MAX_HEIGHT: i32 = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Icon {
    pub(crate) id: Option<String>,
    pub(crate) face: Option<Arc<crate::art::Preview>>,
    pub(crate) name: String,
    pub(crate) status: String,
    pub(crate) finish: Option<&'static str>,
    pub(crate) effects: Vec<&'static str>,
    pub(crate) initials: String,
    pub(crate) bitmap: Option<Arc<[u8]>>,
    pub(crate) accent: Accent,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Odds {
        values: [u32; 3],
        partial: bool,
        impact: [crate::battle::Impact; 2],
    },
    Standard,
    Pinned {
        filled: usize,
        total: usize,
    },
    Scout,
    Zoom,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MarkerSpec {
    pub(crate) kind: Kind,
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) marker: Marker,
    pub(crate) icons: Vec<Icon>,
}

struct Caption {
    jewels: bool,
    title: (RECT, i32),
    detail: Option<(RECT, i32)>,
}

impl Caption {
    fn layout(w: i32, h: i32, title: &str, detail: &str) -> Self {
        let two = !detail.is_empty();
        let inset = (h / 10).clamp(2, 7);
        let gap = if two { 2 } else { 0 };
        let split = if two { h / 2 } else { h - inset };
        // Negative GDI font heights specify the em, not the full line box.
        // Leave room for ascenders and descenders in both Segoe UI weights.
        let title_em = if two {
            ((split - inset) * 3 / 4).clamp(10, 19)
        } else {
            (h * 45 / 100).clamp(11, 18)
        };
        let detail_em = ((h - inset - split - gap) * 3 / 4).clamp(10, 17);
        let estimate = |text: &str, em: i32| text.chars().count() as i32 * em * 3 / 4;
        let jewels =
            w >= 132 && estimate(title, title_em).max(estimate(detail, detail_em)) <= w - 32;
        let pad = if jewels { 16 } else { (w / 12).clamp(5, 10) };
        let line = |top, bottom, text: &str, em: i32| {
            // Keep short labels consistent. Allow modest downscaling for long
            // translations before DrawTextW resorts to an ellipsis.
            let min = (em - 3).max(10);
            let size = (min..=em)
                .rev()
                .find(|&n| estimate(text, n) <= w - 2 * pad)
                .unwrap_or(min);
            (
                RECT {
                    left: pad,
                    top,
                    right: w - pad,
                    bottom,
                },
                size,
            )
        };
        Self {
            jewels,
            title: line(inset, split, title, title_em),
            detail: two.then(|| line(split + gap, h - inset, detail, detail_em)),
        }
    }
}

impl MarkerSpec {
    pub(crate) fn valid(&self) -> bool {
        match self.kind {
            Kind::Odds { values, .. } => {
                (300..=660).contains(&self.width)
                    && (52..=82).contains(&self.height)
                    && self.icons.is_empty()
                    && values.iter().all(|n| *n <= 100)
                    && values.iter().sum::<u32>() == 100
            }
            Kind::Standard => {
                (20..=MAX_WIDTH).contains(&self.width)
                    && (20..=MAX_HEIGHT).contains(&self.height)
                    && (self.icons.is_empty()
                        || (self.icons.len() <= 7 && self.height >= 76 && self.width >= 210))
            }
            Kind::Pinned { filled, total } => {
                filled <= total
                    && (300..=800).contains(&self.width)
                    && (150..=210).contains(&self.height)
                    && self.icons.len() <= 7
            }
            Kind::Scout => {
                (320..=1120).contains(&self.width)
                    && (1..=7).contains(&self.icons.len())
                    && self.icons.iter().all(|i| i.effects.len() <= 10)
                    && self.height == scout_height(self.width, &self.icons)
            }
            Kind::Zoom => {
                (220..=310).contains(&self.width)
                    && (240..=450).contains(&self.height)
                    && self.icons.len() == 1
            }
        }
    }

    fn side_jewels(&self) -> bool {
        self.kind == Kind::Standard && self.icons.is_empty() && self.caption().jewels
    }

    fn caption(&self) -> Caption {
        Caption::layout(
            self.width,
            self.height,
            &self.marker.title,
            &self.marker.detail,
        )
    }

    // GDI and cursor hit testing share the same integer pixel boundaries.
    fn tile(&self, i: usize) -> RECT {
        let edge = |k: usize| 7 + (self.width - 14) * k as i32 / self.icons.len() as i32;
        RECT {
            left: edge(i) + 1,
            right: edge(i + 1) - 1,
            top: 38,
            bottom: self.height - 5,
        }
    }

    pub(crate) fn hovered(&self, [x, y]: [i32; 2]) -> Option<&Icon> {
        if !matches!(self.kind, Kind::Pinned { .. }) {
            return None;
        }
        let (x, y) = (x - self.x, y - self.y);
        self.icons.iter().enumerate().find_map(|(i, icon)| {
            let r = self.tile(i);
            ((r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y)).then_some(icon)
        })
    }
}

#[derive(Default)]
pub(crate) struct NativeMarkers {
    windows: Vec<MarkerWindow>,
}

impl NativeMarkers {
    pub(crate) fn sync(&mut self, specs: &[MarkerSpec]) -> io::Result<()> {
        if specs.len() > MAX_MARKERS || specs.iter().any(|s| !s.valid()) {
            self.hide();
            return Err(io::Error::other("Invalid marker dimensions"));
        }
        let result = self.sync_inner(specs);
        if result.is_err() {
            self.hide();
        }
        result
    }

    fn sync_inner(&mut self, specs: &[MarkerSpec]) -> io::Result<()> {
        while self.windows.len() < specs.len() {
            self.windows.push(MarkerWindow::new()?);
        }
        for (window, spec) in self.windows.iter_mut().zip(specs) {
            window.update(spec)?;
        }
        for window in self.windows.iter_mut().skip(specs.len()) {
            window.hide();
        }
        Ok(())
    }

    pub(crate) fn hide(&mut self) {
        for window in &mut self.windows {
            window.hide();
        }
    }
}

struct MarkerWindow {
    hwnd: HWND,
    visible: bool,
    last: Option<MarkerSpec>,
}

impl MarkerWindow {
    fn new() -> io::Result<Self> {
        // A standard STATIC top-level popup. The bitmap is supplied directly
        // by UpdateLayeredWindow, not by eframe or an OpenGL swapchain.
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let title: Vec<u16> = "BG shop label\0".encode_utf16().collect();
        // SAFETY: All pointers refer to live UTF-16 strings and the HWND is
        // created/destroyed on the overlay's UI thread.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST,
                class.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            )
        };
        if hwnd.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            hwnd,
            visible: false,
            last: None,
        })
    }

    fn update(&mut self, spec: &MarkerSpec) -> io::Result<()> {
        if self.last.as_ref() != Some(spec) {
            self.render(spec)?;
            self.last = Some(spec.clone());
        }
        if !self.visible {
            // SAFETY: The window never accepts activation, and is click-through.
            unsafe {
                ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            self.visible = true;
        }
        Ok(())
    }

    fn paint(spec: &MarkerSpec) -> io::Result<(BitmapDc, u32)> {
        if !spec.valid() {
            return Err(io::Error::other("Invalid marker dimensions"));
        }
        let dc = BitmapDc::new(spec.width, spec.height)?;
        let outer = RECT {
            left: 0,
            top: 0,
            right: spec.width,
            bottom: spec.height,
        };
        let accent = spec.marker.accent.color();
        let primary =
            spec.marker.accent == Accent::Buy && spec.width <= 165 && spec.icons.is_empty();
        let key = rgb(255, 0, 249);
        fill(dc.mem, &outer, key)?;
        let title = if primary {
            crate::hud::BACKGROUND
        } else {
            accent
        };
        let detail = if primary {
            crate::hud::SURFACE
        } else {
            crate::hud::TEXT
        };
        paint_plate(dc.mem, spec, primary)?;
        if let Kind::Odds {
            values,
            partial,
            impact,
        } = spec.kind
        {
            let colors = [crate::hud::GREEN, crate::hud::MUTED, crate::hud::WARN];
            let mut share = 0;
            let width = spec.width - 20;
            let tag = (spec.width / 7).clamp(50, 86);
            let split = (spec.height - 8) / 2;
            let compact = spec.width < 470;
            for (i, target) in [tr!("Врагу", "To them"), tr!("Нам", "To us")]
                .into_iter()
                .enumerate()
            {
                draw_text(
                    dc.mem,
                    &impact[i].label(target, compact),
                    RECT {
                        left: 5 + (spec.width - 10) * i as i32 / 2,
                        right: 5 + (spec.width - 10) * (i + 1) as i32 / 2,
                        top: split + 1,
                        bottom: spec.height - 9,
                    },
                    (spec.width / 45).clamp(11, 15),
                    FW_SEMIBOLD,
                    ink(crate::hud::TEXT),
                )?;
            }
            let font = ((spec.width - tag) / 31).clamp(11, 18);
            draw_text(
                dc.mem,
                &spec.marker.title,
                RECT {
                    left: 3,
                    top: 1,
                    right: tag,
                    bottom: split + 2,
                },
                font,
                FW_SEMIBOLD,
                ink(crate::hud::GOLD),
            )?;
            for (i, amount) in values.into_iter().enumerate() {
                let col = ink(colors[i]);
                let name = if spec.width < 390 {
                    [tr!("Поб.", "Win"), tr!("Нич.", "Tie"), tr!("Пор.", "Loss")][i]
                } else {
                    [
                        tr!("Победа", "Win"),
                        tr!("Ничья", "Tie"),
                        tr!("Поражение", "Loss"),
                    ][i]
                };
                let pct = if partial { "≈" } else { "" };
                let label = if spec.width < 420 {
                    format!("{name} {pct}{amount}%")
                } else {
                    format!("{name}  {pct}{amount}%")
                };
                let pos = i as i32;
                draw_text(
                    dc.mem,
                    &label,
                    RECT {
                        left: tag + (spec.width - tag) * pos / 3,
                        top: 1,
                        right: tag + (spec.width - tag) * (pos + 1) / 3,
                        bottom: split + 2,
                    },
                    font,
                    FW_SEMIBOLD,
                    col,
                )?;
                let left = 10 + share * width / 100;
                share += amount as i32;
                let right = 10 + share * width / 100;
                if right > left {
                    fill(
                        dc.mem,
                        &RECT {
                            left,
                            right,
                            top: spec.height - 8,
                            bottom: spec.height - 5,
                        },
                        col,
                    )?;
                }
            }
        } else if spec.kind == Kind::Scout {
            paint_scout(dc.mem, spec)?;
        } else if spec.kind == Kind::Zoom
            || (matches!(spec.kind, Kind::Pinned { .. }) && !spec.icons.is_empty())
        {
            paint_cards(dc.mem, spec)?;
        } else if !spec.icons.is_empty() {
            paint_strip(dc.mem, spec)?;
        } else {
            let caption = spec.caption();
            let (rect, em) = caption.title;
            draw_text(
                dc.mem,
                &spec.marker.title,
                rect,
                em,
                FW_SEMIBOLD,
                ink(title),
            )?;
            if let Some((rect, em)) = caption.detail {
                draw_text(
                    dc.mem,
                    &spec.marker.detail,
                    rect,
                    em,
                    FW_NORMAL,
                    ink(detail),
                )?;
            }
        }
        Ok((dc, key))
    }

    fn render(&self, spec: &MarkerSpec) -> io::Result<()> {
        let (dc, key) = Self::paint(spec)?;
        let destination = POINT {
            x: spec.x,
            y: spec.y,
        };
        let source = POINT { x: 0, y: 0 };
        let size = SIZE {
            cx: spec.width,
            cy: spec.height,
        };
        // SAFETY: The bitmap and DC live through this call. Only the exact
        // corner key is transparent. GDI text and portraits stay opaque.
        let ok = unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                dc.screen,
                &destination,
                &size,
                dc.mem,
                &source,
                key,
                ptr::null(),
                ULW_COLORKEY,
            )
        };
        if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    fn hide(&mut self) {
        if self.visible {
            // SAFETY: The HWND belongs to this object and GUI thread.
            unsafe {
                ShowWindow(self.hwnd, SW_HIDE);
            }
            self.visible = false;
        }
    }
}
impl Drop for MarkerWindow {
    fn drop(&mut self) {
        // SAFETY: The HWND is owned by this object.
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
}

struct BitmapDc {
    screen: HDC,
    mem: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
}
impl BitmapDc {
    fn new(width: i32, height: i32) -> io::Result<Self> {
        // SAFETY: Each allocated resource is released on all failure paths;
        // success transfers ownership to BitmapDc's Drop implementation.
        unsafe {
            let screen = GetDC(ptr::null_mut());
            if screen.is_null() {
                return Err(io::Error::other("GetDC failed"));
            }
            let mem = CreateCompatibleDC(screen);
            if mem.is_null() {
                ReleaseDC(ptr::null_mut(), screen);
                return Err(io::Error::other("CreateCompatibleDC failed"));
            }
            let bitmap = CreateCompatibleBitmap(screen, width, height);
            if bitmap.is_null() {
                DeleteDC(mem);
                ReleaseDC(ptr::null_mut(), screen);
                return Err(io::Error::other("CreateCompatibleBitmap failed"));
            }
            let previous = SelectObject(mem, bitmap);
            if previous.is_null() || previous as isize == -1 {
                DeleteObject(bitmap);
                DeleteDC(mem);
                ReleaseDC(ptr::null_mut(), screen);
                return Err(io::Error::other("SelectObject bitmap failed"));
            }
            Ok(Self {
                screen,
                mem,
                bitmap,
                previous,
            })
        }
    }
}
impl Drop for BitmapDc {
    fn drop(&mut self) {
        // SAFETY: Restore the original selected object before deleting the owned bitmap.
        unsafe {
            SelectObject(self.mem, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.mem);
            ReleaseDC(ptr::null_mut(), self.screen);
        }
    }
}

fn rgb(r: u8, g: u8, b: u8) -> u32 {
    u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16)
}

fn ink(c: eframe::egui::Color32) -> u32 {
    rgb(c.r(), c.g(), c.b())
}

fn rounded(dc: HDC, rect: &RECT, radius: i32, color: u32) -> io::Result<()> {
    // SAFETY: FillRgn uses the two owned GDI resources synchronously.
    // Neither is selected into the DC or retained by the window.
    unsafe {
        let region = CreateRoundRectRgn(
            rect.left,
            rect.top,
            rect.right + 1,
            rect.bottom + 1,
            radius * 2,
            radius * 2,
        );
        if region.is_null() {
            return Err(io::Error::other("CreateRoundRectRgn failed"));
        }
        let brush = CreateSolidBrush(color);
        if brush.is_null() {
            DeleteObject(region);
            return Err(io::Error::other("CreateSolidBrush failed"));
        }
        let ok = FillRgn(dc, region, brush);
        DeleteObject(brush);
        DeleteObject(region);
        if ok == 0 {
            return Err(io::Error::other("FillRgn failed"));
        }
    }
    Ok(())
}
fn fill(dc: HDC, rect: &RECT, color: u32) -> io::Result<()> {
    // SAFETY: A local brush lives until synchronous FillRect returns.
    unsafe {
        let brush = CreateSolidBrush(color);
        if brush.is_null() {
            return Err(io::Error::other("CreateSolidBrush failed"));
        }
        let result = FillRect(dc, rect, brush);
        DeleteObject(brush);
        if result == 0 {
            Err(io::Error::other("FillRect failed"))
        } else {
            Ok(())
        }
    }
}

// Install a temporary owned region on the bitmap DC. Restore the previous
// selection even when the painter fails (e.g. on a missing font).
fn clipped(
    dc: HDC,
    region: windows_sys::Win32::Graphics::Gdi::HRGN,
    paint: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    use windows_sys::Win32::Graphics::Gdi::{RestoreDC, SaveDC, SelectClipRgn};
    if region.is_null() {
        return Err(io::Error::other("Invalid marker region"));
    }
    // SAFETY: The selection copies the region. This helper owns and frees the
    // original and restores the same live memory DC on all return paths.
    unsafe {
        let saved = SaveDC(dc);
        let ok = saved != 0 && SelectClipRgn(dc, region) != 0;
        DeleteObject(region);
        let result = if ok {
            paint()
        } else {
            Err(io::Error::other("Could not clip marker"))
        };
        if saved != 0 && RestoreDC(dc, saved) == 0 {
            return Err(io::Error::other("Could not restore marker DC"));
        }
        result
    }
}

fn enamel(dc: HDC, bounds: RECT, cut: i32, top: Color32, bottom: Color32) -> io::Result<()> {
    use windows_sys::Win32::Graphics::Gdi::{
        CreatePolygonRgn, GRADIENT_FILL_RECT_V, GRADIENT_RECT, GdiGradientFill, TRIVERTEX, WINDING,
    };
    let RECT {
        left: l,
        top: t,
        right: r,
        bottom: b,
    } = bounds;
    let d = cut.min((r - l) / 2).min((b - t) / 2);
    let shape = [
        (l + d, t),
        (r - d, t),
        (r, t + d),
        (r, b - d),
        (r - d, b),
        (l + d, b),
        (l, b - d),
        (l, t + d),
    ]
    .map(|(x, y)| POINT { x, y });
    let vertex = |x, y, c: Color32| TRIVERTEX {
        x,
        y,
        Red: u16::from(c.r()) << 8,
        Green: u16::from(c.g()) << 8,
        Blue: u16::from(c.b()) << 8,
        Alpha: 0,
    };
    let points = [vertex(l, t, top), vertex(r, b, bottom)];
    let mesh = GRADIENT_RECT {
        UpperLeft: 0,
        LowerRight: 1,
    };
    // SAFETY: The point array lives for the synchronous region creation.
    let region = unsafe { CreatePolygonRgn(shape.as_ptr(), shape.len() as i32, WINDING) };
    clipped(dc, region, || {
        // SAFETY: Both indices refer to the two stack vertices for this draw.
        let ok = unsafe {
            GdiGradientFill(
                dc,
                points.as_ptr(),
                2,
                ptr::from_ref(&mesh).cast(),
                1,
                GRADIENT_FILL_RECT_V,
            )
        };
        if ok == 0 {
            fill(dc, &bounds, ink(tint(top, bottom, 50)))
        } else {
            Ok(())
        }
    })
}

fn paint_plate(dc: HDC, spec: &MarkerSpec, primary: bool) -> io::Result<()> {
    let (w, h) = (spec.width, spec.height);
    let r = |d| RECT {
        left: d,
        top: d,
        right: w - d,
        bottom: h - d,
    };
    let cut = (h / 4).clamp(4, 13);
    let accent = spec.marker.accent.color();
    let brass = matches!(
        spec.kind,
        Kind::Pinned { .. } | Kind::Scout | Kind::Odds { .. }
    );
    let edge = if brass {
        BRASS
    } else {
        tint(INDIGO, accent, 62)
    };
    enamel(
        dc,
        r(0),
        cut,
        if primary { INK } else { tint(edge, LIGHT, 24) },
        tint(INK, edge, 59),
    )?;
    let inset = if primary { 2 } else { 1 };
    if primary {
        enamel(
            dc,
            r(inset),
            cut - 1,
            tint(accent, crate::hud::TEXT, 23),
            tint(accent, INDIGO, 14),
        )?;
    } else {
        let top = if brass {
            INDIGO
        } else {
            tint(INDIGO, accent, 9)
        };
        enamel(dc, r(inset), cut - 1, top, INK)?;
    }
    if spec.side_jewels() {
        for x in [6, w - 6] {
            enamel(
                dc,
                RECT {
                    left: x - 3,
                    right: x + 3,
                    top: h / 2 - 4,
                    bottom: h / 2 + 4,
                },
                3,
                if primary { INK } else { accent },
                if primary { INDIGO } else { edge },
            )?;
        }
    }
    if brass {
        let center = w / 2;
        let y = if matches!(spec.kind, Kind::Odds { .. }) {
            1
        } else {
            2
        };
        for x in [center - 42, center + 6] {
            fill(
                dc,
                &RECT {
                    left: x,
                    right: x + 36,
                    top: y,
                    bottom: y + 1,
                },
                ink(edge),
            )?;
        }
        enamel(
            dc,
            RECT {
                left: center - 4,
                right: center + 4,
                top: 0,
                bottom: 7,
            },
            3,
            LIGHT,
            BRASS,
        )?;
    }
    Ok(())
}

fn paint_strip(dc: HDC, spec: &MarkerSpec) -> io::Result<()> {
    let w = spec.width;
    let h = spec.height;
    let n = spec.icons.len() as i32;
    let size = ((w - 12) / n - 5).min(h - 49).min(43);
    let start = (w - n * (size + 5) + 5) / 2;
    let y = (h - size) / 2 + 1;
    draw_text(
        dc,
        &spec.marker.title,
        RECT {
            left: 5,
            right: w - 5,
            top: 1,
            bottom: y - 1,
        },
        17,
        FW_SEMIBOLD,
        ink(spec.marker.accent.color()),
    )?;
    draw_text(
        dc,
        &spec.marker.detail,
        RECT {
            left: 5,
            right: w - 5,
            top: y + size + 1,
            bottom: h - 1,
        },
        15,
        FW_NORMAL,
        ink(crate::hud::TEXT),
    )?;
    for (i, item) in spec.icons.iter().enumerate() {
        let x = start + (size + 5) * i as i32;
        paint_icon(dc, item, x, y, size)?;
    }
    Ok(())
}

const FACE_W: i32 = 288;
const FACE_H: i32 = 396;
pub(crate) const FACE_SIZE: [usize; 2] = [FACE_W as usize, FACE_H as usize];

fn dib_format(w: i32, h: i32) -> BITMAPINFO {
    // SAFETY: BITMAPINFO contains only integer fields and a color table.
    let mut format: BITMAPINFO = unsafe { std::mem::zeroed() };
    format.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    format.bmiHeader.biWidth = w;
    format.bmiHeader.biHeight = -h;
    format.bmiHeader.biPlanes = 1;
    format.bmiHeader.biBitCount = 32;
    format.bmiHeader.biCompression = BI_RGB;
    format
}
fn blit(dc: HDC, pixels: &[u8], [w, h]: [i32; 2], r: RECT) -> bool {
    if !(1..=512).contains(&w) || !(1..=512).contains(&h) || pixels.len() != (w * h * 4) as usize {
        return false;
    }
    let format = dib_format(w, h);
    // SAFETY: The checked top-down 32-bit buffer is live throughout the blit.
    unsafe {
        SetStretchBltMode(dc, HALFTONE);
        SetBrushOrgEx(dc, 0, 0, ptr::null_mut());
        StretchDIBits(
            dc,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            0,
            0,
            w,
            h,
            pixels.as_ptr().cast(),
            &format,
            DIB_RGB_COLORS,
            SRCCOPY,
        ) > 0
    }
}

// Render once on hover. Both the native popup and egui consume the same pixels.
pub(crate) fn render_face(
    card: &crate::hero_stats::CardFace,
    art: Option<&[u8]>,
) -> io::Result<Vec<u8>> {
    use windows_sys::Win32::Graphics::Gdi::{CreateEllipticRgn, GetDIBits, SelectClipRgn};
    let canvas = BitmapDc::new(FACE_W, FACE_H)?;
    let dc = canvas.mem;
    let r = |left, top, right, bottom| RECT {
        left,
        top,
        right,
        bottom,
    };
    let edge = rgb(52, 29, 21);
    let bronze = rgb(158, 94, 39);
    let gold = rgb(239, 189, 95);
    let light = rgb(255, 232, 170);
    let wood = rgb(91, 49, 31);
    let ink = rgb(50, 29, 18);
    let cream = rgb(248, 225, 178);
    let white = rgb(255, 248, 225);
    fill(dc, &r(0, 0, 288, 396), rgb(19, 23, 33))?;
    for (offset, color) in [(0, edge), (2, gold), (4, bronze), (8, wood), (11, edge)] {
        rounded(
            dc,
            &r(10 + offset, 7 + offset, 278 - offset, 388 - offset),
            25 - offset,
            color,
        )?;
    }
    rounded(dc, &r(24, 196, 264, 373), 13, cream)?;
    rounded(dc, &r(29, 200, 259, 368), 10, rgb(233, 204, 149))?;
    rounded(dc, &r(31, 201, 257, 366), 9, cream)?;
    for (d, color) in [(0, bronze), (4, light), (6, edge)] {
        rounded(dc, &r(39 + d, 13 + d, 249 - d, 223 - d), 105 - d, color)?;
    }
    // SAFETY: The clip is copied by SelectClipRgn and reset before drawing text.
    let clipped = unsafe {
        let ellipse = CreateEllipticRgn(48, 22, 240, 214);
        if ellipse.is_null() {
            false
        } else {
            let ok = SelectClipRgn(dc, ellipse) > 0;
            DeleteObject(ellipse);
            ok
        }
    };
    if clipped {
        let drawn = art.is_some_and(|p| blit(dc, p, [ART_SIDE as i32; 2], r(48, 22, 240, 214)));
        unsafe {
            SelectClipRgn(dc, ptr::null_mut());
        }
        if !drawn {
            draw_text(
                dc,
                &card.name.chars().take(1).collect::<String>(),
                r(56, 35, 232, 169),
                72,
                FW_SEMIBOLD,
                gold,
            )?;
        }
    }
    let badge = |x: i32, y: i32, color: u32, value: String, size: i32| -> io::Result<()> {
        for (d, tint) in [(0, edge), (2, light), (4, bronze), (6, color)] {
            rounded(
                dc,
                &r(x - 29 + d, y - 29 + d, x + 29 - d, y + 29 - d),
                29 - d,
                tint,
            )?;
        }
        draw_text(
            dc,
            &value,
            r(x - 26, y - 26, x + 26, y + 29),
            size,
            FW_SEMIBOLD,
            edge,
        )?;
        draw_text(
            dc,
            &value,
            r(x - 26, y - 29, x + 26, y + 26),
            size,
            FW_SEMIBOLD,
            white,
        )
    };
    badge(35, 36, rgb(103, 49, 154), format!("T{}", card.tier), 22)?;
    if let Some(price) = card.price {
        badge(
            253,
            36,
            if card.health_price {
                rgb(172, 35, 40)
            } else {
                rgb(171, 105, 8)
            },
            price.to_string(),
            27,
        )?;
    }
    for (d, color) in [(0, edge), (2, gold), (4, bronze), (6, rgb(87, 38, 29))] {
        rounded(dc, &r(5 + d, 174 + d, 283 - d, 230 - d), 13 - d, color)?;
    }
    let title_size = if card.name.chars().count() <= 21 {
        20
    } else {
        16
    };
    draw_label(
        dc,
        &card.name,
        r(16, 180, 272, 224),
        title_size,
        FW_SEMIBOLD,
        white,
        DT_WORDBREAK,
    )?;
    let length = card.text.chars().count();
    let font = if length > 102 {
        14
    } else if length > 78 {
        16
    } else if length > 54 {
        17
    } else {
        19
    };
    draw_label(
        dc,
        &card.text,
        r(37, 232, 251, 342),
        font,
        FW_SEMIBOLD,
        ink,
        DT_WORDBREAK,
    )?;
    let tribe = crate::i18n::tribe(&card.tribe);
    rounded(dc, &r(59, 344, 229, 379), 15, bronze)?;
    rounded(dc, &r(61, 346, 227, 377), 13, wood)?;
    draw_text(dc, &tribe, r(63, 346, 225, 377), 16, FW_SEMIBOLD, white)?;
    if let Some((attack, health)) = card.stats {
        badge(32, 361, rgb(183, 111, 8), attack.to_string(), 29)?;
        badge(256, 361, rgb(177, 38, 42), health.to_string(), 29)?;
    }
    let mut pixels = vec![0_u8; (FACE_W * FACE_H * 4) as usize];
    let mut format = dib_format(FACE_W, FACE_H);
    // SAFETY: Detach our bitmap before GetDIBits. The DC owns no references to
    // pixels, which holds exactly FACE_H rows at FACE_W * 4 bytes per row.
    let rows = unsafe {
        if SelectObject(dc, canvas.previous) != canvas.bitmap {
            return Err(io::Error::last_os_error());
        }
        GetDIBits(
            canvas.screen,
            canvas.bitmap,
            0,
            FACE_H as u32,
            pixels.as_mut_ptr().cast(),
            &mut format,
            DIB_RGB_COLORS,
        )
    };
    if rows != FACE_H {
        return Err(io::Error::other("Could not read card bitmap"));
    }
    Ok(pixels)
}

fn paint_icon(dc: HDC, item: &Icon, x: i32, y: i32, size: i32) -> io::Result<()> {
    let accent = item.accent.color();
    let edge = if item.finish.is_some() { LIGHT } else { accent };
    let badge = |d: i32| RECT {
        left: x + d,
        top: y + d,
        right: x + size - d,
        bottom: y + size - d,
    };
    let ring = if size >= 58 && item.finish.is_none() {
        3
    } else {
        2
    };
    rounded(dc, &badge(0), size / 2, ink(edge))?;
    rounded(dc, &badge(1), size / 2, ink(INK))?;
    let inner = badge(ring);
    // SAFETY: The returned region belongs to clipped and stays within this tile.
    let region = unsafe {
        windows_sys::Win32::Graphics::Gdi::CreateEllipticRgn(
            inner.left,
            inner.top,
            inner.right,
            inner.bottom,
        )
    };
    clipped(dc, region, || {
        if item
            .bitmap
            .as_ref()
            .is_some_and(|pixels| blit(dc, pixels, [ART_SIDE as i32; 2], inner))
        {
            return Ok(());
        }
        fill(dc, &inner, ink(INDIGO))?;
        draw_text(
            dc,
            &item.initials,
            inner,
            (size * 2 / 5).clamp(10, 42),
            FW_SEMIBOLD,
            ink(accent),
        )
    })?;
    if size >= 58 {
        enamel(
            dc,
            RECT {
                left: x + size / 2 - 5,
                right: x + size / 2 + 5,
                top: y + size - 8,
                bottom: y + size + 1,
            },
            4,
            tint(edge, Color32::WHITE, 50),
            edge,
        )?;
    }
    Ok(())
}

const SCOUT_HEADER: i32 = 36;

fn column_width(width: i32, icons: &[Icon]) -> i32 {
    (width - 14) / icons.len().max(1) as i32
}

fn scout_row_height(item: &Icon) -> i32 {
    (item.effects.len() as i32 * 19 + 6).max(52)
}

fn effect_height(column: i32, label: &str) -> i32 {
    if column < 152 && label.contains(' ') {
        37
    } else {
        22
    }
}

pub(crate) fn scout_height(width: i32, icons: &[Icon]) -> i32 {
    let col = column_width(width, icons);
    let content = if col < 118 {
        icons.iter().map(scout_row_height).sum()
    } else {
        let badges = icons
            .iter()
            .map(|i| i.effects.iter().map(|s| effect_height(col, s)).sum::<i32>())
            .max()
            .unwrap_or(0);
        155 + badges
    };
    SCOUT_HEADER + content + 8
}

fn paint_scout(dc: HDC, spec: &MarkerSpec) -> io::Result<()> {
    use crate::hud::{BACKGROUND, BLUE, GOLD, GREEN, MUTED, SURFACE, TEXT, tint};
    let col = column_width(spec.width, &spec.icons);
    let compact = col < 118;
    let bounds = |left, top, right, bottom| RECT {
        left,
        top,
        right,
        bottom,
    };
    draw_text(
        dc,
        &spec.marker.title,
        bounds(6, 1, spec.width - 6, SCOUT_HEADER - 1),
        if spec.width < 540 { 14 } else { 17 },
        FW_SEMIBOLD,
        ink(TEXT),
    )?;
    let mut top = SCOUT_HEADER;
    for (i, item) in spec.icons.iter().enumerate() {
        let mut tile = spec.tile(i);
        tile.top = top;
        if compact {
            top += scout_row_height(item);
            tile = bounds(7, tile.top, spec.width - 7, top - 3);
        }
        let (l, r, t) = (tile.left, tile.right, tile.top);
        let mid = (l + r) / 2;
        let base = if item.finish.is_some() {
            tint(SURFACE, GOLD, 9)
        } else {
            SURFACE
        };
        enamel(
            dc,
            tile,
            7,
            tint(base, if item.finish.is_some() { BRASS } else { INDIGO }, 27),
            INK,
        )?;
        let (x, y, side) = if compact {
            (l + 4, t + 3, 42)
        } else {
            (mid - 44, t + 5, 88)
        };
        paint_icon(dc, item, x, y, side)?;
        let (name, stats, band) = if compact {
            let split = r - 151;
            (
                bounds(l + 49, t + 1, split - 2, t + 30),
                bounds(
                    l + 49,
                    t + 29,
                    if item.finish.is_some() {
                        split - 58
                    } else {
                        split
                    },
                    t + 49,
                ),
                bounds(split - 58, t + 30, split - 2, t + 47),
            )
        } else {
            (
                bounds(l + 2, t + 94, r - 2, t + 132),
                bounds(l, t + 132, r, t + 154),
                bounds(x, y + side - 20, x + side, y + side),
            )
        };
        if let Some(label) = item.finish {
            rounded(dc, &band, 4, ink(GOLD))?;
            draw_text(
                dc,
                label,
                band,
                if compact { 11 } else { 14 },
                FW_SEMIBOLD,
                ink(BACKGROUND),
            )?;
        }
        draw_label(
            dc,
            &item.name,
            name,
            if compact { 12 } else { 14 },
            FW_SEMIBOLD,
            ink(TEXT),
            DT_WORDBREAK,
        )?;
        draw_text(
            dc,
            &item.status,
            stats,
            if compact { 12 } else { 16 },
            FW_SEMIBOLD,
            ink(TEXT),
        )?;
        let mut line = if compact { t + 2 } else { t + 155 };
        for &label in &item.effects {
            let accent = match label {
                "Божественный щит" | "Divine Shield" => GOLD,
                "Провокация" | "Taunt" => BLUE,
                "Яд" | "Venomous" | "Ядовитость" | "Poisonous" => GREEN,
                _ => MUTED,
            };
            let height = if compact {
                19
            } else {
                effect_height(col, label)
            };
            let badge = bounds(
                if compact { r - 150 } else { l + 3 },
                line,
                r - 3,
                line + height - 2,
            );
            rounded(dc, &badge, 5, ink(tint(base, accent, 13)))?;
            if height > 24 {
                draw_label(dc, label, badge, 13, FW_SEMIBOLD, ink(accent), DT_WORDBREAK)?;
            } else {
                draw_text(
                    dc,
                    label,
                    badge,
                    if compact { 12 } else { 13 },
                    FW_SEMIBOLD,
                    ink(accent),
                )?;
            }
            line += height;
        }
    }
    Ok(())
}

fn paint_cards(dc: HDC, spec: &MarkerSpec) -> io::Result<()> {
    use crate::hud::{MUTED, TEXT};
    let zoom = spec.kind == Kind::Zoom;
    if zoom && let Some(face) = &spec.icons[0].face {
        let scale = ((spec.width - 8) as f32 / FACE_W as f32)
            .min((spec.height - 30) as f32 / FACE_H as f32);
        let (w, h) = (
            (FACE_W as f32 * scale) as i32,
            (FACE_H as f32 * scale) as i32,
        );
        let left = (spec.width - w) / 2;
        if blit(
            dc,
            &face.pixels,
            [FACE_W, FACE_H],
            RECT {
                left,
                top: 4,
                right: left + w,
                bottom: 4 + h,
            },
        ) {
            return draw_text(
                dc,
                &spec.icons[0].status,
                RECT {
                    left: 2,
                    right: spec.width - 2,
                    top: h + 4,
                    bottom: spec.height - 2,
                },
                16,
                FW_SEMIBOLD,
                ink(spec.icons[0].accent.color()),
            );
        }
    }
    if let Kind::Pinned { filled, total } = spec.kind
        && total > 0
    {
        // Keep the denominator of the complete checklist even when only seven icons fit.
        let track = RECT {
            left: 10,
            right: spec.width - 10,
            top: 29,
            bottom: 33,
        };
        fill(dc, &track, ink(crate::hud::BORDER))?;
        let width = (track.right - track.left) as usize * filled / total;
        if width > 0 {
            fill(
                dc,
                &RECT {
                    right: track.left + width as i32,
                    ..track
                },
                ink(crate::hud::GREEN),
            )?;
        }
    }
    if !zoom {
        draw_text(
            dc,
            &spec.marker.title,
            RECT {
                left: 9,
                top: 1,
                right: spec.width - 9,
                bottom: 28,
            },
            18,
            FW_SEMIBOLD,
            ink(spec.marker.accent.color()),
        )?;
    }
    for (i, icon) in spec.icons.iter().enumerate() {
        let tile = if zoom {
            RECT {
                left: 8,
                right: spec.width - 8,
                top: 10,
                bottom: spec.height - 8,
            }
        } else {
            spec.tile(i)
        };
        let width = tile.right - tile.left;
        let size = (width - 6).min(tile.bottom - tile.top - if zoom { 88 } else { 66 });
        let x = tile.left + (width - size) / 2;
        paint_icon(dc, icon, x, tile.top, size)?;
        let status_y = tile.bottom - if zoom { 28 } else { 21 };
        let name = RECT {
            top: tile.top + size + 3,
            bottom: status_y,
            ..tile
        };
        let color = if !zoom && icon.accent == Accent::Buy {
            MUTED
        } else {
            TEXT
        };
        draw_label(
            dc,
            &icon.name,
            name,
            if zoom {
                20
            } else if width < 85 {
                13
            } else {
                15
            },
            FW_SEMIBOLD,
            ink(color),
            DT_WORDBREAK,
        )?;
        if !zoom {
            rounded(
                dc,
                &RECT {
                    left: tile.left + 2,
                    right: tile.right - 2,
                    top: status_y + 1,
                    bottom: tile.bottom - 1,
                },
                9,
                ink(tint(INDIGO, icon.accent.color(), 13)),
            )?;
        }
        draw_text(
            dc,
            &icon.status,
            RECT {
                top: status_y,
                ..tile
            },
            if zoom {
                18
            } else if width < 85 {
                12
            } else {
                14
            },
            FW_SEMIBOLD,
            ink(icon.accent.color()),
        )?;
    }
    Ok(())
}

fn draw_text(
    dc: HDC,
    text: &str,
    rect: RECT,
    height: i32,
    weight: u32,
    color: u32,
) -> io::Result<()> {
    draw_label(
        dc,
        text,
        rect,
        height,
        weight,
        color,
        DT_VCENTER | DT_SINGLELINE,
    )
}

fn draw_label(
    dc: HDC,
    text: &str,
    mut rect: RECT,
    height: i32,
    weight: u32,
    color: u32,
    flags: u32,
) -> io::Result<()> {
    let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
    let text: Vec<u16> = text.encode_utf16().collect();
    if text.is_empty() {
        return Ok(());
    }
    // SAFETY: The font is selected only while drawing and restored before
    // deletion. DrawTextW receives a valid UTF-16 buffer and explicit length.
    unsafe {
        let font = CreateFontW(
            -height,
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            u32::from(DEFAULT_CHARSET),
            u32::from(OUT_DEFAULT_PRECIS),
            u32::from(CLIP_DEFAULT_PRECIS),
            u32::from(ANTIALIASED_QUALITY),
            u32::from(DEFAULT_PITCH),
            face.as_ptr(),
        );
        if font.is_null() {
            return Err(io::Error::other("CreateFontW failed"));
        }
        let old = SelectObject(dc, font);
        if old.is_null() || old as isize == -1 {
            DeleteObject(font);
            return Err(io::Error::other("SelectObject font failed"));
        }
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, color);
        if flags & DT_WORDBREAK != 0 {
            let mut bounds = rect;
            let used = DrawTextW(
                dc,
                text.as_ptr(),
                text.len() as i32,
                &mut bounds,
                flags | DT_NOPREFIX | windows_sys::Win32::Graphics::Gdi::DT_CALCRECT,
            );
            rect.top += ((rect.bottom - rect.top - used) / 2).max(0);
        }
        DrawTextW(
            dc,
            text.as_ptr(),
            text.len() as i32,
            &mut rect,
            DT_CENTER | flags | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        SelectObject(dc, old);
        DeleteObject(font);
    }
    Ok(())
}

#[cfg(test)]
mod caption_tests {
    use super::Caption;

    #[test]
    fn two_lines_leave_padding_and_a_clear_gap() {
        for (w, h) in [(87, 40), (134, 44), (156, 44), (208, 52), (312, 78)] {
            let c = Caption::layout(w, h, "БЕРИ №2", "СИНЕРГИЯ");
            let (title, em) = c.title;
            let (detail, small) = c.detail.unwrap();
            assert!(title.left >= 7 && title.left == w - title.right);
            assert!(title.top >= 4 && h - detail.bottom >= 4);
            assert!(detail.top - title.bottom >= 2);
            assert!(em * 4 <= (title.bottom - title.top) * 3);
            assert!(small * 4 <= (detail.bottom - detail.top) * 3);
        }
    }

    #[test]
    fn short_labels_stay_centered_and_long_labels_get_the_jewel_space() {
        let compact = Caption::layout(90, 30, "ПАРА", "");
        assert_eq!(compact.title.1, 13);
        let short = Caption::layout(134, 44, "ПАРА", "");
        let long = Caption::layout(134, 44, "ЗАМОРОЖЕНО", "");
        assert!(short.jewels && !long.jewels);
        assert!(short.detail.is_none());
        assert_eq!(short.title.0.top, 44 - short.title.0.bottom);
        assert!(long.title.0.left < short.title.0.left);
        assert!(long.title.1 < short.title.1);
    }
}

#[cfg(test)]
mod preview;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn combat_odds_render_in_an_invisible_window_and_reject_invalid_totals() {
        let window = MarkerWindow::new().unwrap();
        for (width, height, partial) in [(300, 52, true), (660, 82, false)] {
            let mut spec = MarkerSpec {
                kind: Kind::Odds {
                    values: [0, 0, 100],
                    partial,
                    impact: Default::default(),
                },
                x: 0,
                y: 0,
                width,
                height,
                icons: vec![],
                marker: Marker {
                    title: "Бой 12".into(),
                    detail: String::new(),
                    accent: Accent::Neutral,
                },
            };
            window.render(&spec).unwrap();
            spec.kind = Kind::Odds {
                values: [51, 5, 44],
                partial,
                impact: Default::default(),
            };
            window.render(&spec).unwrap();
            spec.kind = Kind::Odds {
                values: [51, 5, 45],
                partial,
                impact: Default::default(),
            };
            assert!(window.render(&spec).is_err());
        }
    }

    #[test]
    #[ignore = "writes a local preview from our offscreen combat strip"]
    fn export_combat_strip_preview() {
        let spec = preview::example_odds();
        let image = preview::marker_image(&spec);
        preview::save(&image, "target/combat-strip.jpg");
    }

    #[test]
    fn native_marker_is_bounded_and_click_through() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GWL_EXSTYLE, GetWindowLongPtrW, GetWindowRect,
        };
        let window = MarkerWindow::new().unwrap();
        let mut spec = MarkerSpec {
            kind: Kind::Standard,
            x: 40,
            y: 50,
            width: 140,
            height: 40,
            icons: vec![],
            marker: Marker {
                title: "BUY #1 Test".into(),
                detail: "3g | Pair".into(),
                accent: Accent::Buy,
            },
        };
        window.render(&spec).unwrap();
        // SAFETY: Only inspect the test-created invisible HWND.
        unsafe {
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            assert_ne!(GetWindowRect(window.hwnd, &mut rect), 0);
            assert_eq!(
                [rect.left, rect.top, rect.right, rect.bottom],
                [40, 50, 180, 90]
            );
            let style = GetWindowLongPtrW(window.hwnd, GWL_EXSTYLE) as u32;
            let expected = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
            assert_eq!(style & expected, expected);
        }
        spec.width = 300;
        spec.height = 90;
        spec.icons = vec![
            Icon {
                id: None,
                face: None,
                name: "Test Name".into(),
                status: "Ищем".into(),
                finish: None,
                effects: vec![],
                initials: "К".into(),
                bitmap: Some(vec![95; ART_SIDE * ART_SIDE * 4].into()),
                accent: Accent::Buy
            };
            7
        ];
        spec.icons[1].bitmap = None;
        window.render(&spec).unwrap();
        spec.icons.push(spec.icons[0].clone());
        assert!(window.render(&spec).is_err());
        spec.kind = Kind::Pinned {
            filled: 2,
            total: 7,
        };
        spec.width = 780;
        spec.height = 190;
        assert!(!spec.valid());
        spec.icons.pop();
        spec.icons[2].bitmap = Some(vec![0; 10].into());
        window.render(&spec).unwrap();
        spec.kind = Kind::Zoom;
        spec.width = 256;
        spec.height = 332;
        assert!(!spec.valid());
        spec.icons.truncate(1);
        window.render(&spec).unwrap();
        let face = crate::hero_stats::CardFace {
            name: "Very Hungry Winterfinner".into(),
            text: "Taunt. Whenever this takes damage, give a minion in your hand +2/+1.".into(),
            tribe: "Murloc".into(),
            tier: 2,
            stats: Some((2, 6)),
            price: None,
            health_price: false,
        };
        let pixels = render_face(&face, spec.icons[0].bitmap.as_deref()).unwrap();
        assert_eq!(pixels.len(), (FACE_W * FACE_H * 4) as usize);
        spec.icons[0].face = Some(Arc::new(crate::art::Preview { pixels }));
        spec.width = 296;
        spec.height = 428;
        window.render(&spec).unwrap();
        spec.icons.clear();
        assert!(!spec.valid());
        spec.kind = Kind::Pinned {
            filled: 2,
            total: 7,
        };
        spec.width = 1920;
        spec.height = 190;
        assert!(window.render(&spec).is_err());
    }
}
