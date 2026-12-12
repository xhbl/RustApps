# Changelog

What each release changed, newest first.

## 1.0.8

Changes since 1.0.7.

- **Display zoom is configurable again.** WebView text no longer follows the Android system font scale; it starts at 100% and a settings slider scales every web page from 100% to 150%. The value persists and applies to newly opened LuCI windows.
- **Zoom follows the interface language.** The setting's label is translated in both English and Chinese, and the slider sits above the language selector.

## 1.0.7

Changes since 1.0.6.

- **Android uploads work again.** LuCI's file inputs have no `accept` attribute, which made the generated file chooser throw before showing a picker. The app now supplies a chooser that accepts any file type, handles multiple selection and answers the web callback once on cancel.
- **LuCI dialogs clear the app toolbar.** Modal overlays are anchored at the viewport top, so upload dialogs hid behind the fixed toolbar. The injected style now shifts overlay content below the toolbar while keeping the backdrop full-screen.

## 1.0.6

Changes since 1.0.5.

- **LuCI downloads now give visible feedback.** "Download backup" and "Save mtdblock" submit a temporary form directly, so the webview gave no confirmation and Android dropped the file. The page now fetches the same request, hands the bytes to the app, and shows a spinner followed by the saved path or the reason it failed. Files land in the download folder with a safe name and never overwrite an earlier copy.
- **Download messages follow the interface language.** Changing the language updates the toast text before the next LuCI page opens.
- **Router pages get one capability only.** Remote IPC is enabled solely for saving a download; device management commands stay local to the app, and build.rs now requires each capability to grant commands explicitly.

## 1.0.5

Changes since 1.0.4.

- **Status keeps itself up to date.** The cards were only checked when the app started, when the list changed, or when **Refresh** was pressed, so a router that dropped off the network stayed green until someone looked. Every enabled device is now re-checked once a minute, and again as soon as you come back to the app. Disabled devices are still never contacted.
- The timer only runs while the window is visible — a phone in a pocket has nobody reading the result — and only one check runs at a time, so a slow device cannot pile up behind the next tick. A timed check is silent: the footer button does not flash "checking" every minute.

## 1.0.4

Changes since 1.0.3.

- **The status line stays at the bottom of the window.** How many devices are online and the **Refresh** button used to sit after the last card, so a long list had to be scrolled to the end to see them. The footer now sticks to the bottom edge and only the cards scroll. It is still part of the page rather than floating over it, so the last card is never hidden behind it.

## 1.0.3

Changes since 1.0.2.

- **Fixed:** on Android 16 and later every device reported "Connection timed out" while the phone was plainly on the same network. Those releases keep an app off the local network until the user allows it, through the runtime permission `ACCESS_LOCAL_NETWORK`, and the app never asked for it — so every socket to a `192.168.x.x` address was dropped. The permission is now declared and asked for on first launch, before the first status check. Phones on older Android are unaffected and see no prompt.

## 1.0.2

Changes since 1.0.1.

- **The device list can be exported and imported.** Settings has a **Device data** row with an **Export** button that turns the list into one line of text, and an **Import** button that takes it back on the same machine or another one. Both take an optional passphrase: with one, the text is sealed with AES-256-GCM under a key stretched from the passphrase, so the router passwords inside are not readable to anyone who happens to see it; without one, the text is only encoded. The frontend never does the encoding or the sealing itself, because the window is served from a custom scheme that is not a secure context on Linux and macOS, where `window.crypto.subtle` is not guaranteed to exist.
- **Import replaces the list, and says so first.** A non-empty list asks for confirmation before it is overwritten, and a record with a missing or repeated id is given a fresh one. Import also reads a plain JSON array, a bare base64 blob whose prefix was cut off on the way, and text carrying the spaces and line breaks a paste picks up.
- **Failures are reported in your language.** The backend returns short reasons (`need-password`, `wrong-password`, `bad-format`, `no-host:3`, …) and the interface translates them, so a wrong passphrase is not answered with a message in the other language.
- **Fixed:** dialogs no longer close while the mouse is being dragged. Pressing inside a text box, dragging over the text and releasing outside the panel used to land a click on the backdrop and dismiss the dialog mid-drag; a backdrop now closes only when the press both starts and ends on it. The export panel, the confirmations for import / reboot / delete and the device form all behave this way.
- **Documentation:** the README describes the export / import row and what an export contains, and the project gained `docs/CONFIG.md`.

## 1.0.1

First release.

- **Every router in one list.** Name, address, login and live status per device, as cards; the footer counts how many are online.
- **Straight into LuCI.** A card opens the device's web interface and signs in for you by posting the credentials to `/cgi-bin/luci/`, with a "signing in" sheet covering the page until it is done — the LuCI login form is never shown.
- **Status without opening anything.** A probe checks the port, signs in and asks ubus for the board and system info, so each card can show model, firmware, uptime and memory use.
- **Reboot from the list**, over the same ubus connection, behind a confirmation.
- **Enable / disable**, **drag to reorder** (long press, then drag — mouse or finger), and separate switches to hide disabled and currently offline devices.
- **Desktop and Android from one codebase.** On the desktop each device opens in its own window, or in the main window when multi-window is switched off; on Android it is always the main window, and the page is kept clear of the notch and the navigation bar in both landscape directions.
- **English and Simplified Chinese**, following the system or chosen in Settings, with the window title following the same setting.
- **Packaging for every platform**: a single-exe zip for Windows, one universal APK for Android, a tarball for Linux (built in a container so it runs on a glibc older than the build host's), and a universal `.app` in a zip for macOS.
