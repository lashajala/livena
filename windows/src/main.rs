#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    #[cfg(windows)]
    livena::app::run();
    #[cfg(not(windows))]
    eprintln!("Livena for Windows runs on Windows only.");
}
