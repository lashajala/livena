# Livena for Windows

Georgian speech to text on Windows 10 and 11, offline: **Listen** (what the computer plays, as text in a card on top of
other programs), **Dictate** (microphone, then copy) and **Voice typing** (hold left Ctrl, or another key or combination you choose, and
speak into any text field).
Rust with [Tauri](https://tauri.app); no .NET. The speech model is inside `Livena.exe`.

- `ui`: the pages, plain HTML. All words are in `words.js`, English and Georgian; the menu by the clock has its own in `app.rs`.
- `src/app.rs`: what happens when. `src/transcriber.rs`: sound to text, live and then a second, better pass.
- `src/hold.rs`: tells holding the key from a shortcut. `src/mix.rs`: joins devices and fills in silence.
- `src/win`: recording (WASAPI), the keyboard, typing into other programs, the clipboard, the small windows.

Build on Windows with Rust and Git Bash: `./get-model.sh`, `cargo build --release`, then `makensis -DVERSION=0.2.2
-DOUT=target\Livena-Setup.exe installer.nsi`. GitHub Actions does the same on every push, and `tests/desktop/try.ps1` then
uses the app on a Windows desktop and takes pictures. `cargo test` also runs on Linux.

## On a Mac (a first test, not released)

For Macs with an Apple chip and macOS 14.4 or newer. The same app, with `src/mac` in the place of `src/win`: sound through a
Core Audio tap, the key through an event tap that only listens (so no combinations yet), typing through key events.
`src/resample.rs` brings the sound to 16 kHz. The words that differ are in `ON_MAC` in `ui/words.js`.

Build on a Mac: `./get-model.sh`, `cargo build --release`, `./mac/bundle.sh`, which makes `target/Livena.dmg`. GitHub Actions
does the same, and `tests/mac/try.sh` then uses the app and takes pictures. The app is not signed with a certificate, so macOS
blocks it the first time: open it once, then choose **Open Anyway** in System Settings, Privacy & Security. After an update the
permissions have to be given again.

`licenses.txt` holds the licenses of all libraries in the app. After a change of libraries, write it again with
[cargo-about](https://github.com/EmbarkStudios/cargo-about): `cargo about generate about.hbs -o licenses.txt`.

Known limits: text is not typed into programs that run as administrator (it is copied instead); the installer is not
signed, so Windows warns about it.
