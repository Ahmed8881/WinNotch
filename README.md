# WinNotch

A notch for Windows with robotic eyes: a small bar at the top of the screen that
shows what is happening and opens when you hover over it.

Built in Rust on the Win32 API and Direct2D, to use as little CPU and memory as
possible. It sleeps until Windows reports an event and draws only when something
looks different.

Written from scratch. The behaviour was informed by studying an existing notch
app; see [docs/findings.md](docs/findings.md). No code or artwork from that app
is used here.

## What it does

- **Eyes:** follow the pointer, blink, and glance around. Can be turned off.
- **Home:** time and date.
- **Media:** shows and controls whatever is playing.
- **Timer:** 1, 5, 10 or 25 minutes, counting down in the closed notch.
- **Clipboard:** the last 20 texts you copied, in memory only. Skips anything a
  password manager marks as private.
- **Settings:** when the notch shows (always, small over maximized apps, only on
  the desktop, always small, hidden), rules per app, how it opens, colour, and
  start with Windows.
- **Alerts:** volume, charger and low battery, internet, Bluetooth devices and
  copied text. Each can be turned off.
- **Win+Alt+N** or the tray icon opens it from anywhere, even when hidden.

## Run

Needs Windows 10 or later, Rust, and the Visual Studio C++ build tools.

    cargo run --release
    cargo test

Right-click the notch to turn the eyes on or off, or to quit. Settings are kept
in `%APPDATA%\WinNotch\settings.txt`.
