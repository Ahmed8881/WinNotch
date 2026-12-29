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
- **Timer:** countdowns, 25/5 focus rounds, a stopwatch and water reminders.
- **Clipboard:** the last 20 texts you copied, in memory only. Skips anything a
  password manager marks as private.
- **Settings:** when the notch shows (always, small over maximized apps, only on
  the desktop, always small, hidden), rules per app, how it opens, colour, and
  start with Windows.
- **Notes, calendar, links:** saved on this PC. The calendar repeats events and
  reminds you.
- **File shelf:** drop files on the notch, drag them out later.
- **World clocks and unit converter.**
- **Screen time:** per program and day, with a daily limit. Never leaves this PC.
- **System:** processor, memory, disk and network, measured only while you look.
- **Background sounds:** rain, wind, waves, fire and noise, generated as they play.
- **Message:** shows your own text on the notch.
- **Weather, currencies and song lyrics:** from open-meteo.com, exchangerate-api.com
  and lrclib.net. Nothing is sent until you use them; lyrics are off at first.
- **Phone transfer:** scan a code to send files to and from a phone on the same network.
- **Picture converter:** to JPG, PNG, PDF or ICO, smaller if you like.
- **AI usage:** tokens used by Claude Code and Codex, counted from their logs on this PC.
- **Visitors and sales:** from Plausible and Stripe with your own keys, kept encrypted.
- **Alerts:** volume, charger and low battery, internet, Bluetooth devices and
  copied text. Each can be turned off.
- **Win+Alt+N** or the tray icon opens it from anywhere, even when hidden.

## Run

Needs Windows 10 or later, Rust, and the Visual Studio C++ build tools.

    cargo run --release
    cargo test

Right-click the notch to turn the eyes on or off, or to quit. Settings are kept
in `%APPDATA%\WinNotch\settings.txt`.
