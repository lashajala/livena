//! Types text into the field that has the cursor, in any program.

use super::keys::{OURS, is_down};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows::Win32::Security::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The window that would get the text now.
pub fn target() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

/// Whether the text was typed. If not (another window came to the front, or Windows does not let us), nothing was.
pub fn type_text(text: &str, into: isize) -> bool {
    // With Ctrl still down the letters would be shortcuts.
    let since = Instant::now();
    while [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN].iter().any(|k| is_down(k.0 as u32)) {
        if since.elapsed() > Duration::from_secs(20) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if into == 0 || target() != into || !may_type_into(HWND(into as *mut _)) {
        return false;
    }
    let keys: Vec<INPUT> = text.encode_utf16().flat_map(|c| [unicode(c, KEYEVENTF_UNICODE), unicode(c, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]).collect();
    for (i, some) in keys.chunks(40).enumerate() {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(8)); // slow programs lose keys that come all at once
        }
        if unsafe { SendInput(some, size_of::<INPUT>() as i32) } == 0 && i == 0 {
            return false;
        }
    }
    true
}

fn unicode(c: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: c, dwFlags: flags, time: 0, dwExtraInfo: OURS } } }
}

/// Windows silently drops keys for a program that runs as administrator when Livena does not.
fn may_type_into(window: HWND) -> bool {
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(window, Some(&mut id));
        elevated(GetCurrentProcess()) == Some(true)
            || OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).is_ok_and(|process| {
                let e = elevated(process);
                let _ = CloseHandle(process);
                e == Some(false)
            })
    }
}

/// None: Windows does not tell, which it does for programs with more rights.
fn elevated(process: HANDLE) -> Option<bool> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let mut e = TOKEN_ELEVATION::default();
        let mut n = 0;
        let ok = GetTokenInformation(token, TokenElevation, Some(&mut e as *mut _ as *mut _), size_of::<TOKEN_ELEVATION>() as u32, &mut n);
        let _ = CloseHandle(token);
        ok.ok().map(|_| e.TokenIsElevated != 0)
    }
}
