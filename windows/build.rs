fn main() {
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        tauri_build::build();
    }
}
