//! Checks the parts that talk to Windows, without the app's windows: `check sound`, `check keys`, `check typing`.
//! Made to run under Wine too.

#[cfg(windows)]
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};

#[cfg(windows)]
static SEEN: std::sync::Mutex<Vec<(u32, bool)>> = std::sync::Mutex::new(Vec::new());

#[cfg(windows)]
unsafe extern "system" fn see(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let key = (*(l.0 as *const KBDLLHOOKSTRUCT)).vkCode;
        SEEN.lock().unwrap().push((key, matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN)));
        CallNextHookEx(None, code, w, l)
    }
}

#[cfg(windows)]
fn main() {
    use livena::hold::Action;
    use livena::win::{audio::*, clipboard, keys, typing};
    use std::sync::mpsc::channel;
    use std::time::{Duration, Instant};
    use windows::Win32::UI::Input::KeyboardAndMouse::*;

    let press = |key: VIRTUAL_KEY, down: bool| unsafe {
        let flags = if down { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_KEYUP };
        let flags = if key == VK_RCONTROL { flags | KEYEVENTF_EXTENDEDKEY } else { flags };
        let i = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, dwFlags: flags, ..Default::default() } } };
        assert_eq!(SendInput(&[i], size_of::<INPUT>() as i32), 1);
    };
    let wait = |ms| std::thread::sleep(Duration::from_millis(ms));

    match std::env::args().nth(1).as_deref() {
        Some("sound") => {
            for (name, source) in [("computer", Source::Computer), ("microphone", Source::Microphone)] {
                let (to, sound) = channel();
                let (bad, failed) = channel();
                let start = Instant::now();
                let c = Capture::start(source, move |s| to.send(s).unwrap(), move |p| bad.send(p).unwrap());
                wait(3000);
                drop(c);
                let all: Vec<f32> = sound.iter().flatten().collect();
                let loudest = all.iter().fold(0f32, |a, x| a.max(x.abs()));
                println!("{name}: {:.2} s of sound in {:.2} s, loudest {loudest:.3}, problem {:?}", all.len() as f64 / 16000.0, start.elapsed().as_secs_f64(), failed.try_recv().ok());
            }
        }
        Some("keys") => {
            // First, so that it sees only what programs get
            std::thread::spawn(|| unsafe {
                let _hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(see), None, 0).unwrap();
                let mut m = MSG::default();
                while GetMessageW(&mut m, None, 0, 0).as_bool() {}
            });
            wait(300);
            let (to, acts) = channel();
            keys::watch(VK_RCONTROL.0 as u32, move |a| to.send(a).unwrap());
            wait(500);
            let step = |name: &str, want: &[Action]| {
                wait(200);
                let got: Vec<Action> = acts.try_iter().collect();
                println!("{} {name}: {got:?}", if got == want { "ok  " } else { "FAIL" });
            };
            press(VK_RCONTROL, true); wait(600);
            step("hold", &[Action::Start]);
            press(VK_RCONTROL, false);
            step("let go", &[Action::Finish]);
            press(VK_RCONTROL, true); wait(60); press(VK_RCONTROL, false); wait(300);
            step("tap", &[]);
            press(VK_RCONTROL, true); wait(60); press(VK_K, true); press(VK_K, false); wait(400); press(VK_RCONTROL, false);
            step("Ctrl + K", &[]); // not C, which would stop the program in the console
            press(VK_LCONTROL, true); wait(500); press(VK_LCONTROL, false);
            step("left Ctrl", &[]);
            // Ctrl + wheel, before and just after it has started
            let wheel = || unsafe { SendInput(&[INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: MOUSEEVENTF_WHEEL, mouseData: 120, ..Default::default() } } }], size_of::<INPUT>() as i32) };
            press(VK_RCONTROL, true); wait(100); wheel(); wait(500); press(VK_RCONTROL, false);
            step("Ctrl + wheel", &[]);
            press(VK_RCONTROL, true); wait(600); wheel(); wait(100); press(VK_RCONTROL, false);
            step("Ctrl, then the wheel", &[Action::Start, Action::Cancel]);
            keys::use_key(VK_F8.0 as u32); wait(50);
            press(VK_F8, true); wait(500); press(VK_F8, false);
            step("F8 instead", &[Action::Start, Action::Finish]);
            let pick = |down: &[VIRTUAL_KEY], want: Option<&str>| {
                let (to, picked) = channel();
                keys::pick(move |k| to.send(k).unwrap()); wait(50);
                for k in down { press(*k, true); wait(30); }
                for k in down.iter().rev() { press(*k, false); wait(30); }
                keys::pick_nothing();
                let got = picked.try_recv().ok().flatten();
                let name = got.and_then(keys::name);
                println!("{} choose {down:?}: {name:?}", if name.as_deref() == want { "ok  " } else { "FAIL" });
                got.unwrap_or_default()
            };
            pick(&[VK_INSERT], Some("Insert"));
            pick(&[VK_LCONTROL], Some("Left Ctrl"));
            pick(&[VK_W], None);
            pick(&[VK_LSHIFT, VK_W], None);
            pick(&[VK_LMENU], None);
            pick(&[VK_LMENU, VK_F4], None);
            pick(&[VK_LCONTROL, VK_LSHIFT], None);
            pick(&[VK_ESCAPE], None);
            pick(&[VK_LMENU, VK_X], Some("Alt + X"));
            pick(&[VK_LCONTROL, VK_LSHIFT, VK_F9], Some("Ctrl + Shift + F9"));
            let choice = pick(&[VK_LCONTROL, VK_LMENU, VK_K], Some("Ctrl + Alt + K"));
            keys::use_key(choice); wait(50);
            step("choosing starts nothing", &[]);
            let both = |down| { press(VK_LCONTROL, down); press(VK_LMENU, down) };
            both(true); press(VK_K, true); wait(300); press(VK_K, true); wait(300);
            step("hold the combination", &[Action::Start]);
            both(false); wait(50); press(VK_K, true); wait(500); press(VK_K, false);
            step("let go of Ctrl and Alt first", &[Action::Finish]);
            both(true); press(VK_K, true); wait(60); press(VK_K, false); both(false); wait(400);
            step("tap the combination", &[]);
            press(VK_LCONTROL, true); press(VK_K, true); wait(500); press(VK_K, false); press(VK_LCONTROL, false);
            step("only a part of it", &[]);
            // A short press reaches programs, together with its Ctrl, however fast and in whatever order it is let go
            keys::use_key(1 << 16 | VK_K.0 as u32); wait(50);
            let short = |name: &str, let_go: [VIRTUAL_KEY; 2], gap: u64| {
                let mut wrong = Vec::new();
                for _ in 0..40 {
                    SEEN.lock().unwrap().clear();
                    press(VK_LCONTROL, true); press(VK_K, true); wait(gap);
                    for k in let_go { press(k, false); wait(gap); }
                    wait(15);
                    let seen = std::mem::take(&mut *SEEN.lock().unwrap());
                    let want = [(VK_LCONTROL, true), (VK_K, true), (VK_K, false), (VK_LCONTROL, false)].map(|(k, down)| (k.0 as u32, down));
                    if seen != want { wrong.push(seen); }
                }
                println!("{} {name}: {} of 40 wrong {:x?}", if wrong.is_empty() { "ok  " } else { "FAIL" }, wrong.len(), wrong.first());
            };
            short("short press, K first", [VK_K, VK_LCONTROL], 0);
            short("short press, Ctrl first", [VK_LCONTROL, VK_K], 0);
            short("short press, K first, slower", [VK_K, VK_LCONTROL], 10);
            short("short press, Ctrl first, slower", [VK_LCONTROL, VK_K], 10);
            step("and nothing starts", &[]);
        }
        Some("typing") => {
            wait(1500);
            let into = typing::target();
            println!("not typed: {:?}", typing::type_text("გამარჯობა, როგორ ხარ? Hello 123. ", into, || false));
            println!("not typed into another window: {:?}", typing::type_text("WRONG", into + 1, || false));
            println!("copied: {:?}", clipboard::copy("ქართული"));
        }
        _ => println!("sound, keys or typing?"),
    }
}

#[cfg(not(windows))]
fn main() {}
