# Patina on Android

Patina builds as a sideloaded APK for Android phones, tablets and Android TV (arm64 only, Android 7.0 / API 24 or later). The in-app player needs a WebView with web message listeners; without them, the watch page offers Open in browser instead. On a WebView without document-start scripts (Huawei WebView 12.1), the player script is injected as the page starts and reaches the top frame only. Popups, navigation and ad requests are still blocked natively, but ad overlays inside embedded frames may keep swallowing taps.

The oldest WebView the layout supports is Chromium 92 (Huawei WebView 12.1). `build.target` in `vite.config.js` is set for it, because Vite's default target emits media query syntax that Chromium 92 ignores. Styles the phone layout relies on must not need `:has()` or `color-mix()`, and `dvh` needs a `vh` fallback before it.

## Toolchain

Installed in user space, without root:

| Piece | Where |
|---|---|
| JDK 17 (Temurin) | `~/.local/jdk-17` |
| Android SDK (platform 36, build-tools 36) | `~/Android/Sdk` |
| NDK 30.0.16248370 | `~/Android/Sdk/ndk/30.0.16248370` |
| Rust target | `rustup target add aarch64-linux-android` |

```sh
export JAVA_HOME=~/.local/jdk-17
export ANDROID_HOME=~/Android/Sdk
export NDK_HOME=$ANDROID_HOME/ndk/30.0.16248370
export PATH=$JAVA_HOME/bin:$PATH
```

On a machine with little RAM, run builds under a memory cap, for example `systemd-run --user --scope -p MemoryMax=3G -p MemorySwapMax=512M -E JAVA_HOME -E ANDROID_HOME -E NDK_HOME -E PATH -- <build command>`.

## Debug build

```sh
CARGO_PROFILE_DEV_DEBUG=line-tables-only npm run tauri android build -- --debug --apk --target aarch64
adb install -r src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk
```

`line-tables-only` halves the APK (full debug info makes it about 460 MB, and USB installs that large can drop mid-transfer).

## Release build

### One-time: the signing key

```sh
mkdir -m 700 -p ~/.android-keys
~/.local/jdk-17/bin/keytool -genkeypair -v -keystore ~/.android-keys/patina-release.jks \
  -alias patina -keyalg RSA -keysize 4096 -validity 10000
```

Then create `src-tauri/gen/android/keystore.properties` (gitignored):

```properties
storeFile=/home/<you>/.android-keys/patina-release.jks
keyAlias=patina
storePassword=<password>
keyPassword=<password>
```

**Back up the keystore and its password off this machine.** Android only installs an update over an existing copy when it is signed with the same key; a lost key means uninstalling (and losing the app's data) to install a new build.

### Build and install

```sh
npm run tauri android build -- --apk --target aarch64
adb install -r src-tauri/gen/android/app/build/outputs/apk/universal/release/app-universal-release.apk
```

Without `keystore.properties` the release APK is built unsigned, which Android refuses to install. CI builds that unsigned APK on every `v*` tag (`.github/workflows/android.yml`) to catch compile breaks; signing stays local.

The version comes from `src-tauri/tauri.conf.json` (`versionName`, and `versionCode` derived from it), so bump it there as for desktop releases.

## Debugging on a device

- Rust logs reach logcat under the tag `RustStdoutStderr`; the player's Kotlin logs use `PatinaPlayer`:
  `adb logcat -s RustStdoutStderr PatinaPlayer`
- Debug builds expose the WebViews to Chrome DevTools: `adb forward tcp:9333 localabstract:webview_devtools_remote_$(adb shell pidof dev.patina.app)`, then open `http://localhost:9333/json`.

## How the player works on Android

Android has no child webviews, so `PlayerPlugin.kt` places a native WebView over the watch page and asks Rust over JNI (`src-tauri/src/android.rs`) for every decision:

- **Navigation guard:** main-frame navigations and sub-frame documents must stay on the provider's hosts (`patina_core::guard`). Popups are denied.
- **Ad blocking:** a network blocker built from the same filter lists desktop uses, held while a player is open. Cosmetic (element-hiding) rules are not applied on Android.
- **Progress:** the provider page's messages reach Rust through a message listener limited to the provider's own origins, so Continue Watching works as on desktop.
- **Fullscreen** turns landscape and immersive; Back leaves fullscreen first. Playback pauses when the app goes to the background.

Release builds use `panic = "abort"`, so a Rust panic inside a JNI call ends the app instead of being caught.

## Known limits

- Tablet and Android TV layouts were checked only in a desktop browser harness, not on hardware.
- On a TV remote, focus can't move from the playing video up to the player bar (provider and Episodes buttons); Back leaves the player.
- Which providers play depends on the providers themselves; vixsrc was down everywhere on 2026-12-18.
