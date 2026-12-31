//! Puts the two small windows on top of other programs, without taking the keyboard away from them.
//!
//! macOS counts from the bottom left corner of the main screen, Livena from the top left one.

use objc2::rc::Retained;
use objc2::{msg_send, sel, ClassType, MainThreadMarker};
use objc2_app_kit::*;
use objc2_foundation::{NSObjectProtocol, NSPoint, NSRect, NSSize};

pub use crate::rect::Rect;

pub struct Screen {
    /// Without the menu bar and the Dock.
    pub free: Rect,
    /// Always 1: macOS counts in points, whatever the screen.
    pub scale: f64,
}

/// Runs on the main thread, the only one that may touch windows.
fn with<R: Send>(w: isize, f: impl FnOnce(&NSWindow, MainThreadMarker) -> R + Send) -> R {
    // Livena's windows are never closed, only hidden.
    dispatch2::run_on_main(|main| f(unsafe { &*(w as *const NSWindow) }, main))
}

fn height(main: MainThreadMarker) -> f64 {
    NSScreen::screens(main).firstObject().map_or(0.0, |s| s.frame().size.height)
}

fn from(r: NSRect, main: MainThreadMarker) -> Rect {
    let y = height(main) - r.origin.y - r.size.height;
    Rect { x: r.origin.x.round() as i32, y: y.round() as i32, w: r.size.width.round() as i32, h: r.size.height.round() as i32 }
}

fn screen(s: Option<Retained<NSScreen>>, main: MainThreadMarker) -> Screen {
    let free = s.or_else(|| NSScreen::screens(main).firstObject()).map_or(NSRect::ZERO, |s| s.visibleFrame());
    Screen { free: from(free, main), scale: 1.0 }
}

pub fn handle(w: &tauri::WebviewWindow) -> tauri::Result<isize> {
    Ok(w.ns_window()? as isize)
}

pub fn mouse() -> (i32, i32) {
    dispatch2::run_on_main(|main| {
        let p = NSEvent::mouseLocation();
        (p.x.round() as i32, (height(main) - p.y).round() as i32)
    })
}

/// The screen that a window is on; the main one if it is on none.
pub fn screen_of(w: isize) -> Screen {
    with(w, |w, main| screen(w.screen(), main))
}

/// The screen where the keyboard is, which is where text will be typed.
pub fn screen_for(_: isize) -> Screen {
    dispatch2::run_on_main(|main| screen(NSScreen::mainScreen(main), main))
}

/// The screen at a point, if there is one.
pub fn screen_at(x: i32, y: i32) -> Option<Screen> {
    dispatch2::run_on_main(|main| {
        let p = NSPoint::new(x as f64, height(main) - y as f64);
        let inside = |r: NSRect| p.x >= r.origin.x && p.x < r.origin.x + r.size.width && p.y >= r.origin.y && p.y < r.origin.y + r.size.height;
        NSScreen::screens(main).into_iter().find(|s| inside(s.frame())).map(|s| screen(Some(s), main))
    })
}

pub fn where_is(w: isize) -> Rect {
    with(w, |w, main| from(w.frame(), main))
}

/// Makes a window one that floats over every program, full screen ones too, and that never takes the keyboard.
pub fn float(w: isize) {
    with(w, |w, _| {
        // Only a panel can do this. It is a window with more abilities and no more data, so one can be made into the other.
        unsafe { objc2::ffi::object_setClass(w as *const NSWindow as *mut _, NSPanel::class() as *const _ as *const _) };
        let panel = unsafe { &*(w as *const NSWindow as *const NSPanel) };
        panel.setStyleMask(NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel);
        // macOS overlooks that style on a window that already exists, and a click would bring Livena to the front.
        // This is the switch behind the style (Wine uses it for the same reason).
        if panel.respondsToSelector(sel!(_setPreventsActivation:)) {
            let _: () = unsafe { msg_send![panel, _setPreventsActivation: true] };
        }
        panel.setFloatingPanel(true);
        panel.setHidesOnDeactivate(false);
        panel.setLevel(NSFloatingWindowLevel);
        panel.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::FullScreenAuxiliary | NSWindowCollectionBehavior::IgnoresCycle);
    });
}

/// Clicks go to what is under the window.
pub fn never_take_keyboard(w: isize) {
    with(w, |w, _| w.setIgnoresMouseEvents(true));
}

pub fn put(w: isize, r: Rect) {
    with(w, |w, main| {
        let y = height(main) - (r.y + r.h) as f64;
        w.setFrame_display(NSRect::new(NSPoint::new(r.x as f64, y), NSSize::new(r.w as f64, r.h as f64)), true);
    });
}

pub fn show(w: isize) {
    with(w, |w, _| w.orderFrontRegardless());
}

pub fn hide(w: isize) {
    with(w, |w, _| w.orderOut(None));
}
