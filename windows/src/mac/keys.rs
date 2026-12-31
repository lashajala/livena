//! Watches the keyboard for the voice typing key, in every program. Only this one key matters: which other keys are pressed
//! is used to recognize shortcuts, and is neither kept nor written down.
//!
//! Programs get every key too; Livena only listens. So only keys that do nothing on their own can be chosen.

use crate::hold::{Action, Hold};
use objc2_core_foundation::{CFMachPort, CFRunLoop, kCFRunLoopCommonModes};
use objc2_core_graphics::*;
use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Left Control: every Mac has it.
pub const DEFAULT: u32 = 59;
/// Marks what Livena types, so that it is not taken for the user's keys.
pub const OURS: i64 = 0x4C69_7665;

const ESCAPE: u32 = 53;

/// The keys that go with others: number, name, which bit says that this very one is down, and which says that one of its kind is.
const MODIFIERS: [(u32, &str, u64, CGEventFlags); 8] = [
    (59, "Left Control", 0x1, CGEventFlags::MaskControl),
    (62, "Right Control", 0x2000, CGEventFlags::MaskControl),
    (58, "Left Option", 0x20, CGEventFlags::MaskAlternate),
    (61, "Right Option", 0x40, CGEventFlags::MaskAlternate),
    (55, "Left Command", 0x8, CGEventFlags::MaskCommand),
    (54, "Right Command", 0x10, CGEventFlags::MaskCommand),
    (56, "Left Shift", 0x2, CGEventFlags::MaskShift),
    (60, "Right Shift", 0x4, CGEventFlags::MaskShift),
];
const ANY_SIDE: u64 = 0x207F;

/// The name of a key that can be held for voice typing. None: it cannot be used.
pub fn name(key: u32) -> Option<String> {
    // The left Command and Shift are held for something else all the time.
    if let Some(m) = MODIFIERS.iter().find(|m| m.0 == key && key != 55 && key != 56) {
        return Some(m.1.into());
    }
    let f = match key {
        105 => 13,
        107 => 14,
        113 => 15,
        106 => 16,
        64 => 17,
        79 => 18,
        80 => 19,
        90 => 20,
        _ => return None,
    };
    Some(format!("F{f}"))
}

/// Told the key, or None if Esc was pressed.
type Told = Box<dyn FnOnce(Option<u32>) + Send>;

enum Input {
    Key(u32, bool),
    /// A mouse button or the wheel.
    Mouse,
    /// The voice typing key is this one now.
    Use(u32),
    /// The next key that is pressed is told to this.
    Pick(Told),
    PickNothing,
}

static INPUT: OnceLock<Mutex<Sender<Input>>> = OnceLock::new();

fn send(input: Input) {
    if let Some(to) = INPUT.get() {
        let _ = to.lock().unwrap().send(input);
    }
}

/// Starts watching, as soon as macOS allows it. `act` is called from its own thread. Call once.
pub fn watch(key: u32, act: impl FnMut(Action) + Send + 'static) {
    let (to, input) = channel();
    if INPUT.set(Mutex::new(to)).is_err() {
        return;
    }
    // Without this macOS lets a program without windows sleep, and it would hear of the key too late.
    let why = NSString::from_str("the voice typing key");
    let awake = NSProcessInfo::processInfo().beginActivityWithOptions_reason(NSActivityOptions::UserInitiatedAllowingIdleSystemSleep, &why);
    std::mem::forget(awake); // for as long as Livena runs
    std::thread::Builder::new().name("keys".into()).spawn(move || decide(key, input, act)).expect("a thread");
    std::thread::Builder::new()
        .name("keyboard".into())
        .spawn(|| {
            while !listen() {
                std::thread::sleep(Duration::from_secs(1));
            }
        })
        .expect("a thread");
}

pub fn use_key(key: u32) {
    send(Input::Use(key));
}

pub fn pick(told: impl FnOnce(Option<u32>) + Send + 'static) {
    send(Input::Pick(Box::new(told)));
}

pub fn pick_nothing() {
    send(Input::PickNothing);
}

fn is_down(key: u32) -> bool {
    CGEventSource::key_state(CGEventSourceStateID::CombinedSessionState, key as u16)
}

/// False: not allowed yet. Otherwise it does not come back.
fn listen() -> bool {
    // Without this check macOS would ask right at the start, before anyone knows what for.
    if !CGPreflightListenEventAccess() {
        return false;
    }
    let kinds = [CGEventType::KeyDown, CGEventType::KeyUp, CGEventType::FlagsChanged, CGEventType::LeftMouseDown, CGEventType::RightMouseDown, CGEventType::OtherMouseDown, CGEventType::ScrollWheel];
    let mask = kinds.iter().fold(0, |all, k| all | 1u64 << k.0);
    // The callback has to turn the tap on again now and then, so it needs to know it.
    let me: &'static OnceLock<usize> = Box::leak(Box::default());
    let tap = unsafe {
        CGEvent::tap_create(CGEventTapLocation::SessionEventTap, CGEventTapPlacement::HeadInsertEventTap, CGEventTapOptions::ListenOnly, mask, Some(on_event), me as *const _ as *mut c_void)
    };
    let Some(tap) = tap else { return false };
    let _ = me.set(&*tap as *const CFMachPort as usize);
    let Some(source) = CFMachPort::new_run_loop_source(None, Some(&tap), 0) else { return false };
    let Some(run) = CFRunLoop::current() else { return false };
    run.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
    CGEvent::tap_enable(&tap, true);
    eprintln!("keyboard: watching");
    CFRunLoop::run();
    true
}

unsafe extern "C-unwind" fn on_event(_: CGEventTapProxy, kind: CGEventType, event: NonNull<CGEvent>, me: *mut c_void) -> *mut CGEvent {
    let e = Some(unsafe { event.as_ref() });
    match kind {
        CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput => {
            if let Some(tap) = unsafe { &*(me as *const OnceLock<usize>) }.get() {
                CGEvent::tap_enable(unsafe { &*(*tap as *const CFMachPort) }, true);
            }
        }
        _ if CGEvent::integer_value_field(e, CGEventField::EventSourceUserData) == OURS => {}
        CGEventType::KeyDown | CGEventType::KeyUp => send(Input::Key(key_of(e), kind == CGEventType::KeyDown)),
        CGEventType::FlagsChanged => {
            let key = key_of(e);
            if let Some((_, _, this, kind)) = MODIFIERS.iter().find(|m| m.0 == key) {
                let flags = CGEvent::flags(e);
                // Keys that a program presses may come without the side.
                let down = if flags.0 & ANY_SIDE != 0 { flags.0 & this != 0 } else { flags.contains(*kind) };
                send(Input::Key(key, down));
            }
        }
        // The page still rolls on after the fingers have left: that is not a person at the wheel.
        CGEventType::ScrollWheel if CGEvent::integer_value_field(e, CGEventField::ScrollWheelEventMomentumPhase) != 0 => {}
        _ => send(Input::Mouse),
    }
    event.as_ptr()
}

fn key_of(e: Option<&CGEvent>) -> u32 {
    CGEvent::integer_value_field(e, CGEventField::KeyboardEventKeycode) as u32
}

/// Finds out which key is chosen. Control and the like are chosen when they are let go, since a key may still follow.
#[derive(Default)]
struct Picking {
    told: Option<Told>,
    first: Option<u32>,
    more: bool,
}

impl Picking {
    fn key(&mut self, key: u32, down: bool) {
        if !MODIFIERS.iter().any(|m| m.0 == key) {
            if down {
                // With another one it is a combination, which has no name here.
                self.tell(if self.first.is_some() { Some(u32::MAX) } else if key == ESCAPE { None } else { Some(key) });
            }
        } else if down {
            self.more |= self.first.is_some_and(|f| f != key);
            self.first.get_or_insert(key);
        } else if self.first.is_some() {
            self.tell(Some(if self.more { u32::MAX } else { key }));
        }
    }

    fn tell(&mut self, key: Option<u32>) {
        if let Some(told) = std::mem::take(self).told {
            told(key);
        }
    }
}

fn decide(key: u32, input: Receiver<Input>, mut act: impl FnMut(Action)) {
    let start = Instant::now();
    let now = || start.elapsed().as_secs_f64();
    let mut hold = Hold::new(key);
    let mut picking = Picking::default();
    loop {
        let got = match hold.wait(now()) {
            None => input.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(s) => input.recv_timeout(Duration::from_secs_f64(s)),
        };
        let action = match got {
            Ok(Input::Key(k, down)) if picking.told.is_some() => {
                picking.key(k, down);
                None
            }
            Ok(Input::Key(k, down)) => hold.event(k, down, now()),
            Ok(Input::Mouse) => hold.mouse(now()),
            Ok(Input::Use(k)) => hold.set_key(k),
            Ok(Input::Pick(told)) => {
                picking = Picking { told: Some(told), ..Picking::default() };
                None
            }
            Ok(Input::PickNothing) => {
                picking = Picking::default();
                None
            }
            Err(RecvTimeoutError::Timeout) => hold.tick(now(), is_down),
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if let Some(a) = action {
            act(a);
        }
    }
}
