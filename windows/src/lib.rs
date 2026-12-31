//! `transcriber`, `mix`, `hold`, `rect` and `resample` do not depend on the system, so they can be tested anywhere.

pub mod hold;
pub mod mix;
pub mod rect;
pub mod resample;
pub mod transcriber;

#[cfg(any(windows, target_os = "macos"))]
pub mod app;
#[cfg(target_os = "macos")]
pub mod mac;
#[cfg(windows)]
pub mod win;

/// What Livena asks of the system: the same names on both.
#[cfg(target_os = "macos")]
pub use mac as os;
#[cfg(windows)]
pub use win as os;
