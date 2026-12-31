//! Checks the parts that talk to Windows, without the app's windows: `check sound`, `check keys`, `check typing`.
//! Made to run under Wine too.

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
            let (to, picked) = channel();
            keys::pick(move |k| to.send(k).unwrap()); wait(50);
            press(VK_INSERT, true); press(VK_INSERT, false); wait(100);
            println!("picked {:?}", picked.try_recv().ok().and_then(keys::name));
        }
        Some("typing") => {
            wait(1500);
            let into = typing::target();
            println!("typed: {}", typing::type_text("გამარჯობა, როგორ ხარ? Hello 123. ", into));
            println!("into another window: {}", typing::type_text("WRONG", into + 1));
            println!("copied: {:?}", clipboard::copy("ქართული"));
        }
        _ => println!("sound, keys or typing?"),
    }
}

#[cfg(not(windows))]
fn main() {}
