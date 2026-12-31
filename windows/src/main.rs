#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    #[cfg(any(windows, target_os = "macos"))]
    livena::app::run();
    #[cfg(not(any(windows, target_os = "macos")))]
    eprintln!("Livena for computers runs on Windows and Mac only.");
}
