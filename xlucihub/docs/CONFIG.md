# XLuciHub build and configuration

How to set a machine up to build the app, build and package it for each target,
where the data it keeps lives and what shape it takes, and the layout and
principles behind the code.

For what the app does, see [../README.md](../README.md).

---

## 1. Requirements

| Target | Needs |
|---|---|
| Any desktop build | Node.js 20+ and npm; Rust 1.85+ (Edition 2024, via [rustup](https://rustup.rs)) |
| Windows package (`scripts/build-windows.ps1`) | the MSVC build tools, and `rustc`'s default `x86_64-pc-windows-msvc` toolchain |
| Linux package (`scripts/build-linux.sh`) | a Linux host — or `--docker`, which needs nothing but Docker — plus `pkg-config` and the WebKitGTK 4.1 / GTK3 development headers |
| macOS package (`scripts/build-macos.sh`) | the Xcode Command Line Tools (`codesign`, `ditto`, `lipo`), and both Rust targets when `--arch universal` is asked for |
| Android package (`scripts/build-android.ps1`) | a JDK 17, the Android SDK, an NDK (r25+), and the four Rust android targets the Tauri CLI installs on first use |
| Windows (runtime) | the **WebView2 Runtime** — part of Windows 11 and of recent Windows 10 updates |
| Linux (runtime) | **WebKitGTK 4.1** and **GTK 3**, a system component that is not bundled |
| macOS (runtime) | nothing beyond the system: the app uses WKWebView |
| Android (runtime) | Android 7.0 (API 24) or newer |

Unlike a player that ships its own codecs, nothing here is carried beside the
binary: the WebView is a system component on all four platforms, so one
executable (or one `.app`, or one APK) is the whole program.

## 2. Where the data lives

Two stores, deliberately separate:

| What | Where | Written by |
|---|---|---|
| Device list — name, address, port, scheme, login, password, auth mode, enabled flag, order | `devices.json` in the app data folder | the Rust backend, on every add / edit / delete / reorder / import |
| Interface preferences — hidden-card switches, multi-window, language | `localStorage`, key `xlucihub.settings.v1` | the frontend, as the switches are touched |

The split is what keeps the two independent: a settings change never rewrites the
device list, and importing a list never resets the interface.

`devices.json` lives in the platform's data directory, joined with the bundle
identifier `com.xhbl.xlucihub`:

| Platform | Path |
|---|---|
| Windows | `%APPDATA%\com.xhbl.xlucihub\devices.json` |
| Linux | `$XDG_DATA_HOME/com.xhbl.xlucihub/devices.json`, or `~/.local/share/com.xhbl.xlucihub/devices.json` |
| macOS | `~/Library/Application Support/com.xhbl.xlucihub/devices.json` |
| Android | the app's private files directory — `/data/data/com.xhbl.xlucihub/files/`, unreadable by other apps |

- The file is **pretty-printed JSON**, so a hand edit is a reasonable thing to do;
  **passwords are in it as plain text**, because the app has to read them back
  unattended to sign in.
- A missing or empty file reads as an empty list rather than an error, so a first
  launch and a wiped file behave the same.
- A save is a plain overwrite of the whole file. There is no temporary file and no
  `.prev` copy: a power cut in the middle of a save can leave it unreadable, and
  the list then comes back empty. **Export is the backup** — see below.
- Every field has a `serde` default — `port` and `scheme` fall back to `80` and
  `http`, `authMode` to `luci`, `enabled` to `true`, the rest to empty — so a
  record written by an older version, or edited by hand with a field missing, still
  loads instead of failing the whole list.
- An uninstall removes the file, and with it the list. On Windows and Linux the
  data directory survives an uninstall of the program itself.

### Export and import

The Settings panel turns the list into one line of text and takes it back:

| Form | Shape | Written when |
|---|---|---|
| Plain | `xlucihub:devices:v1:` + base64 of the JSON | no passphrase given |
| Sealed | `xlucihub:devices:v2:` + base64 of `salt(8) \| nonce(12) \| ciphertext` | a passphrase is given |

- The seal is **AES-256-GCM**; the key is the first 32 bytes of a salted
  **SHA-256 chain of 10 000 rounds** over the passphrase. That is a speed bump,
  not a vault: it keeps the passwords out of a screenshot, a chat log or a shoulder
  surfer's view, and it is fast enough to re-run while the passphrase is still
  being typed. It will not survive a determined offline attack, which is the
  trade this app makes on purpose.
- Both forms are produced and read **by the backend**, not by the browser. On
  Linux and macOS the window is served from the `tauri://` custom scheme, which is
  not a secure context, so `window.crypto.subtle` is not guaranteed to exist
  there — crypto in the frontend would work on Windows and fail on the other two.
- Import accepts more than its own output: a bare JSON array (a hand-edited
  `devices.json`), a bare base64 blob whose prefix was cut off by a chat client,
  and text carrying line breaks or spaces from a paste.
- **Import replaces**, it does not merge, and the panel asks before overwriting a
  non-empty list. A record whose `id` is missing or repeated is given a fresh one,
  because reordering and the status map are both keyed on it.
- Failures cross the boundary as short codes — `empty`, `need-password`,
  `wrong-password`, `bad-format`, `no-devices`, `no-host:<n>` — and
  `src/deviceTransfer.ts` turns them into the current language. The backend never
  returns a user-facing sentence, so the message cannot arrive in the wrong one.
- A sealed export names its own version in the prefix, so a later change to the
  cipher or the key derivation can be told apart from a wrong passphrase instead of
  being reported as one.

## 3. Build and run (desktop)

```bash
npm install
npm run tauri dev             # windowed, frontend hot reload
npm run tauri build -- --no-bundle   # release exe / binary in src-tauri/target/release/
```

`--no-bundle` is deliberate: the Windows deliverable is a zip of that one exe, so
MSI and NSIS installers are never produced. The bundler stays enabled in
`src-tauri/tauri.conf.json` only for the Linux `.deb` / `.rpm` / `.AppImage` path,
which `build-linux.sh --bundles` asks for by hand.

The version lives in `src-tauri/tauri.conf.json` (read by the packaging scripts),
with `package.json`, `src-tauri/Cargo.toml` and the `App.tsx` fallback kept equal to
it. **Every commit bumps it by one.**

## 4. Windows package

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-windows.ps1
# -> src-tauri\target\xlucihub-<version>-windows-<arch>.zip   (exe at the zip's root)

powershell -ExecutionPolicy Bypass -File scripts\build-windows.ps1 -NoBuild   # repackage an existing build
```

The zip holds `xlucihub.exe` and nothing else: WebView2 and the VC runtime are
system components, and the frontend is embedded in the binary. A copy is also left
in `src-tauri\target\package\` so the app can be run without unpacking. A running
instance locks the exe, so the script stops it first.

## 5. Linux package

```bash
scripts/build-linux.sh                  # -> src-tauri/target/xlucihub-<version>-linux-<arch>.tar.gz
scripts/build-linux.sh --docker         # same build inside ubuntu:22.04
scripts/build-linux.sh --bundles        # also .deb / .rpm / .AppImage
scripts/build-linux.sh --no-build       # archive an existing build
```

The tarball unpacks to one folder holding the `xlucihub` binary; there is no
install step and nothing to place beside it.

`--docker` is how this gets built on a machine that is not running Linux — which
is the usual case here. The image (`scripts/Dockerfile.linux-build`) carries the
toolchain and fixes the glibc floor at Ubuntu 22.04's instead of the host's, so the
archive runs on Ubuntu 22.04, Debian 12 and RHEL 9 and later rather than only on
the machine that built it. The repository is mounted read-only and the build tree
lives in a Docker volume, so a second run resumes. Only the tarball comes back.

`--bundles` wants a real Linux host: the deb / rpm / AppImage bundlers do not run
in the container. Those declare the WebKitGTK dependency on their own; the
tarball's README line says what to install.

## 6. macOS package

```bash
scripts/build-macos.sh                     # host architecture
scripts/build-macos.sh --arch universal    # x86_64 + arm64 in one binary
scripts/build-macos.sh --sign "Developer ID Application: X (TEAMID)"
# -> src-tauri/target/xlucihub-<version>-macos-<arch>.zip   (holds XLuciHub.app)
```

The zip holds the `.app`, ready to run after unpacking; `--arch universal` adds the
second Rust target when it is missing, builds both, and joins them with `lipo`.

Signing is **ad-hoc** by default (`codesign --sign -`), inside out, which is enough
to run the bundle where it was built and where it is copied. Handing it to anyone
over the network needs a Developer ID certificate plus notarisation; `--sign`
does the signing step only, and `notarytool` is a manual follow-up.

No `.dmg` is produced — one zip holding one `.app` is the counterpart of one zip
holding one exe.

## 7. Android build and install

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-android.ps1
# -> src-tauri\target\xlucihub-<version>-android-universal.apk   (~21 MB, signed)

powershell -ExecutionPolicy Bypass -File scripts\build-android.ps1 -NoBuild
```

`tauri android build --apk` builds all four ABIs into one APK, and the script
renames it into `target/`. One file for every phone, tablet and emulator is the
deliberate choice: there is nothing for a user to pick at download time, at the
cost of size — about 21 MB against 5–6 MB per ABI. The release channel does not
split by ABI; `--split-per-abi` exists upstream if a smaller download is ever
wanted.

The toolchain is found through `JAVA_HOME`, `ANDROID_HOME` / `ANDROID_SDK_ROOT`
and `ANDROID_NDK_HOME` / `NDK_HOME` if they are set, and otherwise under
`XLUCIHUB_ANDROID_ROOT` (default `C:\Android`), laid out as
`<root>\jdk\<any>`, `<root>\sdk`, `<root>\ndk\<any>`.

Installing:

```bash
adb install -r src-tauri/target/xlucihub-<version>-android-universal.apk
```

The APK must be signed with the same key as the installed one to upgrade in
place; see §8.

### What the Android shell does beyond loading the page

`src-tauri/gen/android/app/src/main/java/com/xhbl/xlucihub/MainActivity.kt` does
two things the WebView would otherwise get wrong:

- **It asks for the local network.** Android 16 and later drop an app's connections to private
  addresses until the user allows it, through the runtime permission `ACCESS_LOCAL_NETWORK`. The
  manifest declares it and `onResume` asks for it once per run — not `onCreate`, where the request
  is dropped before the window is up and the prompt never appears. A refusal is not repeated, and
  the app is then left with nothing but timeouts, because every router it knows is on `192.168.x.x`.
- **It keeps the page out of the notch and off the navigation bar.** The root view
  is padded by the left / right / bottom `WindowInsets`, so landscape on a phone
  with a cut-out on one side shows the whole card grid. Some OPPO builds report
  nothing through the insets while hiding the page under the cut-out; the activity
  reads `ro.oppo.screen.heteromorphism` as a fallback and pads whichever side the
  insets left at zero.
- **It hides the page before LuCI draws it.** A document-start script puts a white
  sheet with a spinner over the WebView, so the LuCI login form is never seen while
  the automatic sign-in is still working. The page-side script removes the sheet
  once the document settles, or as soon as the login is reported as failed.
- **It fixes LuCI's file inputs and dialogs.** LuCI's upload inputs carry no
  `accept` attribute; the generated Chrome client threw on an empty MIME type and
  no picker appeared. The activity wraps that client with one that accepts any
  file type, and shifts LuCI's modal overlay below the app toolbar so upload
  dialogs are not clipped.
- **It pins text zoom to 100%.** Android WebViews otherwise inherit the system
  font size and render pages larger than Chrome. The display-zoom setting in the
  app raises it explicitly through `setTextZoom`, from 100% to 150%.

## 8. Android signing: why the key is in the repository

Unlike most projects, `src-tauri/gen/android/xlucihub-release.jks` and
`keystore.properties` are **committed**. This app is open source and built by its
maintainer alone: a key kept out of the tree only means every release has to be
signed on one particular machine, and a lost key means every user has to uninstall
and lose their list.

| File | What it is |
|---|---|
| `src-tauri/gen/android/xlucihub-release.jks` | the PKCS12 keystore: the private key, alias `xlucihub`, RSA 2048, `CN=XLuciHub` |
| `src-tauri/gen/android/keystore.properties` | `storeFile` / `storePassword` / `keyAlias` / `keyPassword`; created by the first build with a random 32-character password |

- Gradle attaches the key as the release `signingConfig`, so the APK that leaves
  `tauri android build` is already signed — there is no separate `apksigner` step
  outside the fallback path in the script.
- `storeFile` is resolved relative to `src-tauri/gen/android`, so keep the pair
  there.
- The two must travel together: the script refuses a tree holding one without the
  other ("release signing is half set up"), and Gradle falls back to the debug key
  with a warning when `keystore.properties` is missing.
- **A different key cannot upgrade an installed APK.** Android refuses the
  install; the only route is to uninstall — which deletes `devices.json` — and
  install again. Anyone forking this project and publishing their own builds
  should generate a key of their own, not reuse this one: two builds signed with
  the same key can replace each other, which is a feature for upgrades and a
  hazard for trust.

## 9. Environment variables

| Variable | Used by | Purpose |
|---|---|---|
| `XLUCIHUB_ANDROID_ROOT` | `build-android.ps1` | toolchain root (JDK / SDK / NDK); `C:\Android` by default |
| `JAVA_HOME`, `ANDROID_HOME`, `ANDROID_SDK_ROOT`, `ANDROID_NDK_HOME`, `NDK_HOME` | `build-android.ps1` | take precedence over the root above; also what the Tauri CLI and Gradle read |
| `XLUCIHUB_DOCKER` | `build-linux.sh` | docker client, `docker` by default |
| `XLUCIHUB_DOCKER_IMAGE`, `XLUCIHUB_DOCKER_IMAGE_TAG` | `build-linux.sh` | base image for `--docker`, `ubuntu:22.04` by default |
| `XLUCIHUB_DOCKER_PLATFORM`, `XLUCIHUB_DOCKER_VOLUME` | `build-linux.sh` | container platform, and the volume holding the build tree |
| `RUST_LOG` | the backend | log filter, e.g. `RUST_LOG=tauri_app_lib=debug` |

## 10. Repository layout

```
xlucihub/
├── package.json              # frontend dependencies and the npm scripts
├── src/                      # React + TypeScript frontend
│   ├── App.tsx               #   toolbar, card grid, dialogs, settings panel
│   ├── api.ts                #   one wrapper per Tauri command
│   ├── deviceTransfer.ts     #   export/import error codes -> translated messages
│   ├── i18n.ts               #   the zh/en dictionaries, hand written
│   ├── settings.tsx          #   localStorage-backed preferences + translator
│   ├── useDeviceDrag.ts      #   long-press drag reordering (pointer events)
│   ├── components/           #   DeviceForm, Modal, Icons
│   └── App.css               #   the whole stylesheet
├── src-tauri/
│   ├── src/lib.rs            # everything on the Rust side: storage, probing, LuCI
│   │                         #   windows, login injection, export/import, commands
│   ├── src/main.rs           # desktop entry point
│   ├── capabilities/         # what the webview may call (window title, new windows)
│   ├── gen/android/          # the generated Gradle project + the release keystore
│   └── tauri.conf.json       # window, version, bundle settings
├── scripts/                  # one packaging script per platform, plus common.ps1
│   └── Dockerfile.linux-build
├── docs/                     # this file and the changelog
└── assets/                   # logo and store artwork
```

## 11. How the LuCI page is opened

The interesting part of the app is not the list but what happens after a card is
pressed, and it differs by mode on purpose.

- **Desktop, multi-window on** (the default there): each device gets its own
  `WebviewWindow` labelled `luci-<id>`, built with `login_overlay_script` as its
  `initialization_script` — so the sheet is in place before the first byte of the
  page is parsed — and with the auto-login script queued behind the load. A small
  toolbar script adds a Back button that navigates to `xlucihub://home`, which
  `on_navigation` intercepts and turns into closing the window.
- **Desktop, multi-window off**, and **Android always**: the device page loads in
  the main webview, which means the app itself is gone from the screen until Back
  is pressed. The scripts cannot be attached to a new window here, so they are held
  in `PendingLogin` and injected as each document loads — the one-shot auto-login
  and the reveal, then the toolbar again after every full load, because a LuCI
  login redirects and internal navigation loads whole documents.
- **Signing in is a POST, not a form fill.** The injected script posts
  `luci_username` / `luci_password` to `/cgi-bin/luci/` and follows the 302 with the
  `sysauth` cookie. Driving the DOM would depend on the theme's markup, and themes
  change; the endpoint does not.
- **The sheet is driven by the page, not by a timer.** It stays while the login
  form is still present, is removed once the document has been stable for about a
  second, and is removed at once if the login reports a failure. A 12-second
  ceiling keeps a broken device from showing a spinner forever.
- **Status probing is separate from the window.** `probe_devices` checks that the
  port answers, signs in once for the sysauth cookie, and asks ubus for
  `system.board` and `system.info`. An `https` device skips the second half: no TLS
  backend is compiled in, which is why the card shows a status dot but no model or
  uptime for it.

## 12. Downloads from a LuCI page

"Download backup" and "Save mtdblock" create a temporary form and call
`form.submit()`, which fires no submit event. Android WebViews drop the resulting
attachment and the desktop gives no visible confirmation. The injected
`download_script` therefore patches `HTMLFormElement.prototype.submit`, listens for
normal submits in the capture phase, and catches links marked `download` or aimed
at `cgi-backup` / `cgi-download`. It fetches the same request itself, shows a
spinner, and passes the bytes to `save_download`, which writes them to the user's
download folder using a safe file name and a non-overwriting path. The toast text
comes from the interface language: `set_download_labels` is called by the settings
provider at startup and whenever the language changes.

Because the bytes cross the IPC boundary from an external origin, the
`luci-download` capability enables remote IPC only for `save_download`; the app's
own commands are never exposed to a router page. `build.rs` declares those commands
so each capability has to grant them explicitly.

## 13. Display zoom

The settings panel has a 100%-150% slider. The value lives in
`xlucihub.settings.v1` as `zoom` and defaults to 100, which pins the Android
WebView to `WebSettings.setTextZoom(100)` instead of the system font scale. The
frontend calls `set_text_zoom` at startup and on every change; the command stores
the value and applies it to the main window and any device windows. On Android the
platform WebView is reached through `with_webview` and JNI because Tauri's own
`Webview::set_zoom` is a no-op there. Desktop builds use the native webview zoom.
