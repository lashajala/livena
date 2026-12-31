//! Watches the keyboard for the voice typing key, in every program. Only this one key or combination matters: which other
//! keys are pressed is used to recognize shortcuts, and is neither kept nor written down.
//!
//! A choice is one number: the key, and above its 16 bits the Ctrl, Alt, Shift and Windows keys that go with it.

use crate::hold::{Action, Hold};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Every keyboard has this one.
pub const DEFAULT: u32 = VK_LCONTROL.0 as u32;
/// Marks what Livena types, so that it is not taken for the user's keys.
pub const OURS: usize = 0x4C69_7665;

const CTRL: u32 = 1 << 16;
const ALT: u32 = 2 << 16;
const SHIFT: u32 = 4 << 16;
const WIN: u32 = 8 << 16;

fn split(choice: u32) -> (u32, u32) {
    (choice & 0xFFFF, choice & !0xFFFF)
}

/// The name of a choice, such as "Left Ctrl" or "Ctrl + Alt + X". None: it cannot be used for voice typing.
pub fn name(choice: u32) -> Option<String> {
    let (key, with) = split(choice);
    let k = VIRTUAL_KEY(key as u16);
    if with == 0 {
        match k {
            VK_RCONTROL => return Some("Right Ctrl".into()),
            VK_LCONTROL => return Some("Left Ctrl".into()),
            VK_RSHIFT => return Some("Right Shift".into()),
            _ => {}
        }
    }
    let (name, types) = match k {
        VK_INSERT => ("Insert".into(), false),
        VK_PAUSE => ("Pause".into(), false),
        VK_SCROLL => ("Scroll Lock".into(), false),
        k if (VK_F1.0..=VK_F24.0).contains(&k.0) => (format!("F{}", k.0 - VK_F1.0 + 1), false),
        // These do something on their own, so they need Ctrl, Alt or the Windows key.
        VK_SPACE => ("Space".into(), true),
        VK_HOME => ("Home".into(), true),
        VK_END => ("End".into(), true),
        VK_PRIOR => ("Page Up".into(), true),
        VK_NEXT => ("Page Down".into(), true),
        VK_LEFT => ("←".into(), true),
        VK_RIGHT => ("→".into(), true),
        VK_UP => ("↑".into(), true),
        VK_DOWN => ("↓".into(), true),
        VK_OEM_1 => (";".into(), true),
        VK_OEM_2 => ("/".into(), true),
        VK_OEM_3 => ("`".into(), true),
        VK_OEM_4 => ("[".into(), true),
        VK_OEM_5 => ("\\".into(), true),
        VK_OEM_6 => ("]".into(), true),
        VK_OEM_7 => ("'".into(), true),
        VK_OEM_PLUS => ("=".into(), true),
        VK_OEM_MINUS => ("-".into(), true),
        VK_OEM_COMMA => (",".into(), true),
        VK_OEM_PERIOD => (".".into(), true),
        k if (VK_NUMPAD0.0..=VK_NUMPAD9.0).contains(&k.0) => (format!("Num {}", k.0 - VK_NUMPAD0.0), true),
        k if (VK_0.0..=VK_9.0).contains(&k.0) || (VK_A.0..=VK_Z.0).contains(&k.0) => ((k.0 as u8 as char).to_string(), true),
        _ => return None,
    };
    // Windows locks the screen with Windows + L whatever programs do, and Alt + F4 is too easy to need.
    if types && with & !SHIFT == 0 || choice == WIN | VK_L.0 as u32 || choice == ALT | VK_F4.0 as u32 {
        return None;
    }
    let with = [(CTRL, "Ctrl + "), (ALT, "Alt + "), (SHIFT, "Shift + "), (WIN, "Win + ")].iter().filter(|(k, _)| with & k != 0).map(|(_, n)| *n);
    Some(with.collect::<String>() + &name)
}

/// Which of the keys that go with others this one is; 0: none.
fn modifier(key: u32) -> u32 {
    match VIRTUAL_KEY(key as u16) {
        VK_LCONTROL | VK_RCONTROL => CTRL,
        VK_LMENU | VK_RMENU => ALT,
        VK_LSHIFT | VK_RSHIFT => SHIFT,
        VK_LWIN | VK_RWIN => WIN,
        _ => 0,
    }
}

fn modifiers_down() -> u32 {
    [(VK_CONTROL, CTRL), (VK_MENU, ALT), (VK_SHIFT, SHIFT), (VK_LWIN, WIN), (VK_RWIN, WIN)].iter().filter(|(k, _)| is_down(k.0 as u32)).fold(0, |all, (_, m)| all | m)
}

/// Told the choice, or None if Esc was pressed.
type Told = Box<dyn FnOnce(Option<u32>) + Send>;

enum Input {
    /// A key, whether it went down, and the Ctrl, Alt, Shift and Windows keys that were down just before.
    Key(u32, bool, u32),
    /// A mouse button or the wheel, while the voice typing key is down.
    Mouse,
    /// The voice typing key is this one now.
    Use(u32),
    /// The next key or combination that is pressed is told to this.
    Pick(Told),
    PickNothing,
}

static INPUT: OnceLock<Mutex<Sender<Input>>> = OnceLock::new();
static KEY: AtomicU32 = AtomicU32::new(0);
/// A key is being chosen: until it is, no program gets keys.
static PICKING: AtomicBool = AtomicBool::new(false);
/// The key of the combination is down, no program knows of it, and voice typing has not started: programs get it if it never does.
static OWED: AtomicBool = AtomicBool::new(false);

thread_local! {
    static FROM_HOOK: std::cell::OnceCell<Sender<Input>> = const { std::cell::OnceCell::new() };
    /// Keys that are down and that no program knows of.
    static TAKEN: std::cell::RefCell<Vec<u32>> = const { std::cell::RefCell::new(Vec::new()) };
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
    OWED.store(false, Ordering::Relaxed);
    KEY.store(key, Ordering::Relaxed);
    send(Input::Use(key));
}

pub fn pick(told: impl FnOnce(Option<u32>) + Send + 'static) {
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
        give_back();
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

/// Whether programs may have this key too.
fn pass_on(key: u32, down: bool) -> bool {
    let (ours, with) = split(KEY.load(Ordering::Relaxed));
    let is = modifier(key);
    let now = modifiers_down();
    if !(down && (key == ours || is & with != 0)) {
        give_back(); // before programs hear of this one, so that Ctrl and the others are still down for them
    }
    if is == 0 && TAKEN.with_borrow(|t| t.contains(&key)) {
        // It repeats while it is down.
        if !down {
            TAKEN.with_borrow_mut(|t| t.retain(|k| *k != key));
            if key == ours {
                watch_mouse(false);
            }
            from_hook(Input::Key(key, false, now));
        }
        return false;
    }
    if is == 0 && down && is_down(key) {
        return true; // programs know that it is down, so they must hear when it is let go
    }
    let take = || TAKEN.with_borrow_mut(|t| t.push(key));
    if PICKING.load(Ordering::Relaxed) {
        from_hook(Input::Key(key, down, now));
        if is == 0 && down {
            take();
            return false;
        }
        return true;
    }
    if is == 0 && key == ours {
        if !down || now != with {
            return true;
        }
        take();
        OWED.store(true, Ordering::Relaxed);
        if with & (ALT | WIN) != 0 {
            keep_menus_closed();
        }
        watch_mouse(true);
        from_hook(Input::Key(key, true, now));
        return false;
    }
    from_hook(Input::Key(key, down, now));
    if key == ours {
        watch_mouse(down);
    } else if !down && is & with != 0 && TAKEN.with_borrow(|t| t.contains(&ours)) {
        // Letting go of any part of a combination ends it.
        watch_mouse(false);
        from_hook(Input::Key(ours, false, now));
    }
    true
}

unsafe extern "system" fn on_key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
        if k.dwExtraInfo != OURS && !pass_on(k.vkCode, matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN)) {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

fn press(keys: &[(VIRTUAL_KEY, bool)]) {
    let input: Vec<INPUT> = keys
        .iter()
        .map(|&(key, down)| {
            let far = matches!(key, VK_INSERT | VK_HOME | VK_END | VK_PRIOR | VK_NEXT | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_LWIN);
            let flags = if down { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_KEYUP } | if far { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
            let scan = unsafe { MapVirtualKeyW(key.0 as u32, MAPVK_VK_TO_VSC) } as u16;
            INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: OURS } } }
        })
        .collect();
    unsafe { SendInput(&input, size_of::<INPUT>() as i32) };
}

/// Alt or the Windows key alone would open a menu when it is let go. A key that means nothing keeps it closed.
fn keep_menus_closed() {
    press(&[(VIRTUAL_KEY(0xE8), true), (VIRTUAL_KEY(0xE8), false)]);
}

/// It was only a short press: programs get it now, as if Livena were not there.
fn give_back() {
    if OWED.swap(false, Ordering::Relaxed) {
        let key = VIRTUAL_KEY(split(KEY.load(Ordering::Relaxed)).0 as u16);
        press(&[(key, true), (key, false)]);
    }
}

/// Finds out from key presses what is chosen.
#[derive(Default)]
struct Picking {
    told: Option<Told>,
    /// Ctrl, Alt, Shift or the Windows key that was pressed first, and whether another one followed. Alone they are chosen
    /// when they are let go, since a key may still follow.
    first: Option<u32>,
    more: bool,
}

impl Picking {
    fn key(&mut self, key: u32, down: bool, with: u32) {
        let is = modifier(key);
        if is == 0 {
            if down {
                self.tell(if key == VK_ESCAPE.0 as u32 && with == 0 { None } else { Some(key | with) });
            }
        } else if down {
            if is & (ALT | WIN) != 0 {
                keep_menus_closed();
            }
            self.more |= self.first.is_some_and(|f| f != key) || self.first.is_none() && with != 0;
            self.first.get_or_insert(key);
        } else if self.first.is_some() && with & !is == 0 {
            let both = if self.more { with } else { 0 };
            self.tell(Some(key | both)); // two of them without a key cannot be used, and have no name
        }
    }

    fn tell(&mut self, choice: Option<u32>) {
        PICKING.store(false, Ordering::Relaxed);
        if let Some(told) = std::mem::take(self).told {
            told(choice);
        }
    }
}

fn decide(mut choice: u32, input: Receiver<Input>, mut act: impl FnMut(Action)) {
    let start = Instant::now();
    let now = || start.elapsed().as_secs_f64();
    let mut hold = Hold::new(split(choice).0);
    let mut key_down = false; // Windows does not know it of a key that no program gets
    let mut picking = Picking::default();
    loop {
        let (key, with) = split(choice);
        let got = match hold.wait(now()) {
            None => input.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(s) => input.recv_timeout(Duration::from_secs_f64(s)),
        };
        let action = match got {
            Ok(Input::Key(k, down, others)) => {
                if k == key {
                    key_down = down;
                }
                if picking.told.is_some() {
                    picking.key(k, down, others);
                    continue;
                }
                if modifier(k) & with != 0 {
                    continue; // part of the combination
                }
                hold.event(k, down, now())
            }
            Ok(Input::Mouse) => hold.mouse(now()),
            Ok(Input::Use(k)) => {
                choice = k;
                key_down = false;
                hold.set_key(split(k).0)
            }
            Ok(Input::Pick(told)) => {
                picking = Picking { told: Some(told), ..Picking::default() };
                PICKING.store(true, Ordering::Relaxed);
                None
            }
            Ok(Input::PickNothing) => {
                picking = Picking::default();
                PICKING.store(false, Ordering::Relaxed);
                None
            }
            Err(RecvTimeoutError::Timeout) => hold.tick(now(), |k| if k == key && modifier(k) == 0 { key_down && modifiers_down() & with == with } else { is_down(k) }),
            Err(RecvTimeoutError::Disconnected) => return,
        };
        match action {
            // It was let go at this very moment, and programs have it already.
            Some(Action::Start) if modifier(key) == 0 && !OWED.swap(false, Ordering::Relaxed) => {
                hold.set_key(key);
            }
            Some(Action::Tap) => give_back(), // if another key was down all the time
            None => {}
            Some(a) => act(a),
        }
    }
}
