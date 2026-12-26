# RK Driver (unofficial)

> [!IMPORTANT]
> **This is an unofficial app.** It is not made, endorsed or supported by Royal Kludge, and it is not affiliated with
> them. For the official software go to <https://drive.rkgaming.com/>. Use this app at your own risk.

A native Windows 11 version of the Royal Kludge web driver, written in Rust.

![Performance settings in dark mode](docs/dark.png)
![Key settings in light mode](docs/light.png)

## Credits

The design, the functions and the keyboard protocol all come from Royal Kludge's web driver at
<https://drive.rkgaming.com/>. "Royal Kludge" and "RK" are trademarks of their owner. The app icon is Royal Kludge's logo
and belongs to them; it is used here only to show which keyboards the app is for.

## Install

1. Download `rk-driver-setup.exe` from the [latest release](https://github.com/outtee15/rk-driver-unofficial/releases/latest).
2. Run it. The file is not signed, so Windows may show "Windows protected your PC". If you trust it, choose
   **More info**, then **Run anyway**.
3. Choose whether you want a desktop shortcut and help with pinning the app to the Start menu, then press **Install**.

Setup adds RK Driver to the programs in the Start menu. It installs for your account only, needs no administrator
rights and downloads nothing else. Windows does not let programs pin themselves, so setup opens the right folder and
you choose **Pin to Start** there.

To remove the app, use Windows **Settings > Apps > Installed apps**. Your macros and settings stay in
`%APPDATA%\RK Driver`.

## Use

Connect the keyboard by USB cable, start RK Driver, press **Select device**.
`rk-driver.exe --demo` opens a simulated keyboard, so you can look around without changing anything.

Close the web driver first: two programs changing the same keyboard get in each other's way.

| Page | What it does |
| --- | --- |
| Key Settings | Four Fn layers, Windows/Mac layout, right-click a key to restore it |
| Performance | Actuation, rapid trigger, dead zones, polling rate, calibration, live travel |
| Advanced Keys | DKS, MT, TGL, MPT, END, SOCD, macros, key test |
| Macro Manager | Record, edit, import and export (`.rk` files, same format as the site) |
| Lighting | 20 effects, static color, a color per key |
| WASD Snap Tap | Last pressed key wins for A/D and W/S, on any keyboard |
| Settings | Light mode, dark mode or match Windows, snap tap in the system tray, start with Windows, keyboard info, factory reset |

Key maps, travel, lighting and advanced keys are stored on the keyboard, in the selected profile.
Macros are stored in `%APPDATA%\RK Driver\macros.json`, because the keyboard cannot return them.
The light or dark choice and the snap tap and tray switches are stored beside them in `settings.json`.

## Choosing a keyboard

The first supported RK keyboard found opens by itself, also when it is plugged in later. With more than one, use the small
keyboard icon in the top right corner to switch.

## WASD snap tap

Hold A and press D (or W and S) and the key pressed last counts; let go of it and the first one counts again. This runs
on the PC, so it works with every keyboard, supported or not. It is off until you turn it on, and works while RK Driver
is open, also when minimized, or in the system tray (see below). There are two switches:

- **WASD Snap Tap** page: on for every keyboard.
- **Performance Settings > Advanced Settings**: remembered for the connected RK keyboard. It turns on by itself whenever
  that keyboard is plugged in, and off when it is unplugged. While it is on, WASD on any other connected keyboard follows
  it too, because Windows does not tell the app which keyboard a key press came from.

To keep it running after you close the window, turn on **Settings > Keep snap tap running in the system tray**. Only snap
tap stays, in a small process of its own without the window or its graphics. Click the icon near the clock to open RK
Driver again, or right-click it to exit.

To have it ready after signing in, turn on **Settings > Start RK Driver with Windows**. With **Start minimized** as well,
only the icon near the clock appears if the system tray setting is on; otherwise the window starts minimized on the
taskbar. Both are off until you turn them on.

A keyboard is recognised by a checksum of its model and serial number. Only the checksum is saved, in `settings.json`.

Delay measured on one Windows 11 PC, for made-up key events: about 0.02 ms more for a key press and 0.04 ms when
switching sides. Nothing is added while it is off. To measure your own PC:
`cargo test -p rk-driver snap_tap_with_real_events -- --ignored --nocapture`

**Some games forbid this.** Counter-Strike 2 kicks players for it on official servers, and anti-cheat programs may object
to key presses made by software. Check the rules of your game first. RK magnetic keyboards can do the same inside the
keyboard, with no work for the PC: **Advanced Keys**, then **SOCD**.

## Supported keyboards

These are the keyboards the app can set up. Snap tap works with all others too.


The magnetic models that use the site's "SparkLink" protocol (USB vendor `1CA2`):
C61, C68, C84, C87, C96, C98, M75HE, X87 and their regional versions; see `protocol/src/models.rs`.
Only the RK-C84 (firmware 0.0.7) has been tested on real hardware. Other RK keyboards and mice use different protocols
and are not supported.

## Differences from the site

- No firmware flashing. The button opens the official site.
- Dark mode and WASD snap tap for any keyboard, which the site does not have.
- English only.
- Values are read back after every change, and a failed change is reported.
- Some faults of the site are not copied. For example, it stores the global actuation point ten times too small.

## Build

You need [Rust](https://rustup.rs/) and the Visual Studio C++ build tools with the Windows SDK.
The app is built to `target\release\rk-driver.exe`. `tools\build-setup.ps1` builds the setup program.

```
cargo build --release
cargo test --workspace
```

Tests use a simulated keyboard. Two checks need a real one; both put it back as it was:

```
cargo test -p rk-driver real_keyboard -- --ignored
cargo run -p rk-protocol --example selftest
```
