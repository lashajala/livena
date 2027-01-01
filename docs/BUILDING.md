# Building Livena for Android

For Windows, see [windows/README.md](../windows/README.md).

- `app/src/main/java/ge/transcribe`: `MainActivity` (setup and the three tabs), `CaptureService` (Listen) with `Overlay`
  (its card), `Dictation` (microphone, for Dictate and `VoiceKeyboard`), `Transcriber` (splits sound into messages, live
  text, then a full second pass), `RecordLight` (red while recording), `ModelFiles` (opens the bundled models).
- `app/src/main/cpp/jni.c`: the bridge to tinyasr. Prebuilt in `jniLibs`; rebuild with `tools/build-native.sh`.
- **Get the speech model first:** `tools/get-model.sh` puts it in `app/src/main/assets/ka-hy.tzf` (41 MB, ignored by git).
  Without it the app builds but cannot start listening. `tools/build-native.sh` also unpacks it.
- Build: JDK 17+, Android SDK 36, Gradle 8.14: `gradle assembleRelease` (`-PwithX86` for an emulator).
- Test: `tools/build-native.sh <tinyasr> --host`, then `gradle testDebugUnitTest`. `ScreensTest` draws the
  screens to `app/build/screens`.
- Built against tinyasr commit c2e03f26442ab2e4b9e14c3919a85eede2f86d84.

## Signing key

The key that signs the builds, `debug.keystore`, is not in this repository on purpose: anyone who has it could make a
fake update to the app. Before building, copy it from the project's private files into the top folder, next to
`settings.gradle.kts`. Git ignores it there.

Use the same key every time. A build signed with another key will not install over the app; it would have to be
uninstalled first. To only try the code out, make a throwaway key instead:

    keytool -genkeypair -keystore debug.keystore -storepass android -keypass android -alias androiddebugkey \
        -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Android Debug"
