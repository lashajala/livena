# Third-party notices

Livena contains the following work by others. The full licence texts are in
`third_party/` and inside the app, under `assets/licenses/`.

## tinyasr

- Source: https://github.com/dkaraush/tinyasr (commit c2e03f26442ab2e4b9e14c3919a85eede2f86d84)
- Licence: Apache License 2.0 (`third_party/tinyasr/LICENSE`)
- Used here: the speech engine, built into `libgeotranscribe.so` (Android) and `Livena.exe` (Windows), and the Georgian
  model `ka-hy.tzf`, which is the project's `ka-hy.tzf.gz` unpacked and otherwise unchanged.
- According to tinyasr, its models were trained primarily on YODAS v3
  (https://huggingface.co/datasets/espnet/yodas3, ESPnet, CC BY 3.0).

## Silero VAD

- Source: https://github.com/snakers4/silero-vad
- Licence: MIT (`third_party/silero-vad/LICENSE`)
- Used here: speech detection, with the model file `silero_vad.bin` as shipped with tinyasr.

## Rust libraries, in Livena for Windows only

- Tauri (https://github.com/tauri-apps/tauri), windows-rs (https://github.com/microsoft/windows-rs), serde
  (https://github.com/serde-rs/serde) and what they are built on, each under MIT, Apache 2.0 or a similar licence.
  `windows/licenses.txt` lists every one with its version, license text and source; the installer puts it next to
  `Livena.exe`. A few (cssparser, dtoa-short, option-ext, selectors) are under the Mozilla Public License 2.0, unchanged.
