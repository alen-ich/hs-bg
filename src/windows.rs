use std::{
    ffi::OsString,
    io,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use windows_sys::Win32::{
    Foundation::{CloseHandle, FILETIME, GetLastError, HWND, POINT, RECT, SetLastError},
    Graphics::Gdi::{
        ClientToScreen, CombineRgn, CreateRectRgn, DeleteObject, RGN_OR, SetWindowRgn,
    },
    System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    },
    UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    },
    UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetClientRect, GetCursorPos, GetForegroundWindow, GetWindowLongPtrW,
        GetWindowRect, GetWindowThreadProcessId, HWND_TOPMOST, IsIconic, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOZORDER, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
        WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT,
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ClientBounds {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl ClientBounds {
    #[cfg(test)]
    pub(crate) fn for_test([x, y]: [i32; 2], [width, height]: [i32; 2]) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub(crate) fn origin(self) -> [i32; 2] {
        [self.x, self.y]
    }
    pub(crate) fn size(self) -> [i32; 2] {
        [self.width, self.height]
    }
    // Screen pixels, like GetCursorPos. The solo leaderboard is attached to
    // the centered playfield, including on ultrawide and letterboxed clients.
    pub(crate) fn leaderboard_place(self, [x, y]: [i32; 2]) -> Option<u8> {
        let (x, y) = (x - self.x, y - self.y);
        if !(0..self.width).contains(&x) || !(0..self.height).contains(&y) {
            return None;
        }
        let height = (self.height as f32).min(self.width as f32 * 0.75);
        let left = (self.width as f32 * 0.5 - x as f32) / height;
        // The highlighted opponent protrudes slightly toward the field.
        if !(0.546..=0.683).contains(&left) {
            return None;
        }
        let top = (self.height as f32 - height) * 0.5;
        let row = ((y as f32 - top) / height - 0.185) / 0.089;
        let nearest = row.round();
        ((0.0..=7.0).contains(&nearest) && (row - nearest).abs() <= 0.47).then(|| nearest as u8 + 1)
    }

    pub(crate) fn cursor_near_deck(self, cursor: [i32; 2]) -> bool {
        let [x, y] = cursor;
        let h = (self.height as f32).min(self.width as f32 * 0.75);
        let dx = (x - self.x) as f32 - self.width as f32 * 0.5;
        let dy = (y - self.y) as f32 - self.height as f32 * 0.5;
        (0.48..=0.74).contains(&(dx / h)) && (-0.43..=0.19).contains(&(dy / h))
    }

    pub(crate) fn fit_panel(self, offset: [i32; 2], size: [i32; 2]) -> Self {
        let width = size[0].clamp(1, self.width);
        let height = size[1].clamp(1, self.height);
        Self {
            x: self.x + offset[0].clamp(0, self.width - width),
            y: self.y + offset[1].clamp(0, self.height - height),
            width,
            height,
        }
    }

    pub(crate) fn resource_tray(self) -> Self {
        let h = self.height.min(self.width * 3 / 4);
        Self {
            x: self.x + self.width / 2 + h * 8 / 100,
            y: self.y + self.height / 2 + h * 36 / 100,
            width: h / 2,
            height: h * 14 / 100,
        }
    }

    pub(crate) fn place_hud(self, offset: [i32; 2], size: [i32; 2], right: bool) -> Self {
        let mut panel = self.fit_hud(offset, size);
        if right {
            panel.x = self.x + self.width - panel.width - (panel.x - self.x);
        }
        let tray = self.resource_tray();
        if panel.x < tray.x + tray.width
            && panel.x + panel.width > tray.x
            && panel.y < tray.y + tray.height
            && panel.y + panel.height > tray.y
        {
            panel.y = (tray.y - panel.height - 4).max(self.y);
        }
        panel
    }

    pub(crate) fn fit_hud(self, offset: [i32; 2], size: [i32; 2]) -> Self {
        // Never permit the OpenGL HUD to grow to game-client size, even
        // if the UI reports a bogus measurement after a viewport resize.
        self.fit_panel(
            offset,
            [
                size[0].clamp(1, (self.width / 2).clamp(1, 640)),
                size[1].clamp(1, (self.height.saturating_mul(3) / 4).clamp(1, 800)),
            ],
        )
    }
}

pub(crate) fn screen_cursor() -> Option<[i32; 2]> {
    let mut point = POINT { x: 0, y: 0 };
    // SAFETY: The output pointer refers to a live writable POINT.
    (unsafe { GetCursorPos(&mut point) } != 0).then_some([point.x, point.y])
}

pub(crate) fn hud_digits() -> ([bool; 4], bool) {
    // Only called while the foreground is Hearthstone and the HUD is visible.
    // Read the current key state, never install a keyboard hook or consume input.
    let down = |key| unsafe { GetAsyncKeyState(i32::from(key)) } < 0;
    let digits = std::array::from_fn(|index| down(b'1' as u16 + index as u16));
    let modified = [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
        .into_iter()
        .any(down);
    (digits, modified)
}

#[derive(Default)]
pub(crate) struct ForegroundGame {
    last_window: HWND,
    last_process: u32,
    process: Option<GameProcess>,
    checked_non_game: Option<u32>,
    last_search: Option<Instant>,
}

impl ForegroundGame {
    // Hearthstone can start or replace its window while the companion has focus.
    // Finding the log does not grant permission to display the HUD or capture OCR.
    fn refresh_game(&mut self) {
        if self
            .last_search
            .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
        {
            return;
        }
        self.last_search = Some(Instant::now());
        if self.log_location().is_some() {
            return;
        }
        *self = Self {
            last_search: self.last_search,
            ..Self::default()
        };
        let mut pid = 0;
        // SAFETY: The nul-terminated title stays alive for the lookup. Verify
        // the owner executable before trusting the window's log location.
        let hwnd = unsafe {
            let hwnd = windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW(
                std::ptr::null(),
                windows_sys::w!("Hearthstone"),
            );
            if hwnd.is_null() {
                return;
            }
            GetWindowThreadProcessId(hwnd, &mut pid);
            hwnd
        };
        if let Some(process) = hearthstone_process(pid) {
            self.last_window = hwnd;
            self.last_process = pid;
            self.process = Some(process);
        }
    }

    pub(crate) fn capture_identity(&self) -> Option<(usize, u32)> {
        // The OCR helper checks the same foreground HWND and process again before capture.
        if self.process.is_some() && unsafe { GetForegroundWindow() } == self.last_window {
            Some((self.last_window as usize, self.last_process))
        } else {
            None
        }
    }

    pub(crate) fn log_location(&self) -> Option<(&Path, SystemTime)> {
        let mut owner = 0;
        // SAFETY: Win32 validates the HWND; an invalid handle leaves owner zero.
        unsafe { GetWindowThreadProcessId(self.last_window, &mut owner) };
        if owner == 0 || owner != self.last_process {
            return None;
        }
        self.process
            .as_ref()
            .map(|process| (process.logs.as_path(), process.started))
    }

    pub(crate) fn client_bounds(&mut self, editing_window: Option<HWND>) -> Option<ClientBounds> {
        self.refresh_game();
        // SAFETY: The handle comes from Win32. Calls below tolerate a window closing mid-poll.
        unsafe {
            let foreground = GetForegroundWindow();
            let hwnd = if Some(foreground) == editing_window && self.process.is_some() {
                self.last_window
            } else {
                foreground
            };
            if hwnd.is_null() || IsIconic(hwnd) != 0 {
                return None;
            }

            let mut process_id = 0;
            GetWindowThreadProcessId(hwnd, &mut process_id);
            if process_id != self.last_process {
                if self.checked_non_game == Some(process_id) {
                    return None;
                }
                let Some(process) = hearthstone_process(process_id) else {
                    self.checked_non_game = Some(process_id);
                    return None;
                };
                self.process = Some(process);
                self.last_process = process_id;
                self.checked_non_game = None;
            }
            self.last_window = hwnd;
            self.process.as_ref()?;

            let mut rect = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            let mut origin = POINT { x: 0, y: 0 };
            if GetClientRect(hwnd, &mut rect) == 0 || ClientToScreen(hwnd, &mut origin) == 0 {
                return None;
            }

            let width = rect.right - rect.left;
            let height = rect.bottom - rect.top;
            (width > 0 && height > 0).then_some(ClientBounds {
                x: origin.x,
                y: origin.y,
                width,
                height,
            })
        }
    }

    pub(crate) fn return_focus(&self, overlay: HWND) {
        // SAFETY: Restore only when the overlay has focus and the original process still owns the window.
        unsafe {
            if self.process.is_some()
                && GetForegroundWindow() == overlay
                && IsIconic(self.last_window) == 0
            {
                let mut process_id = 0;
                GetWindowThreadProcessId(self.last_window, &mut process_id);
                if process_id == self.last_process {
                    SetForegroundWindow(self.last_window);
                }
            }
        }
    }
}

struct GameProcess {
    logs: PathBuf,
    started: SystemTime,
}

fn hearthstone_process(process_id: u32) -> Option<GameProcess> {
    if process_id == 0 {
        return None;
    }

    // SAFETY: PROCESS_QUERY_LIMITED_INFORMATION only queries executable metadata.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id);
        if process.is_null() {
            return None;
        }

        let mut path = vec![0u16; 32_768];
        let mut len = path.len() as u32;
        let found = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len);
        let [mut creation, mut exit, mut kernel, mut user] = [FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        }; 4];
        let timed = GetProcessTimes(process, &mut creation, &mut exit, &mut kernel, &mut user);
        CloseHandle(process);
        if found == 0 || timed == 0 {
            return None;
        }
        let path = PathBuf::from(OsString::from_wide(&path[..len as usize]));
        if !path.file_name()?.eq_ignore_ascii_case("Hearthstone.exe") {
            return None;
        }
        let creation_ticks =
            (u64::from(creation.dwHighDateTime) << 32) | u64::from(creation.dwLowDateTime);
        // FILETIME counts 100-nanosecond intervals since 1601-01-01.
        let windows_epoch = SystemTime::UNIX_EPOCH - Duration::from_secs(11_644_473_600);
        Some(GameProcess {
            logs: path.parent()?.join("Logs"),
            started: windows_epoch.checked_add(Duration::new(
                creation_ticks / 10_000_000,
                (creation_ticks % 10_000_000) as u32 * 100,
            ))?,
        })
    }
}

pub(crate) struct OverlayWindow {
    hwnd: HWND,
    bounds: Option<ClientBounds>,
    positioned: bool,
    region: Option<Vec<[i32; 4]>>,
}

impl OverlayWindow {
    pub(crate) fn bounds(&self) -> Option<ClientBounds> {
        self.bounds
    }
    pub(crate) fn handle(&self) -> HWND {
        self.hwnd
    }

    pub(crate) fn new(hwnd: HWND) -> io::Result<Self> {
        let mut window = Self {
            hwnd,
            bounds: None,
            positioned: false,
            region: None,
        };
        window.apply_input_style(true)?;
        // A restored native window can be larger than 1x1 before its first
        // frame. Do not expose it until sync has positioned the HUD.
        window.set_region(Some(&[[0, 0, 1, 1]]))?;
        Ok(window)
    }

    fn apply_input_style(&self, passthrough: bool) -> io::Result<()> {
        let click_through = (WS_EX_LAYERED | WS_EX_TRANSPARENT) as isize;
        // SAFETY: The overlay uses eframe's live window handle on its GUI thread.
        unsafe {
            SetLastError(0);
            let style = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            if style == 0 && GetLastError() != 0 {
                return Err(io::Error::last_os_error());
            }

            let mut desired = (style & !click_through) | WS_EX_NOACTIVATE as isize;
            if passthrough {
                desired |= click_through;
            }
            if desired == style {
                return Ok(());
            }

            SetLastError(0);
            let previous = SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, desired);
            if previous == 0 && GetLastError() != 0 {
                return Err(io::Error::last_os_error());
            }
        }

        Ok(())
    }

    pub(crate) fn sync(
        &mut self,
        bounds: Option<ClientBounds>,
        passthrough: bool,
    ) -> io::Result<()> {
        self.apply_input_style(passthrough)?;
        if bounds.is_some_and(|b| b.width > 640 || b.height > 800) {
            return Err(io::Error::other("Refusing oversized HUD"));
        }
        let [width, height] = bounds.map_or([1, 1], ClientBounds::size);
        // Keep a permanent bounded native region, including while hidden.
        // Never expose the entire OpenGL surface.
        self.set_region(Some(&[[0, 0, width, height]]))?;
        // SAFETY: All operations use the live overlay HWND on its GUI thread.
        unsafe {
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            let correctly_positioned = GetWindowRect(self.hwnd, &mut rect) != 0
                && rect.right - rect.left == width
                && rect.bottom - rect.top == height
                && bounds.is_none_or(|b| rect.left == b.x && rect.top == b.y);
            if !self.positioned || self.bounds != bounds || !correctly_positioned {
                let success = match bounds {
                    Some(bounds) => SetWindowPos(
                        self.hwnd,
                        HWND_TOPMOST,
                        bounds.x,
                        bounds.y,
                        bounds.width,
                        bounds.height,
                        // eframe shows its window after its first render.
                        SWP_NOACTIVATE,
                    ),
                    // Keep a transparent 1×1 surface so winit still services redraws while the HUD is hidden.
                    None => SetWindowPos(
                        self.hwnd,
                        std::ptr::null_mut(),
                        0,
                        0,
                        1,
                        1,
                        SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER,
                    ),
                };

                if success == 0 {
                    return Err(io::Error::last_os_error());
                }
                self.bounds = bounds;
                self.positioned = true;
                eprintln!("Overlay panel area: {bounds:?}");
            }
        }
        Ok(())
    }

    fn set_region(&mut self, rects: Option<&[[i32; 4]]>) -> io::Result<()> {
        if self.region.as_deref() == rects {
            return Ok(());
        }
        // SAFETY: Win32 takes ownership of the combined HRGN only on successful
        // SetWindowRgn. Every temporary region and any failed result is freed here.
        unsafe {
            if let Some(rects) = rects {
                let combined = CreateRectRgn(0, 0, 0, 0);
                if combined.is_null() {
                    return Err(io::Error::other("CreateRectRgn failed"));
                }
                for &[left, top, right, bottom] in rects {
                    let rect = CreateRectRgn(left, top, right, bottom);
                    if rect.is_null() {
                        DeleteObject(combined);
                        return Err(io::Error::other("CreateRectRgn failed"));
                    }
                    let result = CombineRgn(combined, combined, rect, RGN_OR);
                    DeleteObject(rect);
                    if result == 0 {
                        DeleteObject(combined);
                        return Err(io::Error::other("CombineRgn failed"));
                    }
                }
                if SetWindowRgn(self.hwnd, combined, 1) == 0 {
                    DeleteObject(combined);
                    return Err(io::Error::other("SetWindowRgn failed"));
                }
            } else if SetWindowRgn(self.hwnd, std::ptr::null_mut(), 1) == 0 {
                return Err(io::Error::other("Could not clear overlay region"));
            }
        }
        self.region = rects.map(<[_]>::to_vec);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_portraits_follow_game_bounds_and_reject_gaps() {
        let game = ClientBounds {
            x: -1920,
            y: 40,
            width: 1920,
            height: 1080,
        };
        for (i, y) in [199, 296, 392, 488, 584, 680, 776, 872]
            .into_iter()
            .enumerate()
        {
            assert_eq!(game.leaderboard_place([-1630, 40 + y]), Some(i as u8 + 1));
        }
        assert_eq!(game.leaderboard_place([-1596, 40 + 296]), Some(2));
        for point in [
            [-1630, 40 + 248],
            [-1630, 90],
            [-1630, 1040],
            [-1200, 336],
            [-1921, 336],
        ] {
            assert_eq!(game.leaderboard_place(point), None);
        }
        let wide = ClientBounds {
            x: 0,
            y: 0,
            width: 3440,
            height: 1440,
        };
        assert_eq!(wide.leaderboard_place([823, 266]), Some(1));
        assert_eq!(wide.leaderboard_place([250, 266]), None);
        let small = ClientBounds {
            width: 800,
            height: 640,
            ..wide
        };
        assert_eq!(small.leaderboard_place([25, 505]), Some(8));
    }

    #[test]
    fn right_anchor_mirrors_the_gap_even_on_a_secondary_screen() {
        let game = ClientBounds {
            x: -1920,
            y: 40,
            width: 1920,
            height: 1080,
        };
        let right = game.place_hud([16, 20], [330, 420], true);
        assert_eq!(right.origin(), [-346, 60]);
        assert_eq!(
            game.place_hud([16, 20], [330, 420], false).origin(),
            [-1904, 60]
        );
        assert_eq!(
            game.place_hud([9999, 20], [330, 420], true).origin(),
            [-1920, 60]
        );
    }

    #[test]
    fn low_panel_positions_keep_gold_visible() {
        for (width, height) in [(800, 600), (1280, 720), (1920, 1080), (3440, 1440)] {
            let game = ClientBounds {
                x: -width,
                y: 24,
                width,
                height,
            };
            let tray = game.resource_tray();
            let panel = game.place_hud([width / 2 - 260, height], [330, 480], true);
            assert!(panel.y >= game.y && panel.y + panel.height < tray.y);
            let left = game.place_hud([0, height], [300, 210], false);
            assert_eq!(left.y + left.height, game.y + height);
        }
    }

    #[test]
    fn panel_is_bounded_by_the_game_client_area() {
        let game = ClientBounds {
            x: -1920,
            y: 30,
            width: 1920,
            height: 1010,
        };
        assert_eq!(
            game.fit_panel([16, 20], [284, 250]),
            ClientBounds {
                x: -1904,
                y: 50,
                width: 284,
                height: 250
            },
        );
        assert_eq!(
            game.fit_panel([3000, -20], [284, 2000]),
            ClientBounds {
                x: -284,
                y: 30,
                width: 284,
                height: 1010
            },
        );
    }

    #[test]
    fn compact_hud_can_never_cover_the_game_even_with_bogus_ui_measurements() {
        let game = ClientBounds {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let hud = game.fit_hud([0, 0], [i32::MAX, i32::MAX]);
        assert_eq!(hud.size(), [640, 800]);
        let small = ClientBounds {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        };
        assert_eq!(
            small.fit_hud([0, 0], [i32::MAX, i32::MAX]).size(),
            [400, 450]
        );
    }

    #[test]
    fn window_region_leaves_the_space_between_labels_uncovered() {
        use windows_sys::Win32::{
            Graphics::Gdi::{GetWindowRgn, PtInRegion},
            UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_POPUP},
        };
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        // A test-owned invisible native window, never focused or displayed.
        unsafe {
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                std::ptr::null(),
                WS_POPUP,
                0,
                0,
                1920,
                1080,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            assert!(!hwnd.is_null());
            let result = (|| -> io::Result<bool> {
                let mut overlay = OverlayWindow::new(hwnd)?;
                overlay.set_region(Some(&[
                    [16, 16, 336, 220],
                    [600, 260, 740, 300],
                    [800, 260, 940, 300],
                ]))?;
                let region = CreateRectRgn(0, 0, 0, 0);
                if region.is_null() {
                    return Err(io::Error::other("CreateRectRgn failed"));
                }
                let valid = GetWindowRgn(hwnd, region) != 0
                    && PtInRegion(region, 30, 30) != 0
                    && PtInRegion(region, 620, 280) != 0
                    && PtInRegion(region, 820, 280) != 0
                    && PtInRegion(region, 760, 280) == 0
                    && PtInRegion(region, 1000, 600) == 0;
                DeleteObject(region);
                Ok(valid)
            })();
            DestroyWindow(hwnd);
            assert!(result.unwrap());
        }
    }
}
