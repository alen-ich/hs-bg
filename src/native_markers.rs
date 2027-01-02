use crate::hud::tint;
use eframe::egui::Color32;
use std::{io, ptr, sync::Arc};

use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT, SIZE},
    Graphics::Gdi::{
        AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER,
        BLENDFUNCTION, CLIP_DEFAULT_PRECIS, CreateCompatibleDC, CreateDIBSection, CreateFontW,
        CreateRoundRectRgn, CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS,
        DT_CENTER, DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, DeleteDC,
        DeleteObject, DrawTextW, FW_BOLD, FW_NORMAL, FW_SEMIBOLD, FillRect, FillRgn, GdiFlush,
        GetDC, HALFTONE, HBITMAP, HDC, HGDIOBJ, OUT_DEFAULT_PRECIS, ReleaseDC, SRCCOPY,
        SelectObject, SetBkMode, SetBrushOrgEx, SetStretchBltMode, SetTextColor, StretchDIBits,
        TRANSPARENT,
    },
    UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, SW_HIDE, SW_SHOWNOACTIVATE, ShowWindow, ULW_ALPHA,
        UpdateLayeredWindow, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_EX_TRANSPARENT, WS_POPUP,
    },
};

use crate::{
    art::ART_SIDE,
    hud::ornament::{BRASS, INDIGO, INK, LIGHT},
    spatial::{Accent, Marker},
};

// Four widgets, two preview panels, two move labels, a guide and seven opponents.
const MAX_MARKERS: usize = 16;
const MAX_WIDTH: i32 = 360;
const MAX_HEIGHT: i32 = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Icon {
    pub(crate) id: Option<String>,
    pub(crate) tier: u8,
    pub(crate) pin_state: Option<crate::planner::State>,
    pub(crate) highlighted: bool,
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
        impact: Option<[crate::battle::Impact; 2]>,
    },
    Standard,
    Guide {
        source: i32,
        target: i32,
        risks: [Option<i32>; 2],
    },
    Pinned {
        filled: usize,
        total: usize,
    },
    Scout,
    Zoom,
    Effect {
        opacity: u8,
    },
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
            Kind::Odds { values, impact, .. } => {
                let (minimum, heights) = if impact.is_some() {
                    (360, 76..=92)
                } else {
                    (260, 44..=52)
                };
                (minimum..=540).contains(&self.width)
                    && heights.contains(&self.height)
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
            Kind::Guide {
                source,
                target,
                risks,
            } => {
                (32..=4096).contains(&self.width)
                    && (16..=36).contains(&self.height)
                    && self.icons.is_empty()
                    && source != target
                    && [Some(source), Some(target), risks[0], risks[1]]
                        .into_iter()
                        .flatten()
                        .all(|x| (0..self.width).contains(&x))
            }
            Kind::Pinned { filled, total } => {
                filled <= total
                    && (220..=800).contains(&self.width)
                    && (84..=264).contains(&self.height)
                    && self.icons.len() <= 7
            }
            Kind::Scout => {
                (132..=1120).contains(&self.width)
                    && (1..=7).contains(&self.icons.len())
                    && self.icons.iter().all(|i| i.effects.len() <= 11)
                    && self.height == scout_height(self.width, &self.icons)
            }
            Kind::Zoom => {
                (160..=310).contains(&self.width)
                    && (140..=450).contains(&self.height)
                    && self.icons.len() == 1
            }
            Kind::Effect { .. } => {
                (160..=FACE_W).contains(&self.width)
                    && (30..=384).contains(&self.height)
                    && self.icons.len() == 1
                    && self.icons[0].face.as_ref().is_some_and(|f| f.effect_h > 0)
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

    #[cfg(test)]
    pub(crate) fn hovered(&self, [x, y]: [i32; 2]) -> Option<&Icon> {
        self.hovered_index([x, y]).map(|i| &self.icons[i])
    }

    pub(crate) fn hovered_index(&self, [x, y]: [i32; 2]) -> Option<usize> {
        if !matches!(self.kind, Kind::Pinned { .. }) {
            return None;
        }
        let (x, y) = (x - self.x, y - self.y);
        (0..self.icons.len()).find(|&i| {
            let r = self.ribbon_tile(i);
            (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y)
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

    fn paint(spec: &MarkerSpec) -> io::Result<BitmapDc> {
        if !spec.valid() {
            return Err(io::Error::other("Invalid marker dimensions"));
        }
        if let Kind::Guide {
            source,
            target,
            risks,
        } = spec.kind
        {
            return movement_guide(spec.width, spec.height, source, target, risks);
        }
        let mut dc = BitmapDc::new(spec.width * SCALE, spec.height * SCALE)?;
        let accent = spec.marker.accent.color();
        let primary =
            spec.marker.accent == Accent::Buy && spec.width <= 165 && spec.icons.is_empty();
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
        let cut = (spec.height / 4).clamp(4, 13);
        if !matches!(spec.kind, Kind::Effect { .. }) {
            paint_plate(dc.mem, spec, primary, cut)?;
        }
        if let Kind::Odds {
            values,
            partial,
            impact,
        } = spec.kind
        {
            paint_forecast(dc.mem, spec, values, impact, partial)?;
        } else if spec.kind == Kind::Scout {
            paint_scout(dc.mem, spec)?;
        } else if let Kind::Pinned { filled, total } = spec.kind
            && !spec.icons.is_empty()
        {
            ribbon::paint(dc.mem, spec, filled, total)?;
        } else if matches!(spec.kind, Kind::Zoom | Kind::Effect { .. }) {
            paint_cards(dc.mem, spec)?;
        } else if !spec.icons.is_empty() {
            paint_strip(dc.mem, spec)?;
        } else {
            let caption = spec.caption();
            let (rect, em) = caption.title;
            draw_text(dc.mem, &spec.marker.title, rect, em, FW_BOLD, ink(title))?;
            if let Some((rect, em)) = caption.detail {
                draw_text(
                    dc.mem,
                    &spec.marker.detail,
                    rect,
                    em,
                    FW_SEMIBOLD,
                    ink(detail),
                )?;
            }
        }
        let mut output = BitmapDc::new(spec.width, spec.height)?;
        resolve(
            dc.pixels()?,
            output.pixels()?,
            spec.width as usize,
            cut as usize,
        );
        Ok(output)
    }

    fn render(&self, spec: &MarkerSpec) -> io::Result<()> {
        let dc = Self::paint(spec)?;
        let destination = POINT {
            x: spec.x,
            y: spec.y,
        };
        let source = POINT { x: 0, y: 0 };
        let size = SIZE {
            cx: spec.width,
            cy: spec.height,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: match spec.kind {
                Kind::Effect { opacity } => opacity,
                _ => 255,
            },
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        // SAFETY: The premultiplied BGRA bitmap and DC live through this call.
        let ok = unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                dc.screen,
                &destination,
                &size,
                dc.mem,
                &source,
                0,
                &blend,
                ULW_ALPHA,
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

// GDI regions are binary. Rasterize in device pixels at a higher resolution,
// keeping layout and hit testing in the original window coordinates.
const SCALE: i32 = 3;

// A transparent strip between the shop and the board. The arrow points
// down into the insertion gap, never onto the neighboring minion.
fn movement_guide(
    w: i32,
    h: i32,
    source: i32,
    target: i32,
    risks: [Option<i32>; 2],
) -> io::Result<BitmapDc> {
    let mut dc = BitmapDc::new(w, h)?;
    let pixels = dc.pixels()?;
    let radius = (h / 12).max(1);
    let mut dot = |x: i32, y: i32, r: i32, c: eframe::egui::Color32| {
        for dy in -r..=r {
            let y = y + dy;
            if !(0..h).contains(&y) {
                continue;
            }
            for dx in -r..=r {
                let x = x + dx;
                if (0..w).contains(&x) && dx * dx + dy * dy <= r * r {
                    pixels[(y * w + x) as usize] = [c.b(), c.g(), c.r(), 255];
                }
            }
        }
    };
    let y = h / 4;
    let tip = h - radius - 2;
    for edge in [1, 0] {
        let color = |c| if edge == 1 { INK } else { c };
        let line = color(crate::hud::BLUE);
        for x in source.min(target)..=source.max(target) {
            dot(x, y, radius + edge, line);
        }
        for yy in y..=tip {
            dot(target, yy, radius + edge, line);
        }
        for d in 1..=h / 4 {
            dot(target - d, tip - d, radius + edge, line);
            dot(target + d, tip - d, radius + edge, line);
        }
        dot(source, y, y - 1 + edge, color(crate::hud::GOLD));
        for x in risks.iter().flatten() {
            for d in 0..=h / 5 {
                dot(x - d, tip - d, radius + edge, color(crate::hud::WARN));
                dot(x + d, tip - d, radius + edge, color(crate::hud::WARN));
            }
        }
    }
    Ok(dc)
}

fn scaled(r: RECT) -> RECT {
    RECT {
        left: r.left * SCALE,
        top: r.top * SCALE,
        right: r.right * SCALE,
        bottom: r.bottom * SCALE,
    }
}

fn resolve(src: &[[u8; 4]], dst: &mut [[u8; 4]], width: usize, cut: usize) {
    const N: usize = SCALE as usize;
    const COUNT: u16 = (N * N) as u16;
    let height = dst.len() / width;
    for (y, row) in dst.chunks_exact_mut(width).enumerate() {
        for (x, pixel) in row.iter_mut().enumerate() {
            let mut sum = [0u16; 3];
            for dy in 0..N {
                let start = ((y * N + dy) * width + x) * N;
                for sample in &src[start..start + N] {
                    for c in 0..3 {
                        sum[c] += u16::from(sample[c]);
                    }
                }
            }
            // A 45-degree cut passes through exactly half of each boundary
            // pixel. GDI leaves alpha undefined, including on text and art.
            let distance = x.min(width - 1 - x) + y.min(height - 1 - y);
            let [b, g, r] = sum.map(|v| ((v + COUNT / 2) / COUNT) as u8);
            *pixel = if distance >= cut {
                [b, g, r, 255]
            } else if distance + 1 == cut {
                [b.div_ceil(2), g.div_ceil(2), r.div_ceil(2), 128]
            } else {
                [0; 4]
            };
        }
    }
}

struct BitmapDc {
    screen: HDC,
    mem: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut [u8; 4],
    len: usize,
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
            let mut bits = ptr::null_mut();
            let bitmap = CreateDIBSection(
                screen,
                &dib_format(width, height),
                DIB_RGB_COLORS,
                &mut bits,
                ptr::null_mut(),
                0,
            );
            if bitmap.is_null() {
                DeleteDC(mem);
                ReleaseDC(ptr::null_mut(), screen);
                return Err(io::Error::other("CreateDIBSection failed"));
            }
            let previous = SelectObject(mem, bitmap);
            if previous.is_null() || previous as isize == -1 {
                DeleteObject(bitmap);
                DeleteDC(mem);
                ReleaseDC(ptr::null_mut(), screen);
                return Err(io::Error::other("SelectObject bitmap failed"));
            }
            let len = (width * height) as usize;
            let bits = bits.cast::<[u8; 4]>();
            bits.write_bytes(0, len);
            Ok(Self {
                screen,
                mem,
                bitmap,
                previous,
                bits,
                len,
            })
        }
    }

    fn pixels(&mut self) -> io::Result<&mut [[u8; 4]]> {
        // SAFETY: This DC owns the top-down 32-bit DIB. Complete pending
        // draws before CPU access. No GDI calls use it during this borrow.
        unsafe {
            if GdiFlush() == 0 {
                return Err(io::Error::other("GdiFlush failed"));
            }
            Ok(std::slice::from_raw_parts_mut(self.bits, self.len))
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
    let rect = scaled(*rect);
    let radius = radius * SCALE;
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
        let result = FillRect(dc, &scaled(*rect), brush);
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

fn cut_region(bounds: RECT, cut: i32) -> windows_sys::Win32::Graphics::Gdi::HRGN {
    use windows_sys::Win32::Graphics::Gdi::{CreatePolygonRgn, WINDING};
    let RECT {
        left: l,
        top: t,
        right: r,
        bottom: b,
    } = scaled(bounds);
    let d = (cut * SCALE).min((r - l) / 2).min((b - t) / 2);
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
    // SAFETY: CreatePolygonRgn copies the points. The caller passes the region to clipped.
    unsafe { CreatePolygonRgn(shape.as_ptr(), shape.len() as i32, WINDING) }
}

fn enamel(dc: HDC, bounds: RECT, cut: i32, top: Color32, bottom: Color32) -> io::Result<()> {
    use windows_sys::Win32::Graphics::Gdi::{
        GRADIENT_FILL_RECT_V, GRADIENT_RECT, GdiGradientFill, TRIVERTEX,
    };
    let RECT {
        left: l,
        top: t,
        right: r,
        bottom: b,
    } = scaled(bounds);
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
    clipped(dc, cut_region(bounds, cut), || {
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

fn paint_plate(dc: HDC, spec: &MarkerSpec, primary: bool, cut: i32) -> io::Result<()> {
    let (w, h) = (spec.width, spec.height);
    let r = |d| RECT {
        left: d,
        top: d,
        right: w - d,
        bottom: h - d,
    };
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
        0, // Resolve the outer corners with fractional alpha after painting.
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

fn paint_forecast(
    dc: HDC,
    spec: &MarkerSpec,
    values: [u32; 3],
    impact: Option<[crate::battle::Impact; 2]>,
    partial: bool,
) -> io::Result<()> {
    use crate::hud::forecast::{self, Item};
    use eframe::egui::{Rect, pos2};
    let (w, h) = (spec.width, spec.height);
    let badge = (w / 7).clamp(64, 76);
    let gutter = (w / 56).clamp(6, 10);
    let rim = |d| RECT {
        left: 7 + d,
        top: 6 + d,
        right: 7 + badge - d,
        bottom: h - 6 - d,
    };
    enamel(dc, rim(0), 8, BRASS, tint(BRASS, INK, 25))?;
    enamel(
        dc,
        rim(1),
        7,
        Color32::from_rgb(73, 55, 39),
        Color32::from_rgb(45, 35, 32),
    )?;
    let center = 7 + badge / 2;
    fill(
        dc,
        &RECT {
            left: center - 13,
            right: center + 13,
            top: 6,
            bottom: 8,
        },
        ink(LIGHT),
    )?;
    enamel(
        dc,
        RECT {
            left: center - 3,
            right: center + 4,
            top: h - 10,
            bottom: h - 3,
        },
        3,
        LIGHT,
        BRASS,
    )?;
    if impact.is_some() {
        swords(
            dc,
            center,
            7 + (h - 12) * 3 / 10,
            ((h - 12) / 5).clamp(8, 13),
        )?;
    } else {
        draw_text(
            dc,
            tr!("Прошлый", "Previous"),
            RECT {
                top: 8,
                bottom: h / 2,
                ..rim(1)
            },
            11,
            FW_NORMAL,
            ink(LIGHT),
        )?;
    }
    draw_text(
        dc,
        &spec.marker.title,
        RECT {
            top: h / 2,
            bottom: h - 8,
            ..rim(1)
        },
        (h / 4 - 1).clamp(12, 17).min(badge / 5),
        FW_SEMIBOLD,
        ink(LIGHT),
    )?;
    let area = Rect::from_min_max(
        pos2((7 + badge + gutter) as f32, 6.),
        pos2((w - gutter) as f32, (h - 6) as f32),
    );
    let bounds = |r: Rect| RECT {
        left: r.left().round() as i32,
        right: r.right().round() as i32,
        top: r.top().round() as i32,
        bottom: r.bottom().round() as i32,
    };
    for item in forecast::layout(area, values, impact, partial) {
        match item {
            Item::Fill(r, col) => fill(dc, &bounds(r), ink(col))?,
            Item::Text {
                rect,
                text,
                size,
                bold,
                color,
            } => draw_text(
                dc,
                &text,
                bounds(rect),
                size.round() as i32,
                if bold { FW_SEMIBOLD } else { FW_NORMAL },
                ink(color),
            )?,
        }
    }
    Ok(())
}

// Same crossed blades as the Match tab, drawn into the native strip's bitmap.
fn swords(dc: HDC, x: i32, y: i32, radius: i32) -> io::Result<()> {
    use windows_sys::Win32::Graphics::Gdi::{CreatePolygonRgn, WINDING};
    let area = RECT {
        left: x - radius,
        top: y - radius,
        right: x + radius + 1,
        bottom: y + radius + 1,
    };
    for sign in [-1, 1] {
        let part = |path: &[(i32, i32)], color| {
            let pts = path
                .iter()
                .map(|&(u, v)| POINT {
                    x: x * SCALE + sign * u * radius * SCALE / 10,
                    y: y * SCALE + v * radius * SCALE / 10,
                })
                .collect::<Vec<_>>();
            // SAFETY: CreatePolygonRgn copies the live vertices. clipped owns the region.
            let region = unsafe { CreatePolygonRgn(pts.as_ptr(), pts.len() as i32, WINDING) };
            clipped(dc, region, || fill(dc, &area, ink(color)))
        };
        part(
            &[
                (-9, 7),
                (-5, 3),
                (-8, 0),
                (-6, -2),
                (2, 6),
                (0, 8),
                (-3, 5),
                (-7, 9),
            ],
            BRASS,
        )?;
        part(&[(-4, 1), (5, -8), (10, -10), (9, -5), (-1, 4)], LIGHT)?;
        part(&[(-4, 1), (5, -8), (10, -10), (-3, 2)], crate::hud::TEXT)?;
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
        FW_SEMIBOLD,
        ink(crate::hud::TEXT),
    )?;
    for (i, item) in spec.icons.iter().enumerate() {
        let x = start + (size + 5) * i as i32;
        paint_icon(dc, item, x, y, size)?;
    }
    Ok(())
}

pub(crate) const FACE_W: i32 = 288;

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
    let r = scaled(r);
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

mod face;
mod ribbon;
pub(crate) use face::render_face;

fn ellipse(bounds: RECT) -> windows_sys::Win32::Graphics::Gdi::HRGN {
    let r = scaled(bounds);
    // SAFETY: The caller transfers ownership of the returned region to clipped.
    unsafe {
        windows_sys::Win32::Graphics::Gdi::CreateEllipticRgn(r.left, r.top, r.right, r.bottom)
    }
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
    clipped(dc, ellipse(inner), || {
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

fn scout_header(width: i32) -> i32 {
    match width {
        ..=179 => 118,
        180..=319 => 98,
        320..=539 => 76,
        _ => 58,
    }
}

fn scout_badges(item: &Icon) -> impl Iterator<Item = &'static str> + '_ {
    item.highlighted
        .then_some(tr!("Новое", "New"))
        .into_iter()
        .chain(item.effects.iter().copied())
}

fn narrow_badges(item: &Icon) -> impl Iterator<Item = &'static str> + '_ {
    let both = item
        .effects
        .contains(&tr!("Божественный щит", "Divine Shield"))
        && item.effects.contains(&tr!("Провокация", "Taunt"));
    item.finish
        .into_iter()
        .chain(item.effects.iter().filter_map(move |&label| match label {
            "Божественный щит" | "Divine Shield" if both => {
                Some(tr!("Щит · Провокация", "Shield · Taunt"))
            }
            "Провокация" | "Taunt" if both => None,
            _ => Some(label),
        }))
}

fn narrow_height(item: &Icon) -> i32 {
    50 + 17 * narrow_badges(item).count() as i32
}

fn column_width(width: i32, icons: &[Icon]) -> i32 {
    (width - 14) / icons.len().max(1) as i32
}

pub(crate) const MIN_SCOUT_COLUMN: i32 = 76;

fn scout_portrait(col: i32) -> i32 {
    (col - 10).min(88)
}

fn scout_row_height(item: &Icon) -> i32 {
    (scout_badges(item).count() as i32 * 19 + 6).max(52)
}

fn scout_effect(column: i32, label: &str) -> (&str, i32) {
    if column < MIN_SCOUT_COLUMN {
        return (label, 19);
    }
    let text = match label {
        "Божественный щит" if column < 130 => "Щит",
        "Предсмертный хрип" if column < 118 => "Хрип",
        "Divine Shield" if column < 96 => "Shield",
        _ => label,
    };
    let height = if column < 152 && text.contains(' ') {
        37
    } else {
        22
    };
    (text, height)
}

pub(crate) fn scout_height(width: i32, icons: &[Icon]) -> i32 {
    let col = column_width(width, icons);
    let content = if width < 320 {
        icons.iter().map(narrow_height).sum()
    } else if col < MIN_SCOUT_COLUMN {
        icons.iter().map(scout_row_height).sum()
    } else {
        let badges = icons
            .iter()
            .map(|i| scout_badges(i).map(|s| scout_effect(col, s).1).sum::<i32>())
            .max()
            .unwrap_or(0);
        scout_portrait(col) + 67 + badges
    };
    scout_header(width) + content + 8
}

fn scout_color(label: &str) -> eframe::egui::Color32 {
    use crate::hud::{BLUE, GOLD, GREEN, MUTED, WARN};
    match label {
        "Божественный щит" | "Divine Shield" | "Золотая" | "Golden" | "Триплет" | "Triple" => {
            GOLD
        }
        "Провокация" | "Taunt" | "Щит · Провокация" | "Shield · Taunt" => {
            BLUE
        }
        "Новое" | "New" => GREEN,
        "Яд"
        | "Venomous"
        | "Ядовитость"
        | "Poisonous"
        | "Удар по соседям"
        | "Cleave"
        | "Удар по соседу"
        | "Hits one neighbor"
        | "Усиление хрипов"
        | "Extra Deathrattles" => WARN,
        _ => MUTED,
    }
}

fn paint_scout(dc: HDC, spec: &MarkerSpec) -> io::Result<()> {
    use crate::hud::{BACKGROUND, BLUE, GOLD, GREEN, SURFACE, TEXT, tint};
    let col = column_width(spec.width, &spec.icons);
    let compact = col < MIN_SCOUT_COLUMN;
    let bounds = |left, top, right, bottom| RECT {
        left,
        top,
        right,
        bottom,
    };
    let mut top = scout_header(spec.width);
    let split = if spec.width < 180 {
        67
    } else if spec.width < 320 {
        top / 2
    } else if spec.width < 540 {
        36
    } else {
        29
    };
    let font = if spec.width < 180 {
        12
    } else if spec.width < 540 {
        14
    } else {
        17
    };
    let heading = |text: &str| {
        if spec.width < 320 {
            text.to_owned()
        } else {
            text.replace('\n', "  ·  ")
        }
    };
    draw_label(
        dc,
        &heading(&spec.marker.title),
        bounds(7, 3, spec.width - 7, split),
        font,
        FW_SEMIBOLD,
        ink(TEXT),
        DT_WORDBREAK,
    )?;
    draw_label(
        dc,
        &heading(&spec.marker.detail),
        bounds(7, split, spec.width - 7, top - 3),
        (font - 2).clamp(11, 14),
        FW_SEMIBOLD,
        ink(BLUE),
        DT_WORDBREAK,
    )?;
    let edge = |k: usize| 7 + (spec.width - 14) * k as i32 / spec.icons.len() as i32;
    for (i, item) in spec.icons.iter().enumerate() {
        if spec.width < 320 {
            let bottom = top + narrow_height(item);
            let right = spec.width - 6;
            let side = if spec.width < 180 { 32 } else { 40 };
            enamel(
                dc,
                bounds(6, top, right, bottom - 3),
                6,
                tint(SURFACE, INDIGO, 22),
                INK,
            )?;
            paint_icon(dc, item, 10, top + (47 - side) / 2, side)?;
            let wrapped;
            let name = if spec.width < 180
                && item.name.chars().count() > 12
                && !item.name.contains(' ')
                && item.name.contains('-')
            {
                wrapped = item.name.replace('-', "- ");
                &wrapped
            } else {
                &item.name
            };
            draw_label(
                dc,
                name,
                bounds(13 + side, top + 1, right - 3, top + 30),
                if spec.width < 180 { 11 } else { 12 },
                FW_SEMIBOLD,
                ink(TEXT),
                DT_WORDBREAK,
            )?;
            if item.highlighted {
                let badge = bounds(8, top + 32, side + 12, top + 45);
                rounded(dc, &badge, 3, ink(GREEN))?;
                draw_text(dc, tr!("Новое", "New"), badge, 10, FW_BOLD, ink(BACKGROUND))?;
            }
            draw_text(
                dc,
                &item.status,
                bounds(13 + side, top + 29, right - 3, top + 46),
                13,
                FW_BOLD,
                ink(TEXT),
            )?;
            let mut y = top + 46;
            for badge in narrow_badges(item) {
                let color = scout_color(badge);
                let line = bounds(10, y, right - 4, y + 16);
                rounded(dc, &line, 4, ink(tint(SURFACE, color, 12)))?;
                draw_text(dc, badge, line, 11, FW_SEMIBOLD, ink(color))?;
                y += 17;
            }
            top = bottom;
            continue;
        }
        let tile = if compact {
            let start = top;
            top += scout_row_height(item);
            bounds(7, start, spec.width - 7, top - 3)
        } else {
            bounds(edge(i) + 1, top, edge(i + 1) - 1, spec.height - 5)
        };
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
            let side = scout_portrait(col);
            (mid - side / 2, t + 5, side)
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
                bounds(l + 2, t + side + 6, r - 2, t + side + 44),
                bounds(l, t + side + 44, r, t + side + 66),
                bounds(x, y + side - 20, x + side, y + side),
            )
        };
        if let Some(label) = item.finish {
            rounded(dc, &band, 4, ink(GOLD))?;
            draw_text(
                dc,
                label,
                band,
                if col < 118 { 11 } else { 14 },
                FW_SEMIBOLD,
                ink(BACKGROUND),
            )?;
        }
        draw_label(
            dc,
            &item.name,
            name,
            match col {
                MIN_SCOUT_COLUMN..=95 => 11,
                ..=117 => 12,
                _ => 14,
            },
            FW_SEMIBOLD,
            ink(TEXT),
            DT_WORDBREAK,
        )?;
        draw_text(
            dc,
            &item.status,
            stats,
            if col < 118 { 12 } else { 16 },
            FW_SEMIBOLD,
            ink(TEXT),
        )?;
        let mut line = if compact { t + 2 } else { t + side + 67 };
        for label in scout_badges(item) {
            let accent = scout_color(label);
            let (label, height) = scout_effect(col, label);
            let badge = bounds(
                if compact { r - 150 } else { l + 3 },
                line,
                r - 3,
                line + height - 2,
            );
            rounded(dc, &badge, 5, ink(tint(base, accent, 13)))?;
            let size = if col < 118 { 11 } else { 13 };
            if height > 24 {
                draw_label(
                    dc,
                    label,
                    badge,
                    size,
                    FW_SEMIBOLD,
                    ink(accent),
                    DT_WORDBREAK,
                )?;
            } else {
                draw_text(
                    dc,
                    label,
                    badge,
                    if compact { 12 } else { size },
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
    use crate::hud::TEXT;
    if let Kind::Effect { .. } = spec.kind {
        let face = spec.icons[0].face.as_ref().unwrap();
        let pixels = &face.pixels[(FACE_W * face.card_h * 4) as usize..];
        if !blit(
            dc,
            pixels,
            [FACE_W, face.effect_h],
            RECT {
                left: 0,
                top: 0,
                right: spec.width,
                bottom: spec.height,
            },
        ) {
            return Err(io::Error::other("Cannot draw card effect"));
        }
        return Ok(());
    }
    if let Some(face) = &spec.icons[0].face {
        let scale = ((spec.width - 8) as f32 / FACE_W as f32)
            .min((spec.height - 30) as f32 / face.card_h as f32);
        let (w, h) = (
            (FACE_W as f32 * scale) as i32,
            (face.card_h as f32 * scale) as i32,
        );
        let left = (spec.width - w) / 2;
        if blit(
            dc,
            &face.pixels[..(FACE_W * face.card_h * 4) as usize],
            [FACE_W, face.card_h],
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
    let icon = &spec.icons[0];
    let size = (spec.width - 22).min(spec.height - 106);
    paint_icon(dc, icon, (spec.width - size) / 2, 10, size)?;
    let bottom = spec.height - 36;
    draw_label(
        dc,
        &icon.name,
        face::rect(8, size + 13, spec.width - 8, bottom),
        20,
        FW_SEMIBOLD,
        ink(TEXT),
        DT_WORDBREAK,
    )?;
    draw_text(
        dc,
        &icon.status,
        face::rect(8, bottom, spec.width - 8, spec.height - 8),
        18,
        FW_SEMIBOLD,
        ink(icon.accent.color()),
    )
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

fn with_font<T>(dc: HDC, height: i32, weight: u32, paint: impl FnOnce() -> T) -> io::Result<T> {
    let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
    // SAFETY: Restore the previous font before deleting the temporary one.
    unsafe {
        let font = CreateFontW(
            -height * SCALE,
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
        let result = paint();
        SelectObject(dc, old);
        DeleteObject(font);
        Ok(result)
    }
}

fn draw_label(
    dc: HDC,
    text: &str,
    rect: RECT,
    height: i32,
    weight: u32,
    color: u32,
    flags: u32,
) -> io::Result<()> {
    let mut rect = scaled(rect);
    let text: Vec<u16> = text.encode_utf16().collect();
    if text.is_empty() {
        return Ok(());
    }
    // SAFETY: DrawTextW receives a live UTF-16 buffer and explicit length.
    with_font(dc, height, weight, || unsafe {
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
    })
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
pub(crate) mod preview;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marker_edges_use_partial_coverage_and_opaque_interiors() {
        let spec = preview::example_odds();
        let mut dc = MarkerWindow::paint(&spec).unwrap();
        let pixels = dc.pixels().unwrap();
        let w = spec.width as usize;
        for x in [0, w - 1] {
            assert_eq!(pixels[x], [0; 4]);
            let [b, g, r, a] = pixels[12 * w + x];
            assert_eq!(a, 128);
            assert!(r > 0 && r <= a && g <= a && b <= a);
            assert_eq!(pixels[13 * w + x][3], 255);
        }
        assert!(
            pixels[13 * w..pixels.len() - 13 * w]
                .iter()
                .all(|p| p[3] == 255)
        );
    }

    #[test]
    fn supersampled_edges_blend_with_the_background() {
        let mut samples = [[0; 4]; (SCALE * SCALE) as usize];
        samples[..SCALE as usize].fill([240, 150, 60, 0]);
        let mut pixel = [[0; 4]];
        resolve(&samples, &mut pixel, 1, 0);
        assert_eq!(pixel[0], [80, 50, 20, 255]);
    }

    #[test]
    fn combat_odds_render_in_an_invisible_window_and_reject_invalid_totals() {
        let window = MarkerWindow::new().unwrap();
        for (width, height, partial) in [(360, 76, true), (480, 82, false), (540, 92, true)] {
            let mut spec = MarkerSpec {
                kind: Kind::Odds {
                    values: [0, 0, 100],
                    partial,
                    impact: Some(Default::default()),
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
                impact: Some(Default::default()),
            };
            window.render(&spec).unwrap();
            spec.kind = Kind::Odds {
                values: [51, 5, 45],
                partial,
                impact: Some(Default::default()),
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
        let mut narrow = spec;
        narrow.width = 360;
        narrow.height = 76;
        preview::save(
            &preview::marker_image(&narrow),
            "target/combat-strip-small.jpg",
        );
        narrow.kind = Kind::Odds {
            values: [0, 0, 100],
            partial: true,
            impact: Some([
                Default::default(),
                crate::battle::Impact {
                    damage_tenths: Some([150; 2]),
                    lethal_tenths: Some([1000; 2]),
                },
            ]),
        };
        preview::save(
            &preview::marker_image(&narrow),
            "target/combat-strip-limit.jpg",
        );
        narrow.width = 320;
        narrow.height = 46;
        narrow.marker.detail.clear();
        narrow.kind = Kind::Odds {
            values: [68, 9, 23],
            partial: true,
            impact: None,
        };
        preview::save(&preview::marker_image(&narrow), "target/previous-strip.jpg");
        narrow.width = 260;
        narrow.height = 44;
        narrow.kind = Kind::Odds {
            values: [0, 0, 100],
            partial: true,
            impact: None,
        };
        preview::save(
            &preview::marker_image(&narrow),
            "target/previous-strip-small.jpg",
        );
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
                tier: 0,
                pin_state: None,
                highlighted: false,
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
        let preview = render_face(&face, spec.icons[0].bitmap.as_deref()).unwrap();
        assert_eq!(
            preview.pixels.len(),
            (FACE_W * (preview.card_h + preview.effect_h) * 4) as usize
        );
        spec.height = preview.card_h + 30;
        spec.icons[0].face = Some(Arc::new(preview));
        spec.width = 296;
        window.render(&spec).unwrap();
        spec.kind = Kind::Effect { opacity: 128 };
        spec.width = FACE_W;
        spec.height = spec.icons[0].face.as_ref().unwrap().effect_h;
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
