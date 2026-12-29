# Findings: Vayli 1.1.102 (Modi Studio)

Static analysis with REA. The app was not run, and no method was decompiled, so
these come from metadata, constants and strings.

`Vayli.exe` SHA-256: `eaf75f70b0282b6da72826460e3e43270cace677c31bdac875a98b885763ab6e`

## Structure

- `Vayli.exe`: C#/WPF on .NET Framework 4.x, not obfuscated.
- `DropHost/Vayli.Drop.exe`: .NET 10 / ASP.NET Core file transfer server.

## Notch

- Phases: Hidden, Resting, Peeking, Opening, Open, Closing, Transient.
- Visibility modes: Desktop, Smart, AlwaysVisible, Minimal, Hidden.
- Hover delay choices: 0, 120 or 300 ms. Close grace constant: 150 ms.
- Pointer poll constants: 40 ms active, 250 ms resting.
- A watchdog resets the notch when its state and visuals disagree.
- Hides for a fullscreen app on the notch's display.

## Eyes

- Optional, with several styles, saved in `eyes.json`.
- Follow the pointer, blink (sometimes twice), and glance around when idle.
- Drawn at most every 33 ms; treated as idle after 2500 ms without movement.

## Activities

Priority order: critical, media, timer, transient, ambient clock, companion.
Transient activities expire; the next one down is then shown.

## Tools

Each tool has an id, name, icon, view, desired size and lifecycle, and is held
in a registry. Ids seen include home, clipboard, notes, timer, shelf, calendar,
weather, links, units, converter, screentime, system, analytics, revenue,
aicoding and drop.

## What WinNotch does differently

- State is a function of time and input. No animation callbacks, so there is no
  stuck state for a watchdog to repair.
- Hovering uses Windows mouse events, not a pointer poll.
- The eyes are our own LED design.
- Clipboard history stays in memory and skips content marked private.
- No accounts, licensing, telemetry or network access.
