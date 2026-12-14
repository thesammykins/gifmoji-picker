# Shrug

Type `:shrug` and pick 🤷 or `¯\_(ツ)_/¯` from the same list. Shrug is a Rust desktop picker built with [Rune](https://github.com/anomalyco/rune). It uses your system emoji font.

The picker and inline completion work differently:

- **Picker:** open Shrug, search, then click a result or press Enter to copy it. Paste it into your app. Esc hides the window. Press Ctrl+Shift+Space to bring it back while Shrug is running.
- **Inline:** on macOS with Accessibility or Linux with IBus, type `:thu` in a supported text field. Use ↑ or ↓ to change the selection. Enter inserts it and Esc keeps what you typed.

The picker runs on Apple silicon and Linux X11. Windows is unverified and doesn't have inline completion yet. On desktops that don't identify the foreground app, Shrug suppresses hotkey and inline activation so it doesn't override your exclusions. You can open the picker directly.

## macOS preview

With stable Rust and Xcode Command Line Tools installed, run `./macos/package.sh`. Unzip `target/Shrug-*.zip`, move Shrug to Applications and open it. The preview uses an ad hoc signature and isn't notarised. Click the menu bar face to open search, or right-click for Settings and Quit. Search `:settings` and press Return to change the trigger, hotkey, appearance, login item, shortcuts, exclusions or KLIPY key.

On first launch, try copying and pasting a reaction. Choose **Picker only** to stop there. You can repeat the walkthrough from Settings → Run setup.

For inline completion, choose **Set up inline → Allow access**. In System Settings → Privacy & Security, open **System & App Protection Override** on macOS 27.3 or later. Add Shrug with + and choose the apps where you want suggestions. On macOS 27.0–27.2, turn on Shrug under **Device Control and Data Access**. On earlier versions, use **Accessibility**. Return to Shrug and choose **Check access**. Keep your usual keyboard selected. If you installed Shrug Input from an earlier preview, remove it from Keyboard → Text Input → Edit.

Type `:` at the start of a line, after whitespace or immediately after a reaction you just inserted. You can change the trigger to `::` in Settings → Keyboard. Drag the inline header to move suggestions for this shortcut. The next one opens at the new cursor. The standalone picker remembers its position while Shrug runs.

Shrug checks up to 67 UTF-16 units before the cursor in the focused editable field. It skips secure fields and excluded apps, matches locally and replaces only the shortcut. Emoji, text and inline links leave the clipboard alone. Pasting a GIF uses the clipboard. While suggestions are open, Shrug handles the arrow keys, Return and Escape. Editors that don't expose text ranges, cursor bounds or replacement through macOS Accessibility may need the standalone picker.

## Run from source

Use current stable Rust. On Debian 13, install the build dependencies and a colour emoji font:

```sh
sudo apt install build-essential pkg-config libdbus-1-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-0 libwayland-dev libfontconfig-dev fonts-noto-color-emoji
cargo run --locked
```

Open **Settings → Excluded apps** to change where Shrug appears. Discord and Slack start on the list. Choose **+ Add app** to search open windows, or enter an app name or executable if it isn't listed. Remove an entry to enable Shrug there again. These rules apply to desktop apps, so excluding a browser affects all its tabs.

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

In the picker or inline on macOS, type `:wave`, press ↓ to select **Search KLIPY**, then press Return. Esc returns to local results. You can also type `:gif wave` in the standalone picker. Only explicit GIF searches and downloads contact KLIPY.

On macOS, click a GIF or press **Return** to copy the original GIF and its link as one clipboard item. Inline, Shrug also invokes the app’s Paste command. The receiving app chooses the format, so a text field gets the link and some editors may show a still image. Use **Shift+Return** for just the link. Shrug also uses the link if the download fails, exceeds 20 MB or takes longer than five seconds, or if it can’t find a Paste command. Other platforms copy the link.

In **Settings → KLIPY**, save your key and choose **After best match** (default) or **Last**. With Last, press ↑ from the first result to jump to GIF search. If nothing matches locally, GIF search is the only result. Linux IBus suggestions remain local.
