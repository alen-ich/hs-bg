//! Keep the notification icon on eframe's persistent root window. The companion
//! viewport is destroyed every time the user closes it.
use std::{cell::Cell, mem::size_of, ptr::null};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    UI::{Shell::*, WindowsAndMessaging::*},
};

const CALLBACK: u32 = WM_APP + 0x524;
const ICON_ID: usize = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Open,
    Quit,
    Restarted,
}

// The subclass and the eframe update loop run on the same GUI thread.
// Never borrow the app from a native callback (popup menus can re-enter it).
thread_local! {
    static PENDING: Cell<Option<Action>> = const { Cell::new(None) };
}

pub(crate) struct Tray {
    hwnd: HWND,
    registered: bool,
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = ICON_ID as u32;
    data
}

fn hidden_notice(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut icon = data(hwnd);
    icon.uFlags = NIF_INFO | NIF_REALTIME;
    icon.dwInfoFlags = NIIF_INFO | NIIF_RESPECT_QUIET_TIME;
    let title = tr!("Rollbert свёрнут в трей", "Rollbert is in the system tray");
    let message = tr!(
        "Оверлей продолжает работать. Нажмите здесь или Ctrl + Shift + M, чтобы открыть окно.",
        "The overlay is still running. Click here or press Ctrl + Shift + M to reopen Rollbert."
    );
    for (dst, ch) in icon.szInfoTitle.iter_mut().zip(title.encode_utf16()) {
        *dst = ch;
    }
    for (dst, ch) in icon.szInfo.iter_mut().zip(message.encode_utf16()) {
        *dst = ch;
    }
    icon
}

fn add(hwnd: HWND) -> bool {
    let mut icon = data(hwnd);
    icon.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    icon.uCallbackMessage = CALLBACK;
    for (dst, ch) in icon.szTip.iter_mut().zip("Rollbert".encode_utf16()) {
        *dst = ch;
    }
    // Both the shared resource and the window icon are borrowed handles.
    unsafe {
        let module = GetWindowLongPtrW(hwnd, GWLP_HINSTANCE);
        icon.hIcon = LoadIconW(module as _, 1 as _);
        if icon.hIcon.is_null() {
            icon.hIcon = SendMessageW(hwnd, WM_GETICON, ICON_SMALL as _, 0) as _;
        }
        !icon.hIcon.is_null() && Shell_NotifyIconW(NIM_ADD, &icon) != 0
    }
}

impl Tray {
    pub(crate) fn new(hwnd: HWND) -> Self {
        let restart = unsafe { RegisterWindowMessageW(windows_sys::w!("TaskbarCreated")) };
        let hooked = unsafe { SetWindowSubclass(hwnd, Some(callback), ICON_ID, restart as _) != 0 };
        Self {
            hwnd,
            registered: hooked && add(hwnd),
        }
    }

    pub(crate) fn available(&self) -> bool {
        self.registered
    }

    pub(crate) fn notify_hidden(&self) {
        if self.registered {
            unsafe { Shell_NotifyIconW(NIM_MODIFY, &hidden_notice(self.hwnd)) };
        }
    }

    pub(crate) fn poll(&mut self) -> Option<Action> {
        match PENDING.take() {
            Some(Action::Restarted) => {
                self.registered = add(self.hwnd);
                (!self.registered).then_some(Action::Open)
            }
            action => action,
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            if self.registered {
                Shell_NotifyIconW(NIM_DELETE, &data(self.hwnd));
            }
            RemoveWindowSubclass(self.hwnd, Some(callback), ICON_ID);
        }
        PENDING.set(None);
    }
}

fn menu(hwnd: HWND) -> Option<Action> {
    let mut point = POINT { x: 0, y: 0 };
    unsafe {
        if GetCursorPos(&mut point) == 0 {
            return None;
        }
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        for (id, label) in [
            (1, tr!("Открыть Rollbert", "Open Rollbert")),
            (2, tr!("Выйти", "Quit")),
        ] {
            let title: Vec<_> = label.encode_utf16().chain([0]).collect();
            AppendMenuW(menu, MF_STRING, id, title.as_ptr());
        }
        SetForegroundWindow(hwnd);
        let selected = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(menu);
        PostMessageW(hwnd, WM_NULL, 0, 0);
        match selected {
            1 => Some(Action::Open),
            2 => Some(Action::Quit),
            _ => None,
        }
    }
}

unsafe extern "system" fn callback(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    restart: usize,
) -> LRESULT {
    if msg == CALLBACK && w == id {
        let action = match l as u32 {
            WM_LBUTTONUP | NIN_SELECT | NIN_BALLOONUSERCLICK => Some(Action::Open),
            WM_RBUTTONUP | WM_CONTEXTMENU => menu(hwnd),
            _ => None,
        };
        if action.is_some() {
            PENDING.set(action);
        }
        return 0;
    }
    if restart != 0 && msg as usize == restart {
        PENDING.set(Some(Action::Restarted));
    }
    if msg == WM_NCDESTROY {
        unsafe {
            RemoveWindowSubclass(hwnd, Some(callback), id);
        }
    }
    unsafe { DefSubclassProc(hwnd, msg, w, l) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notice_uses_existing_icon_and_terminated_text() {
        let notice = hidden_notice(std::ptr::null_mut());
        assert_eq!(notice.uID, ICON_ID as u32);
        assert_ne!(notice.uFlags & NIF_INFO, 0);
        for text in [&notice.szInfoTitle[..], &notice.szInfo[..]] {
            assert_ne!(text[0], 0);
            assert_eq!(text.last(), Some(&0));
        }
    }

    #[test]
    fn native_callback_restores_companion_and_unhooks_on_drop() {
        unsafe {
            let hwnd = CreateWindowExW(
                0,
                windows_sys::w!("STATIC"),
                null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                null(),
            );
            assert!(!hwnd.is_null());
            let mut tray = Tray::new(hwnd);
            SendMessageW(hwnd, CALLBACK, ICON_ID, WM_MOUSEMOVE as _);
            assert_eq!(tray.poll(), None);
            SendMessageW(hwnd, CALLBACK, ICON_ID, WM_LBUTTONUP as _);
            assert_eq!(tray.poll(), Some(Action::Open));
            assert_eq!(tray.poll(), None);
            SendMessageW(hwnd, CALLBACK, ICON_ID, NIN_BALLOONUSERCLICK as _);
            assert_eq!(tray.poll(), Some(Action::Open));
            assert_eq!(tray.poll(), None);
            drop(tray);
            SendMessageW(hwnd, CALLBACK, ICON_ID, WM_LBUTTONUP as _);
            assert_eq!(PENDING.take(), None);
            DestroyWindow(hwnd);
        }
    }
}
