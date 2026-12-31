//! Watches the keyboard for the voice typing key, in every program. Only this one key matters: which other keys are
//! pressed is used to recognize shortcuts, and is neither kept nor written down.

use crate::hold::{Action, Hold};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Every keyboard has this one; newer ones have a Copilot key instead of the right Ctrl.
pub const DEFAULT: u32 = VK_LCONTROL.0 as u32;
/// Marks what `typing` types, so that it is not taken for the user's keys.
pub const OURS: usize = 0x4C69_7665;

/// Keys that can be held for voice typing, with the name shown for them.
pub fn name(key: u32) -> Option<String> {
    Some(match VIRTUAL_KEY(key as u16) {
        VK_RCONTROL => "Right Ctrl".into(),
        VK_LCONTROL => "Left Ctrl".into(),
        VK_RSHIFT => "Right Shift".into(),
        VK_INSERT => "Insert".into(),
        VK_PAUSE => "Pause".into(),
        VK_SCROLL => "Scroll Lock".into(),
        k if (VK_F1.0..=VK_F24.0).contains(&k.0) => format!("F{}", k.0 - VK_F1.0 + 1),
        _ => return None,
    })
}

/// Ctrl and Shift do nothing alone, so programs may see them too. The others would act on their own while held.
fn is_modifier(key: u32) -> bool {
    matches!(VIRTUAL_KEY(key as u16), VK_RCONTROL | VK_LCONTROL | VK_RSHIFT)
}

enum Input {
    Key(u32, bool),
    /// A mouse button or the wheel, while the voice typing key is down.
    Mouse,
    /// The voice typing key is this one now.
    Use(u32),
    /// The next key that is pressed is told to this.
    Pick(Box<dyn FnOnce(u32) + Send>),
    PickNothing,
}

static INPUT: OnceLock<Mutex<Sender<Input>>> = OnceLock::new();
static KEY: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static FROM_HOOK: std::cell::OnceCell<Sender<Input>> = const { std::cell::OnceCell::new() };
    /// Only there while the voice typing key is down, because it slows every move of the mouse a little.
    static MOUSE_HOOK: std::cell::Cell<Option<HHOOK>> = const { std::cell::Cell::new(None) };
}

fn send(input: Input) {
    if let Some(to) = INPUT.get() {
        let _ = to.lock().unwrap().send(input);
    }
}

/// Starts watching. `act` is called from its own thread. Call once.
pub fn watch(key: u32, act: impl FnMut(Action) + Send + 'static) {
    let (to, input) = channel();
    let from_hook = to.clone();
    if INPUT.set(Mutex::new(to)).is_err() {
        return;
    }
    KEY.store(key, Ordering::Relaxed);
    std::thread::Builder::new().name("keys".into()).spawn(move || decide(key, input, act)).expect("a thread");
    std::thread::Builder::new()
        .name("keyboard".into())
        .spawn(move || unsafe {
            FROM_HOOK.with(|f| f.set(from_hook).ok());
            // Windows drops a hook that answers slowly, so this thread does nothing else.
            let Ok(_hook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), None, 0) else { return };
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {}
        })
        .expect("a thread");
}

pub fn use_key(key: u32) {
    KEY.store(key, Ordering::Relaxed);
    send(Input::Use(key));
}

pub fn pick(told: impl FnOnce(u32) + Send + 'static) {
    send(Input::Pick(Box::new(told)));
}

pub fn pick_nothing() {
    send(Input::PickNothing);
}

/// Is this key down now?
pub fn is_down(key: u32) -> bool {
    unsafe { GetAsyncKeyState(key as i32) as u16 & 0x8000 != 0 }
}

fn from_hook(input: Input) {
    FROM_HOOK.with(|f| f.get().map(|f| f.send(input)));
}

unsafe extern "system" fn on_mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && matches!(w.0 as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN | WM_MOUSEWHEEL | WM_MOUSEHWHEEL) {
        from_hook(Input::Mouse);
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

fn watch_mouse(yes: bool) {
    let hook = MOUSE_HOOK.take();
    MOUSE_HOOK.set(match hook {
        None if yes => unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), None, 0) }.ok(),
        Some(h) if !yes => {
            let _ = unsafe { UnhookWindowsHookEx(h) };
            None
        }
        same => same,
    });
}

unsafe extern "system" fn on_key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
        if k.dwExtraInfo != OURS {
            let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            from_hook(Input::Key(k.vkCode, down));
            if KEY.load(Ordering::Relaxed) == k.vkCode {
                watch_mouse(down);
                if !is_modifier(k.vkCode) {
                    return LRESULT(1);
                }
            }
        }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

fn decide(mut key: u32, input: Receiver<Input>, mut act: impl FnMut(Action)) {
    let start = Instant::now();
    let now = || start.elapsed().as_secs_f64();
    let mut hold = Hold::new(key);
    let mut key_down = false; // Windows does not know it of a swallowed key
    let mut just_picked = None; // still down from choosing it
    let mut picking: Option<Box<dyn FnOnce(u32) + Send>> = None;
    loop {
        let got = match hold.wait(now()) {
            None => input.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(s) => input.recv_timeout(Duration::from_secs_f64(s)),
        };
        let action = match got {
            Ok(Input::Key(k, down)) => {
                if k == key {
                    key_down = down;
                }
                if picking.is_some() {
                    if down {
                        just_picked = Some(k);
                        (picking.take().expect("just seen"))(k);
                    }
                    continue;
                }
                if just_picked == Some(k) {
                    if !down {
                        just_picked = None;
                    }
                    continue;
                }
                hold.event(k, down, now())
            }
            Ok(Input::Mouse) => hold.mouse(now()),
            Ok(Input::Use(k)) => {
                key = k;
                key_down = false;
                hold.set_key(k)
            }
            Ok(Input::Pick(told)) => {
                picking = Some(told);
                None
            }
            Ok(Input::PickNothing) => {
                picking = None;
                None
            }
            Err(RecvTimeoutError::Timeout) => hold.tick(now(), |k| if k == key && !is_modifier(k) { key_down } else { is_down(k) }),
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if let Some(a) = action {
            act(a);
        }
    }
}
