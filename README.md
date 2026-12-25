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
| Settings | Light mode, dark mode or match Windows, keyboard info, factory reset |

Key maps, travel, lighting and advanced keys are stored on the keyboard, in the selected profile.
Macros are stored in `%APPDATA%\RK Driver\macros.json`, because the keyboard cannot return them.
The light or dark choice is stored beside them in `settings.json`.

## Supported keyboards

The magnetic models that use the site's "SparkLink" protocol (USB vendor `1CA2`):
C61, C68, C84, C87, C96, C98, M75HE, X87 and their regional versions; see `protocol/src/models.rs`.
Only the RK-C84 (firmware 0.0.7) has been tested on real hardware. Other RK keyboards and mice use different protocols
and are not supported.

## Differences from the site

- No firmware flashing. The button opens the official site.
- Dark mode, which the site does not have.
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
