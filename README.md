# Shrug

Type `:shrug` and pick 🤷 or `¯\_(ツ)_/¯` from the same list. Shrug is a Rust desktop picker built with [Rune](https://github.com/anomalyco/rune). It uses your system emoji font.

The picker and inline completion work differently:

- **Picker:** open Shrug, search, then click a result or press Enter to copy it. Paste it into your app. Esc hides the window. Press Ctrl+Shift+Space to bring it back while Shrug is running.
- **Inline:** on Linux with IBus, type `:thu` in a text field. Use ↑ or ↓ to change the selection. Enter inserts it and Esc keeps what you typed.

Development is at the Linux preview stage. The picker has been exercised on X11. macOS and Windows need verification and don't have inline input methods yet. On desktops that don't identify the foreground app, Shrug suppresses hotkey and inline activation so it doesn't override your exclusions. You can open the picker directly.

## Run from source

Use current stable Rust. On Debian 13, install the build dependencies and a colour emoji font:

```sh
sudo apt install build-essential pkg-config libdbus-1-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-0 libwayland-dev libfontconfig-dev fonts-noto-color-emoji
cargo run --locked
```

Open **Excluded apps** to change where Shrug appears. Discord and Slack start on the list. Choose **+ Add app** to search open windows, or enter an app name or executable if it isn't listed. Remove an entry to enable Shrug there again. These rules apply to desktop apps, so excluding a browser affects all its tabs.

`cargo run --locked -- --config` prints the settings file path. You can change `hotkey`, set `trigger` to a punctuation mark or a doubled mark like `::`, choose `skin_tone` (0 for the default, 1–5 for light to dark), or set `shortcuts` to a map like `{"brb": "Back in five"}`. Restart Shrug after editing the file by hand.

## Enable inline completion on Linux

Install IBus and the input module for your apps (e.g. `ibus-gtk3` for GTK 3). With IBus configured as your desktop input method, install the binary and register the engine:

```sh
cargo build --locked
sudo install -m755 target/debug/shrug /usr/local/bin/shrug
sudo install -m644 linux/shrug.xml /usr/share/ibus/component/shrug.xml
```

Restart IBus or sign out and back in. Select **Shrug** as your input source and try `:wave` in a GTK editor. The engine uses the desktop's IBus candidate list and commits text directly. It doesn't need the picker window open.

## Search KLIPY

Get a [KLIPY API key](https://partner.klipy.com/api-keys) and run `cargo run --locked -- --set-klipy-key`. The prompt hides your input and saves the key in the OS credential store. On Linux this needs an unlocked Secret Service provider. Use `--remove-klipy-key` to delete it. A non-empty `KLIPY_API_KEY` environment variable takes precedence.

In the picker, type `:gif wave` and press Enter, or select **Search KLIPY** beneath a local search. Choose a GIF to copy its URL. Only explicit GIF searches contact KLIPY. Local emoji, text faces, symbols and shortcuts work offline.
