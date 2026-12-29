# WinNotch

A notch for Windows with robotic eyes: a small bar at the top of the screen that
shows what is happening and opens when you hover over it.

Built in Rust on the Win32 API and Direct2D, to use as little CPU and memory as
possible. It sleeps until Windows reports an event and draws only when something
looks different.

Written from scratch. The behaviour was informed by studying an existing notch
app; see [docs/findings.md](docs/findings.md). No code or artwork from that app
is used here.

## Run

Needs Windows 10 or later, Rust, and the Visual Studio C++ build tools.

    cargo run --release
    cargo test

Right-click the notch to turn the eyes on or off, or to quit. Settings are kept
in `%APPDATA%\WinNotch\settings.txt`.
