//! What the user has to allow in System Settings, and how to ask for it. The sound of other programs is not here: macOS
//! asks for it when Listen starts, and does not tell programs what was answered (see `audio`).

use objc2_app_kit::NSWorkspace;
use objc2_application_services::{AXIsProcessTrusted, AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt};
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
use objc2_core_foundation::{CFBoolean, CFDictionary};
use objc2_core_graphics::{CGPreflightListenEventAccess, CGPreflightPostEventAccess, CGRequestListenEventAccess};
use objc2_foundation::{NSProcessInfo, NSString, NSURL};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Serialize)]
pub struct Allowed {
    microphone: bool,
    /// To notice the voice typing key.
    keys: bool,
    /// To type into other programs.
    typing: bool,
    /// What System Settings calls that; it had three names in two years.
    typing_name: &'static str,
}

pub fn allowed() -> Allowed {
    let v = NSProcessInfo::processInfo().operatingSystemVersion();
    let typing_name = match (v.majorVersion, v.minorVersion) {
        (..27, _) => "Accessibility",
        (27, ..3) => "Device Control and Data Access",
        _ => "System & App Protection Override",
    };
    Allowed { microphone: microphone() == AVAuthorizationStatus::Authorized, keys: CGPreflightListenEventAccess(), typing: typing(), typing_name }
}

pub fn microphone() -> AVAuthorizationStatus {
    let Some(audio) = (unsafe { AVMediaTypeAudio }) else { return AVAuthorizationStatus::Denied };
    unsafe { AVCaptureDevice::authorizationStatusForMediaType(audio) }
}

/// Shows the question of macOS, which it does only once. `answered` is called from another thread.
pub fn ask_microphone(answered: impl Fn(bool) + Send + 'static) {
    let answered = block2::RcBlock::new(move |yes: objc2::runtime::Bool| answered(yes.as_bool()));
    if let Some(audio) = unsafe { AVMediaTypeAudio } {
        unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(audio, &answered) };
    }
}

pub fn typing() -> bool {
    CGPreflightPostEventAccess() || unsafe { AXIsProcessTrusted() }
}

/// The first time macOS asks by itself, and puts Livena in its list. After that only System Settings can change it.
pub fn ask(what: &str) {
    static KEYS: AtomicBool = AtomicBool::new(false);
    static TYPING: AtomicBool = AtomicBool::new(false);
    match what {
        "microphone" if microphone() == AVAuthorizationStatus::NotDetermined => ask_microphone(|_| {}),
        "microphone" => open("Privacy_Microphone"),
        "keys" if !KEYS.swap(true, Ordering::Relaxed) => {
            CGRequestListenEventAccess();
        }
        "keys" => open("Privacy_ListenEvent"),
        "typing" if !TYPING.swap(true, Ordering::Relaxed) => {
            let options = CFDictionary::from_slices(&[unsafe { kAXTrustedCheckOptionPrompt }], &[CFBoolean::new(true)]);
            unsafe { AXIsProcessTrustedWithOptions(Some(options.as_opaque())) };
        }
        "typing" => open("Privacy_Accessibility"),
        _ => {}
    }
}

fn open(page: &str) {
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(&format!("x-apple.systempreferences:com.apple.preference.security?{page}"))) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}
