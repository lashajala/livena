//! `transcriber`, `mix` and `hold` do not depend on Windows, so they can be tested anywhere.

pub mod hold;
pub mod mix;
pub mod transcriber;

#[cfg(windows)]
pub mod app;
#[cfg(windows)]
pub mod win;
