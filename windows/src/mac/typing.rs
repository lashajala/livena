//! Types text into the field that has the cursor, in any program.

use super::allow;
use super::keys::OURS;
use objc2_app_kit::NSWorkspace;
use objc2_core_graphics::*;
use std::time::{Duration, Instant};

/// The program that would get the text now.
pub fn target() -> isize {
    NSWorkspace::sharedWorkspace().frontmostApplication().map_or(0, |a| a.processIdentifier() as isize)
}

/// Whether the text was typed. If not (another program came to the front, or macOS does not let us), nothing was.
pub fn type_text(text: &str, into: isize) -> bool {
    // With Command or Control still down the letters would be shortcuts.
    let with = CGEventFlags::MaskControl | CGEventFlags::MaskAlternate | CGEventFlags::MaskShift | CGEventFlags::MaskCommand;
    let since = Instant::now();
    while CGEventSource::flags_state(CGEventSourceStateID::CombinedSessionState).intersects(with) {
        if since.elapsed() > Duration::from_secs(20) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if into == 0 || target() != into || !allow::typing() {
        return false;
    }
    let source = CGEventSource::new(CGEventSourceStateID::Private);
    for (i, some) in pieces(text).into_iter().enumerate() {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(12)); // slow programs lose keys that come all at once
        }
        for down in [true, false] {
            let Some(key) = CGEvent::new_keyboard_event(source.as_deref(), 0, down) else { return i > 0 };
            CGEvent::set_flags(Some(&key), CGEventFlags(0));
            CGEvent::set_integer_value_field(Some(&key), CGEventField::EventSourceUserData, OURS);
            unsafe { CGEvent::keyboard_set_unicode_string(Some(&key), some.len() as _, some.as_ptr()) };
            CGEvent::post(CGEventTapLocation::SessionEventTap, Some(&key));
        }
    }
    true
}

/// One key press carries at most 20 units of text. A letter that needs two is not cut in half.
fn pieces(text: &str) -> Vec<Vec<u16>> {
    let mut all: Vec<Vec<u16>> = vec![Vec::new()];
    for c in text.chars() {
        if all.last().is_some_and(|p| p.len() + c.len_utf16() > 20) {
            all.push(Vec::new());
        }
        all.last_mut().expect("there is one").extend_from_slice(c.encode_utf16(&mut [0; 2]));
    }
    all
}
