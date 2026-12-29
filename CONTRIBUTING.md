# Contributing

Ideas, bug reports, translations and code are all welcome.

1. For anything larger than a small fix, open an issue first.
2. Fork the repository and make a branch.
3. Run `cargo fmt`, `cargo clippy --all-targets` and `cargo test`.
4. Open a pull request that says what changes and why.

Some things to keep in mind:

- **Light first.** WinNotch sleeps until something happens. Avoid polling, and draw
  only when something looks different.
- **Private first.** Nothing goes online until the user asks for a tool that needs it.
- **Your own work.** Do not copy code, artwork or sounds from other apps.

## Where things are

- `src/main.rs`: the window, events, and what is shown when.
- `src/panel.rs`: the pages of the open notch, as a flat list of items.
- `src/render.rs`: draws those items. `led.rs` and `pet.rs` paint the eyes and pets.
- `src/window.rs` and `src/settings.rs`: the settings window and every setting.
- `src/lang.txt`: translations. Each line is one text in every language. Native
  speakers, please correct it.
- Each tool has its own file, such as `src/notes.rs`.
