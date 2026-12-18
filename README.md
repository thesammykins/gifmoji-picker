# Shrug

Type `:shrug` where you’re writing and pick 🤷 or `¯\_(ツ)_/¯` from the same list. Shrug finds emoji, text reactions and your own shortcuts locally. Add a KLIPY key if you want GIFs too.

**[Download Shrug](https://github.com/thesammykins/gifmoji-picker/releases/latest)** · [Set up inline suggestions](#inline-suggestions) · [Search GIFs](#gif-search) · [Build from source](#build-from-source)

<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="assets/screenshots/laugh.png">
  <img src="assets/screenshots/search.webp" width="364" alt="Typing ::shaka finds 🤙. Typing ::laugh shows local reactions first, then KLIPY previews. The down arrow selects a GIF.">
</picture>

Recorded at normal speed on Linux with **Search KLIPY with emoji** enabled.

## Get started

| Download | Install | Where it works |
| --- | --- | --- |
| [macOS · Apple silicon](https://github.com/thesammykins/gifmoji-picker/releases/latest) | Unzip the app and move it to Applications. The build is ad hoc signed and isn’t notarised. | Menu bar picker and inline suggestions in supported editors |
| [Linux · amd64](https://github.com/thesammykins/gifmoji-picker/releases/latest) | On Debian 13, run `sudo apt install ./shrug_*_amd64.deb` from your downloads folder. | X11 picker and local inline suggestions through IBus |
| [Windows · x64](https://github.com/thesammykins/gifmoji-picker/releases/latest/download/shrug.exe) | Run `shrug.exe`. | Experimental standalone picker. No inline suggestions yet. |

Open Shrug and try `shaka` for 🤙. Press **↑** or **↓** to choose a result and **Enter** to copy it, then paste it into your app. **Ctrl+Shift+Space** brings the picker back while Shrug is running. On macOS you can also click the face in the menu bar.

With inline suggestions on, **Enter** replaces the shortcut directly in your text. **Esc** leaves what you typed alone. The default trigger is `:`. The screenshots use `::`, which you can choose in **Settings → Keyboard**.

## Make it yours

Pick 😂 a few times with `:joy` and it moves up when you search for `:laugh` too. Open the picker with an empty search or type `::` with the double trigger enabled to see your favourites. Shrug keeps the history on your device and gives older picks less weight over time.

Highlight a reaction and press **Shift+Backspace** (⇧⌫ on Mac) to forget it without changing your search. You can still find it by name. Change the shortcut in **Settings → Keyboard → Forget favourite**, or clear the whole history in **Settings → Emoji defaults → Reset learned favourites**.

Click the cog or search for `settings` and press **Enter**.

- Choose a default skin tone and **Neutral**, **Female** or **Male** under **Settings → Emoji defaults**. Shrug uses your system emoji font.
- Add a shortcut like `:brb` for “Back in five”, or save a text reaction you don’t want to type twice.
- Leave Slack and Discord to their own pickers. Both start in **Excluded apps**. Add another app by window name or executable, or remove one to bring Shrug back. Excluding a browser covers all its tabs.

If your desktop can’t tell Shrug which app is active, Shrug skips the hotkey and inline suggestions to respect those exclusions. You can still open the picker directly.

## GIF search

Save your [KLIPY API key](https://partner.klipy.com/api-keys) in **Settings → GIF search**. Type `:wave`, press **↓** to reach **Search KLIPY**, then **Enter**. **Esc** returns to local results. If you put the search action **Last**, press **↑** from the first match instead. In the standalone picker, `gif wave` followed by **Enter** goes straight to GIFs.

Turn on **Search KLIPY with emoji** to see GIFs alongside local matches. Choose **Below three** or **After best match**. You can select a GIF by title before its preview loads. If you’ve already moved to a local match, it stays selected as GIFs arrive.

<img src="assets/screenshots/laugh.png" width="46%" alt="Light picker showing two KLIPY GIFs below three local matches for ::laugh"> <img src="assets/screenshots/wave.png" width="46%" alt="Dark picker with a text wave still selected after GIFs arrived above it">

**What leaves your computer:** by default, Shrug only contacts KLIPY when you explicitly search for GIFs or download one. With mixed search on, a 200 ms pause sends the current search term to KLIPY, even if you end up picking an emoji. This applies to the standalone picker and macOS inline suggestions. Linux IBus stays local.

On macOS, **Return** copies the GIF and its link together. Inline, Shrug also invokes Paste. The receiving app chooses what to use. A text field gets the link, and some editors show a still image. **Shift+Return** selects just the link. Shrug falls back to the link if the download fails, exceeds 20 MB, takes longer than five seconds or there’s no Paste command. Linux and Windows copy the link.

Shrug saves the key in your OS credential store. Linux needs an unlocked Secret Service provider. From a terminal, use `shrug --set-klipy-key` or `shrug --remove-klipy-key`. A non-empty `KLIPY_API_KEY` environment variable takes precedence.

## Inline suggestions

### macOS

<img src="assets/screenshots/inline.png" width="601" alt="Shrug beside the cursor in TextEdit. Typing ::shrug after ‘Where did the weekend go?’ brings up emoji and text shrugs.">

Choose **Picker only** during setup if you just want to copy and paste. To enable inline suggestions later, open **Settings → Run setup**, then **Set up inline → Allow access**. In **System Settings → Privacy & Security**, use the pane for your macOS version:

| macOS | Where to allow Shrug |
| --- | --- |
| 27.3 or later | **System & App Protection Override**. Add Shrug with **+** and choose the apps where you want suggestions. |
| 27.0–27.2 | **Device Control and Data Access** |
| Earlier versions | **Accessibility** |

Return to Shrug and choose **Check access**. Keep your usual keyboard selected. If you installed Shrug Input from an earlier preview, remove it from **Keyboard → Text Input → Edit**.

Try `:wave` in TextEdit at the start of a line, after whitespace or immediately after a reaction. Drag the header to move the suggestions. The next search opens beside the cursor again.

Shrug checks up to 67 UTF-16 units before the cursor in the focused editable field. It skips secure fields and excluded apps. Inserting emoji, text and links inline leaves the clipboard alone. Pasting a GIF uses the clipboard. If an editor doesn’t expose text ranges, cursor bounds or replacement through Accessibility, use the standalone picker.

### Linux

Install IBus and the input module for your apps, such as `ibus-gtk3` for GTK 3. The Debian package registers the Shrug engine. Restart IBus or sign out and back in, select **Shrug** as your input source and try `:wave` in a GTK editor. You can close the standalone picker.

## Build from source

Shrug uses stable Rust and [Rune](https://github.com/anomalyco/rune). Run `cargo run --locked` from the repository root. On macOS, install Xcode Command Line Tools and run `./macos/package.sh` to build the app zip. On Windows, `cargo build --locked --release` produces `target/release/shrug.exe`.

On Debian 13, install the dependencies before building:

```sh
sudo apt install build-essential pkg-config libdbus-1-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-0 libwayland-dev libfontconfig-dev fonts-noto-color-emoji
./linux/package.sh
```

To register a local debug build with IBus instead of installing the Debian package:

```sh
cargo build --locked
sudo install -m755 target/debug/shrug /usr/local/bin/shrug
sudo install -m644 linux/shrug.xml /usr/share/ibus/component/shrug.xml
```

`cargo run --locked -- --config` prints the path to `settings.json`. If you edit it by hand, restart Shrug to pick up the changes. For example, `"trigger": "::"` sets a doubled colon and `"shortcuts": {"brb": "Back in five"}` adds a text expansion.

### Sign and notarise a macOS release

Use a trusted ZIP from `macos/package.sh` or the matching GitHub build. Check its SHA-256 against the build before signing. Run these steps on macOS with Xcode installed and `APPLE_TEAM_ID` set. The normal GitHub build stays ad hoc signed and needs no secrets.

1. Sign with **Developer ID Application**. Set `DEVELOPER_ID_SHA1` to the identity hash from `security find-identity -v -p codesigning` on the Mac holding the private key. Alternatively, leave it unset to use Xcode automatic signing. Cloud signing needs [Developer ID access](https://developer.apple.com/help/account/certificates/cloud-managed-certificates/). If `ASC_KEY_PATH` is unset, Xcode uses the signed-in account.
2. Submit the signed ZIP using an App Store Connect team key (`ASC_KEY_PATH`, `ASC_KEY_ID`, `ASC_ISSUER_ID`). You can transfer just the signed ZIP to another Mac for this step. The signing private key stays on the first Mac.

```sh
./macos/notarize.sh sign target/Shrug-0.3.0-arm64.zip
./macos/notarize.sh submit target/Shrug-0.3.0-arm64-signed.zip
```

Keep the submission ID. If the wait times out or stapling fails, append the ID to the same `submit` command to resume without uploading again. If the upload was interrupted before you got an ID, check `xcrun notarytool history` with the same credentials first. Distribute only the `-signed-notarized.zip` produced after Apple accepts the submission and the extracted app passes signature, ticket and Gatekeeper checks.
