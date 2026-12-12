# XLuciHub

**All your OpenWrt routers in one place.**

**[Download v1.0.8](../../../releases/xlucihub-v1.0.8)** — Windows, Android, Linux and macOS.

XLuciHub keeps the addresses and logins of every OpenWrt device you own in a single list, and opens each device's LuCI web interface with one tap — signing you in automatically, so you never have to type that password again.

![XLuciHub showing a list of routers](assets/xlucihub_ui.jpg)

---

## Features

- **One list for every device.** Name, address, login and status for each router, shown as a card.
- **Opens straight into LuCI.** Tapping a card loads the device's web interface. With saved credentials, XLuciHub signs in for you and you land on the status page — no login form, just a short "signing in" spinner.
- **Live status at a glance.** Each card shows whether the device answers, plus its model, firmware version, uptime and memory usage. The footer counts how many devices are online.
- **Reboot from the list.** Send a reboot command without opening the web interface.
- **Enable / disable devices.** A disabled device is not polled, shows a grey dot and "Not enabled", and cannot be opened — handy for routers you only power on occasionally.
- **Reorder by dragging.** Long-press a card and drag it (mouse on desktop, finger on the phone) to put the list in the order you want.
- **Hide what you don't need.** Separate switches hide disabled devices and devices that are currently offline.
- **English and Chinese.** Follows your system language, or pick one in Settings.
- **Desktop and Android.** Same app, same list, on both.

---

## Install

### Windows

Download `xlucihub-<version>-windows-x86_64.zip`, unpack it anywhere and run `xlucihub.exe`. There is no installer — the single executable is the whole program.

Windows 10/11 need the Microsoft **WebView2 Runtime**, which ships with Windows 11 and with recent Windows 10 updates. If the app refuses to start, install WebView2 once from Microsoft's site.

### Android

Download `xlucihub-<version>-android-universal.apk` and open it on the phone. Android will ask you to allow installing from this source; allow it and continue.

Requires Android 7.0 or newer. The same APK works on 32-bit and 64-bit devices.

### Linux

Download `xlucihub-<version>-linux-<arch>.tar.gz`, unpack it and run the `xlucihub` inside. Your distribution needs the **WebKitGTK 4.1** and **GTK 3** libraries — most desktop distributions already have them, and a `.deb` or `.rpm` package pulls them in automatically if one is offered for your system.

### macOS

Download `xlucihub-<version>-macos-<arch>.zip`, unpack it and drag `XLuciHub.app` to Applications.

The app is not notarised by Apple, so on first launch macOS may say it cannot be verified. Right-click the app, choose **Open**, and confirm once — after that it starts normally.

---

## Quick start

1. Open XLuciHub and press **+**.
2. Fill in the name you want to see, the router's address, and the LuCI login.
3. Press **Save**. The card appears and turns green once the device answers.
4. Tap the card to open the router's web interface.

---

## Using XLuciHub

### The device card

A card shows the device name, its address, and a status dot. When the device is reachable, the card also lists its model, firmware version, uptime and memory usage.

### Adding a device

Press **+** in the toolbar. The form asks for:

| Field | Notes |
| --- | --- |
| Name | Anything you like — "Kitchen router", "Office AP". |
| Protocol | `http` or `https`. Local routers almost always use `http`. |
| Address | IP address or host name, e.g. `192.168.1.1`. |
| Port | `80` by default; changing the protocol fills in the usual port for it. |
| Username / Password | Your LuCI login. `root` is the OpenWrt default. |
| Login method | **Sign in automatically** fills in and submits the LuCI login form. Choose **Manual login** if the device uses a different kind of authentication. |
| Enabled | Leave on. Turn it off later if you want the device listed but not polled. |

### Opening a device

Tap anywhere on a card, or on its name or address, to open LuCI.

If the device has saved credentials and automatic sign-in, XLuciHub opens the page, shows a spinner while it signs in, and then reveals the interface. The LuCI login form is never displayed.

On desktop, each device opens in its own window and the same device is focused rather than reloaded if you tap it again. Turn this off in Settings if you prefer everything in one window; then the LuCI page replaces the list, and the toolbar's home button takes you back (the phone's back button does the same on Android).

### Rebooting

Expand a card with the chevron on the right, then press **Reboot**. You will be asked to confirm. XLuciHub signs in with the saved credentials and asks the device to restart; the device goes offline for a minute or two while it boots.

Reboot needs the saved username and password, so it is available only for devices where automatic sign-in is set up.

### Disabling, editing and deleting

The same expanded row holds **Edit** and **Delete**.

Turning off **Enabled** in the edit form (or pressing **Enable** on a disabled card) switches the device between active and idle:

- Active: status is checked, the card is green or red, and tapping it opens LuCI.
- Disabled: no status checks, a grey dot, the label "Not enabled", and tapping the card does nothing.

Deleting asks for confirmation and removes the device from the list for good.

### Reordering

Long-press a card until it lifts, then drag it to a new position and release. The order is saved immediately and is the same next time you open the app.

### Refreshing status

The footer shows how many devices are online. Press **Refresh** there to re-check every enabled device at once; otherwise status is re-checked by itself once a minute while the window is open, and straight away when you come back to the app. Disabled devices are never contacted.

---

## Settings

Press the logo in the top-left corner of the toolbar.

- **Program name** and **version**.
- **Show disabled** — when off, disabled devices are hidden from the list (the footer tells you how many are hidden).
- **Show unconnected** — when off, devices that were checked and found offline are hidden. Devices still being checked stay visible.
- **Multi-window** *(desktop only)* — on: each device opens in its own window. Off: the LuCI page opens inside the main window, like on the phone.
- **Device data** — **Export** turns the list into one line of text you can copy; **Import** replaces the whole list with pasted text. Both take an optional passphrase: with one, the text is encrypted and cannot be read back without it.
- **Language** — Auto (follow the system), Simplified Chinese, or English. The window title follows the same setting.

Settings are remembered on the device.

---

## Data and privacy

Everything you enter stays on the device. XLuciHub has no account, no cloud and makes no connections other than to the routers you added.

The list is stored in a `devices.json` file in the app's data folder:

| Platform | Location |
| --- | --- |
| Windows | `%APPDATA%\com.xhbl.xlucihub\` |
| Android | the app's private storage (not accessible without root) |
| Linux | `~/.local/share/com.xhbl.xlucihub/` (or `$XDG_DATA_HOME/com.xhbl.xlucihub/`) |
| macOS | `~/Library/Application Support/com.xhbl.xlucihub/` |

**Passwords are stored in that file as plain text.** Keep it in mind if you share the machine or back the folder up. On Android the file lives in the app's private directory, which other apps cannot read.

Uninstalling the app removes the file, and with it the device list. To carry the list to another machine, use **Export** and then **Import** there: the exported text holds the same addresses and passwords, so give it a passphrase unless it never leaves your hands.

---

## Troubleshooting

**A card stays grey / "Connection timed out".** The device did not answer. Check the address and port, and that the router's web interface is reachable from this device (a phone on mobile data cannot reach a `192.168.x.x` router — join its Wi-Fi first).

**Status checks fail on an `https` device.** A router serving HTTPS with a self-signed certificate is not trusted, so the check fails. Use `http` for local management if the device offers it.

**LuCI opens but shows its login form.** Automatic sign-in did not match the form — usually because the device uses a custom theme or an auth method other than LuCI's own login. Switch that device to **Manual login** and sign in by hand.

**Reboot does nothing.** Reboot needs working credentials and OpenWrt's standard LuCI API. Devices with automatic sign-in disabled, or with a heavily customised LuCI, may refuse it — open the web interface and reboot from there.

**The Windows app does not start.** Install the WebView2 Runtime.

**macOS refuses to open the app.** Right-click → **Open** → **Open** once; it will launch normally afterwards.

---

## Documentation

- **[docs/CONFIG.md](docs/CONFIG.md)** — building and packaging each platform, where the data lives, the export format, and how the LuCI window is put together.
- **[docs/CHANGELOG.md](docs/CHANGELOG.md)** — what each release changed.

---

## License

This project is licensed under [MIT License](../LICENSE). All code in this repository are free to use, modify, and distribute under the terms of this license.

---

## Contact

**E-mail**: [Send Email](mailto:newxhbl@hotmail.com?subject=[RustApps]%20Inquiry)  
**Issues**: [Open Issue](../../../issues)  
