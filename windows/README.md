# Livena for Windows

Georgian speech to text on Windows 10 and 11, offline: **Listen** (what the computer plays, as text in a card on top of
other programs), **Dictate** (microphone, then copy) and **Voice typing** (hold left Ctrl, or another key or combination you choose, and
speak into any text field).
Rust with [Tauri](https://tauri.app); no .NET. The speech model is inside `Livena.exe`.

- `ui`: the pages, plain HTML. All words are in `words.js`, English and Georgian; the menu by the clock has its own in `app.rs`.
- `src/app.rs`: what happens when. `src/transcriber.rs`: sound to text, live and then a second, better pass.
- `src/hold.rs`: tells holding the key from a shortcut. `src/mix.rs`: joins devices and fills in silence.
- `src/win`: recording (WASAPI), the keyboard, typing into other programs, the clipboard, the small windows.

Build on Windows with Rust and Git Bash: `./get-model.sh`, `cargo build --release`, then `makensis -DVERSION=0.2.3
-DOUT=target\Livena-Setup.exe installer.nsi`. GitHub Actions does the same on every push, and `tests/desktop/try.ps1` then
uses the app on a Windows desktop and takes pictures. `cargo test` also runs on Linux.

`licenses.txt` holds the licenses of all libraries in the app. After a change of libraries, write it again with
[cargo-about](https://github.com/EmbarkStudios/cargo-about): `cargo about generate about.hbs -o licenses.txt`.

Known limits: text is not typed into programs that run as administrator (it is copied instead); the installer is not
signed, so Windows warns about it.
