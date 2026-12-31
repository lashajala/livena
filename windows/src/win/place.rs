//! Puts the two small windows on top of other programs, without taking the keyboard away from them.

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;

pub use crate::rect::Rect;

pub fn handle(w: &tauri::WebviewWindow) -> tauri::Result<isize> {
    Ok(w.hwnd()?.0 as isize)
}

pub fn mouse() -> (i32, i32) {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

pub struct Screen {
    /// Without the taskbar.
    pub free: Rect,
    pub scale: f64,
}

fn window(w: isize) -> HWND {
    HWND(w as *mut _)
}

fn screen(m: HMONITOR) -> Screen {
    unsafe {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(m, &mut info);
        let (mut dpi, mut same) = (96, 96);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
        Screen { free: from(info.rcWork), scale: dpi as f64 / 96.0 }
    }
}

fn from(r: RECT) -> Rect {
    Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top }
}

/// The screen that a window is on; the main one if it is on none.
pub fn screen_of(w: isize) -> Screen {
    screen(unsafe { MonitorFromWindow(window(w), MONITOR_DEFAULTTOPRIMARY) })
}

/// The screen at a point, if there is one.
pub fn screen_at(x: i32, y: i32) -> Option<Screen> {
    let m = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL) };
    (!m.is_invalid()).then(|| screen(m))
}

/// The screen of the program that will get what is typed.
pub fn screen_for(target: isize) -> Screen {
    screen_of(target)
}

pub fn where_is(w: isize) -> Rect {
    let mut r = RECT::default();
    let _ = unsafe { GetWindowRect(window(w), &mut r) };
    from(r)
}

/// Keeps a window out of the way of the keyboard, for good.
pub fn never_take_keyboard(w: isize) {
    unsafe {
        let style = GetWindowLongPtrW(window(w), GWL_EXSTYLE);
        SetWindowLongPtrW(window(w), GWL_EXSTYLE, style | (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as isize);
    }
}

pub fn put(w: isize, r: Rect) {
    // Twice: on a screen with another scale, Windows changes the size after the first.
    for _ in 0..2 {
        let _ = unsafe { SetWindowPos(window(w), Some(HWND_TOPMOST), r.x, r.y, r.w, r.h, SWP_NOACTIVATE) };
        if where_is(w) == r {
            break;
        }
    }
}

pub fn show(w: isize) {
    let _ = unsafe { ShowWindow(window(w), SW_SHOWNOACTIVATE) };
}

pub fn hide(w: isize) {
    let _ = unsafe { ShowWindow(window(w), SW_HIDE) };
}
