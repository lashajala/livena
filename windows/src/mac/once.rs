//! Only one Livena runs at a time. macOS takes care of that, and `app` hears when it is opened again.

use objc2_app_kit::NSAlert;
use objc2_foundation::{NSLocale, NSString};

pub struct First;

pub fn first() -> Option<First> {
    Some(First)
}

impl First {
    pub fn when_started_again(&self, _: impl Fn() + Send + 'static) {}
}

pub fn complain(text: &str) {
    dispatch2::run_on_main(|main| {
        let alert = NSAlert::new(main);
        alert.setMessageText(&NSString::from_str("Livena"));
        alert.setInformativeText(&NSString::from_str(text));
        alert.runModal();
    });
}

pub fn is_georgian() -> bool {
    NSLocale::preferredLanguages().firstObject().is_some_and(|l| l.to_string().starts_with("ka"))
}
