# Handy Mobile

The phone half of [Handy Mobile](../README.md#handy-mobile): pair it with Handy on your computer, then tap the microphone in the app and talk to type on the computer, or dictate into any app on the phone with the floating bubble or the Handy keyboard. The computer transcribes.

On the phone it is called **Handy** and carries Handy's icon: the launcher name, the keyboard's name in Android's list and every string the user reads say Handy. "Handy Mobile" stays the project's name: this directory, the crate `handy-mobile` and the application id `com.pais.handy.mobile`, which must not change or the app stops being an update of itself.

It is a separate Tauri 2 app. The Rust core (`src-tauri/src/lib.rs`) keeps the link to the chosen desktop, using the `handy-link` crate shared with the desktop app. The WebView (`src/`) draws the screens and, for the app's own microphone, captures 16 kHz mono PCM and hands each frame to the core. The bubble and the keyboard record natively, without it.

## Several computers

The phone can be paired with any number of computers, and the user chooses which one to dictate to: tap the computer's name at the top of the app. The same list pairs another one and unpairs each on its own. A newly paired computer is chosen.

- The pairings and the choice are in `desktop.json`, read and written only through `crates/handy-link/src/desktops.rs`. It also reads the file as it was up to 0.14, when it held a single pairing.
- **The app's own microphone uses the chosen computer and no other.** It types at that computer's cursor, so when the computer is off the app says so and offers the list; it never moves to another one by itself.
- **The bubble and the keyboard fall back.** Their text is typed on the phone, so it doesn't matter who transcribes. They connect to the chosen computer, and to another paired one if it refuses or hasn't answered within a second (`client::connect_any`). They stay on that one until their link closes, and prefer the chosen computer again the next time.

## The keyboard

On Android the app is also an input method, for dictating into other apps. It is native Kotlin, because Android runs a keyboard as a service with no WebView, often in a process where the app itself never started:

- `gen/android/.../HandyKeyboardService.kt` draws the keyboard, records with `AudioRecord`, and types the transcript into the focused field.
- `src-tauri/src/keyboard.rs` is its link to the desktop, with a runtime of its own, called over JNI through `PhoneLink.kt`. It reads the pairings the app stored (`desktop.json`) and connects on the `keyboard` channel, so its connection and the app's don't replace each other. It is connected only while the keyboard is on screen.
- `src/screens/KeyboardSetup.tsx` is the setup walkthrough. `SetupBridge` in `MainActivity.kt` tells it which permissions are granted and whether the keyboard and the bubble are turned on, and opens the system screens for each.

A keyboard can't ask for permissions, so when the microphone isn't allowed or no computer is paired, tapping its microphone opens the app on the setup screen.

To try it on the emulator: `adb shell ime enable com.pais.handy.mobile/.HandyKeyboardService`, then `adb shell ime set com.pais.handy.mobile/.HandyKeyboardService`.

## The bubble

A floating microphone at the side of the screen whenever a text field is in use, whatever the keyboard. Tap it to dictate and again to finish, or hold it and talk; holding it during a dictation, or while the text is on its way, cancels. A tap never cancels. It can be dragged anywhere and settles on the nearer side.

- `gen/android/.../HandyBubbleService.kt` is an accessibility service: nothing else is told that a text field has focus, may draw over other apps without a further permission, or may type into them. It asks only for what that takes (`res/xml/bubble.xml`) and stays away from password fields and from Handy's own keyboard. It types through the input connection Android gives such a service from Android 13, and by setting the field's text before that.
- `Blob.kt` is its body and how it moves: a ball joined to the wall by two fillets, which is what makes it stretch, let go and merge like water. It is drawn by windows touches pass through, a small one at rest and a full-screen one only while it is away from the wall; a third, the size of the ball, takes the touches.
- Its link is the keyboard's code with its own instance and channel (`bubble`), open while the bubble is up and for a few seconds after. `Recorder.kt` is the microphone both share.
- `StopGuard.kt` ignores whatever is pressed within 0.6 seconds of stopping, for the bubble and for the keyboard's microphone: an accidental double tap on stop must not lose what was said, nor start another dictation. The app's own microphone does the same in `useDictation.ts`.
- The setup has a version (`SETUP_VERSION` in `src/lib/setup.ts`). Raise it when the setup gains a step, and people who went through the old one are offered the new one once.

Android greys out the accessibility switch for an app installed from an APK until "Allow restricted settings" is chosen on the app's info page; the setup step explains this.

To try it on the emulator: `adb shell settings put secure enabled_accessibility_services com.pais.handy.mobile/com.pais.handy.mobile.HandyBubbleService`.

## Build (Android)

Prerequisites: [Rust](https://rustup.rs/), [Bun](https://bun.sh/), a JDK (17 or newer), and the Android SDK with an NDK.

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android i686-linux-android

export ANDROID_HOME="$HOME/Android/Sdk"
export NDK_HOME="$ANDROID_HOME/ndk/<version>"
export JAVA_HOME=/path/to/jdk

cd mobile
bun install

# Run on a connected device or emulator, with hot reload
bun run tauri android dev

# A debug APK for the emulator
bun run tauri android build --debug --target x86_64 --apk

# A release APK for phones
bun run tauri android build --target aarch64 --target armv7 --apk
```

APKs land in `src-tauri/gen/android/app/build/outputs/apk/`.

### Signing a release

Android only installs signed APKs. Create a keystore once and keep it: an update has to be signed with the same key.

```bash
keytool -genkeypair -v -keystore ~/handy-mobile-release.jks \
  -keyalg RSA -keysize 4096 -validity 10000 -alias handy-mobile
```

Then create `src-tauri/gen/android/keystore.properties` (git-ignored):

```properties
storeFile=/home/you/handy-mobile-release.jks
password=<the keystore password>
keyAlias=handy-mobile
```

Without that file a release build comes out unsigned.

### Release builds in CI

`.github/workflows/android.yml` builds and signs the release APK when a `v*` release is published (or when run by hand), and attaches `Handy-Mobile_<version>_android.apk` to the release. It signs with the key in the repository secrets `ANDROID_KEYSTORE_BASE64` (the keystore, base64-encoded), `ANDROID_KEYSTORE_PASSWORD` and `ANDROID_KEY_ALIAS`. That's a different key from a locally built APK's, and Android won't update an app signed with one key using an APK signed with the other: uninstall first when switching.

## Tests

```bash
# Pairing, choosing a computer and falling back (no phone or GTK needed)
cd crates/handy-link
cargo test --features client,server

# The Kotlin unit tests, after an Android build has generated the Gradle files
cd mobile/src-tauri/gen/android
./gradlew :app:testUniversalDebugUnitTest -x rustBuildUniversalDebug
```

## Testing without a phone

`handy-link` ships a phone in a terminal. Turn on **Allow Remote Connections** in the desktop's Handy Remote tab, choose **Pair a Phone**, copy the code, then:

```bash
cd crates/handy-link
cargo run --features client --example link-cli -- pair 'handy://pair?...'
cargo run --features client --example link-cli -- send speech.wav phone
```

`speech.wav` must be 16 kHz mono 16-bit PCM.

## Notes

- On Android 17 and later, apps can't reach the local network until the user allows it, so the app asks for "Nearby devices" (`ACCESS_LOCAL_NETWORK`) at launch (`MainActivity.kt`). Without it every connection to the computer times out, even though the phone can ping it. The emulator doesn't show this unless the computer is addressed as `10.0.2.2`.
- The QR scanner uses ML Kit with the barcode model bundled in the app (`com.google.mlkit:barcode-scanning` in `gen/android/app/build.gradle.kts`), so it works offline and without Google Play services. Release builds are minified; the keep rules ML Kit needs are in `gen/android/app/proguard-rules.pro`. Without them a release build can't start the scanner while a debug build can.
- The app's own microphone only records while the app is on screen: Android stops a WebView's microphone in the background, so leaving the app finishes the dictation.
- The app follows the phone's language. Its strings are in `src/locales/<code>.json` (English is the source; a new file is a new language) and, for the keyboard and the bubble, which have no WebView, in `gen/android/app/src/main/res/values-<code>/strings.xml`. Android spells three codes its own way: `iw` for Hebrew, `in` for Indonesian and `zh-rTW` for Traditional Chinese.
- The launcher icon is an adaptive icon (`res/mipmap-anydpi-v26/`): the hand from `src-tauri/icons/logo.png` as the foreground (`mipmap-*/ic_launcher_foreground.png`, 58 of the 108 dp so every launcher's mask clears it) over the icon's pink (`ic_launcher_background` in `values/colors.xml`).
- The pairing secret is kept in the app's private storage.
- Unpairing on the phone forgets that computer, leaves the others alone, and asks it to forget the phone. A computer that can't be reached at that moment keeps listing the phone until it is unpaired there too.
