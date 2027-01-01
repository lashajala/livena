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

/// Returns what was not typed: nothing if all went well, else the rest from where another window came to the front, or
/// where Windows did not let us. While `speaking`, someone holds the voice typing key for the next text: wait for them.
pub fn type_text(text: &str, into: isize, speaking: impl Fn() -> bool) -> String {
    let text: Vec<char> = text.chars().collect();
    let mut typed = 0;
    while typed < text.len() {
        if typed > 0 {
            std::thread::sleep(Duration::from_millis(8)); // slow programs lose keys that come all at once
        }
        if !no_modifiers(&speaking) || into == 0 || target() != into || (typed == 0 && !may_type_into(HWND(into as *mut _))) {
            break;
        }
        let some = &text[typed..text.len().min(typed + 20)];
        let mut units = [0; 2];
        let keys: Vec<INPUT> = some.iter().flat_map(|c| c.encode_utf16(&mut units).to_vec()).flat_map(|u| [unicode(u, KEYEVENTF_UNICODE), unicode(u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]).collect();
        let mut sent = unsafe { SendInput(&keys, size_of::<INPUT>() as i32) } as usize;
        let whole = sent == keys.len();
        typed += some.iter().take_while(|c| { let n = c.len_utf16() * 2; let all = sent >= n; sent = sent.saturating_sub(n); all }).count();
        if !whole {
            break;
        }
    }
    text[typed..].iter().collect()
}

/// Waits until Ctrl and the others are up: with Ctrl down the letters would be shortcuts. False: they stay down.
fn no_modifiers(speaking: &impl Fn() -> bool) -> bool {
    let mut since = Instant::now();
    while [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN].iter().any(|k| is_down(k.0 as u32)) {
        if speaking() {
            since = Instant::now();
        } else if since.elapsed() > Duration::from_secs(20) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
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
