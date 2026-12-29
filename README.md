<div align="center">

# WinNotch

**A free notch for Windows that looks back at you.**

Music, timers, notes, files, weather and alerts at the top of your screen.

[![Download](https://img.shields.io/github/v/release/Ahmed8881/WinNotch?label=download&color=0b6f8c)](https://github.com/Ahmed8881/WinNotch/releases/latest/download/WinNotch-Setup.exe)
[![Check](https://github.com/Ahmed8881/WinNotch/actions/workflows/check.yml/badge.svg)](https://github.com/Ahmed8881/WinNotch/actions/workflows/check.yml)
[![MIT licence](https://img.shields.io/badge/licence-MIT-0b6f8c)](LICENSE)

[Website](https://ahmed8881.github.io/WinNotch/) · [Download](https://github.com/Ahmed8881/WinNotch/releases/latest/download/WinNotch-Setup.exe) · [Report a problem](https://github.com/Ahmed8881/WinNotch/issues/new/choose) · [Contribute](CONTRIBUTING.md)

<img src="docs/images/home.png" width="660" alt="The open notch, with two white eyes above the time and date">

</div>

## Install

1. **[Download WinNotch-Setup.exe](https://github.com/Ahmed8881/WinNotch/releases/latest/download/WinNotch-Setup.exe)** and open it.
2. That is all. It installs for your account only, needs no administrator, and starts by itself.

Works on 64-bit Windows 10 and 11. The program is not signed, so Windows may ask first:
choose **More info**, then **Run anyway**. To remove it, use Windows Settings, Apps.

## See it

<img src="docs/images/pets.png" alt="The seven pets: bear, cat, dog, bunny, fox, panda and penguin">

| | |
|:-:|:-:|
| <img src="docs/images/tools.png" alt="The tools page"> | <img src="docs/images/midnight.png" alt="Midnight blue theme"> |
| Every tool, one move away | Midnight blue theme |
| <img src="docs/images/light.png" alt="Light theme"> | <img src="docs/images/ember.png" alt="Ember theme"> |
| Light theme | Ember theme |

<img src="docs/images/glass.png" width="720" alt="The liquid glass theme, blurring what is behind it">

Liquid glass blurs what is behind the notch (Windows 11).

<img src="docs/images/settings-notch.png" width="720" alt="The settings window, with a live preview of the notch and cards to choose from">

Everything can be changed in one window, with a search (Ctrl+K) and a live preview.

## What it does

| | |
|---|---|
| **The notch** | Three shapes: a notch that grows out of the screen edge, a line, or a floating island. Time and battery at rest, and four opening animations. |
| **Eyes and pets** | Eyes in seven kinds, from classic to cat, or one of seven pets. They follow the pointer, blink and look around. Or neither, and see the time instead. |
| **Hello** | Says hello with your name when you sign in, and then the eyes wake up. |
| **Media** | Shows and controls whatever is playing, with its cover and synced lyrics if you want them. Volume, mute and screen brightness are right below. |
| **Alerts** | Copied text and pictures, volume, brightness, charger and low battery, internet, Bluetooth. Each can be turned off. |
| **Water and breaks** | A reminder to drink every 2 hours, or as often as you choose, and a count of today's glasses. |
| **Timer** | Countdowns, 25/5 focus rounds and a stopwatch. |
| **Clipboard** | The last 20 texts you copied, in memory only. Pin the ones you need again. Skips what a password manager marks as private. |
| **Notes, calendar, links** | Saved on this PC. The calendar repeats events and reminds you. |
| **File shelf** | Drop files on the notch, drag them out later. |
| **Phone transfer** | Scan a code to send files to and from a phone on the same network. |
| **Picture converter** | To JPG, PNG, PDF or ICO, smaller if you like. |
| **Weather, clocks, units** | Forecasts, world clocks, and a converter with today's currency rates. |
| **Screen time and system** | Time per program with a daily limit; processor, memory, disk and network. |
| **Background sounds** | Rain, wind, waves, fire and noise, generated as they play. |
| **AI usage** | Tokens used by Claude Code and Codex, counted from their logs on this PC. |
| **Visitors and sales** | From Plausible and Stripe with your own keys, kept encrypted. |
| **Settings** | Ten themes including liquid glass, colours, shape, size, edge light, rules per app, which tools you see, 15 languages and backups. |

**Win+Alt+N** or the tray icon opens it from anywhere. Arrow keys, Tab, Enter and Esc work inside.

## Private and light

- No account and no tracking. It goes online only for tools you use: open-meteo.com,
  exchangerate-api.com, lrclib.net, and Plausible or Stripe if you connect them.
- It is one small Rust program on the Win32 API and Direct2D. It sleeps until Windows
  reports an event, and draws only when something looks different.
- Your notes and settings are plain files in `%APPDATA%\WinNotch`.

## Build it yourself

Needs Windows 10 or later, [Rust](https://rustup.rs) and the Visual Studio C++ build tools.

    cargo run --release
    cargo test

The pets are 3D models made for this project. `art/pets.py` builds and renders them with Blender.

## Take part

Bug reports, ideas, translations and code are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md).
Please report security problems privately, as [SECURITY.md](SECURITY.md) describes.

[MIT licence](LICENSE). The [Inter](https://rsms.me/inter/) typeface in `src/fonts` has its own, the [SIL Open Font License](src/fonts/OFL.txt).
