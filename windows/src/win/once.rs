//! Only one Livena runs at a time: starting it again brings the running one to the front.

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};

pub struct First(isize);

/// None: it runs already, and was told to show itself.
pub fn first() -> Option<First> {
    unsafe {
        let event = CreateEventW(None, false, false, w!("Local\\ge.livena.desktop.show")).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // Lets the other one come to the front, which Windows allows only the program in use to do.
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let _ = SetEvent(event);
            return None;
        }
        Some(First(event.0 as isize))
    }
}

impl First {
    pub fn when_started_again(&self, show: impl Fn() + Send + 'static) {
        let event = self.0;
        std::thread::spawn(move || while unsafe { WaitForSingleObject(HANDLE(event as *mut _), INFINITE) } == WAIT_OBJECT_0 { show() });
    }
}

pub fn complain(text: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(text), w!("Livena"), MB_ICONERROR) };
}

pub fn windows_is_georgian() -> bool {
    unsafe { GetUserDefaultUILanguage() & 0x3FF == 0x37 }
}
