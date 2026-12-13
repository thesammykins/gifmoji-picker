#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="$PWD/target"
cargo build --locked --release
version=$(awk -F '"' '/^version = / {print $2; exit}' Cargo.toml)
stage=$(mktemp -d target/macos.XXXXXXXX)
trap 'rm -rf "$stage"' EXIT
app="$stage/Shrug.app"
icons="$stage/Shrug.iconset"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$icons"
install -m755 target/release/shrug "$app/Contents/MacOS/shrug"
for n in 16 32 128 256 512; do
    sips -z "$n" "$n" assets/icon.png --out "$icons/icon_${n}x${n}.png" >/dev/null
    sips -z $((2*n)) $((2*n)) assets/icon.png --out "$icons/icon_${n}x${n}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$app/Contents/Resources/Shrug.icns"
cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>com.thesammykins.shrug</string>
<key>CFBundleName</key><string>Shrug</string>
<key>CFBundleExecutable</key><string>shrug</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleIconFile</key><string>Shrug.icns</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>LSUIElement</key><true/>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
EOF
codesign --force --sign - "$app"
codesign --verify --strict "$app"
ditto -c -k --keepParent "$app" "target/Shrug-$version-$(uname -m).zip"

input="$stage/Shrug Input.app"
mkdir -p "$input/Contents/MacOS" "$input/Contents/Resources"
install -m755 target/release/shrug "$input/Contents/MacOS/ShrugInput"
sips -s format tiff -z 18 18 assets/tray.png --out "$input/Contents/Resources/Shrug.tiff" >/dev/null
cat > "$input/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>com.thesammykins.inputmethod.Shrug</string>
<key>CFBundleName</key><string>Shrug Input</string>
<key>CFBundleExecutable</key><string>ShrugInput</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>$version</string>
<key>LSUIElement</key><true/>
<key>NSPrincipalClass</key><string>NSApplication</string>
<key>InputMethodConnectionName</key><string>com.thesammykins.inputmethod.Shrug.IMK_Connection</string>
<key>InputMethodServerControllerClass</key><string>ShrugController</string>
<key>TISInputSourceID</key><string>com.thesammykins.inputmethod.Shrug</string>
<key>TISIntendedLanguage</key><string>en</string>
<key>TISIconIsTemplate</key><true/>
<key>tsInputMethodIconFileKey</key><string>Shrug.tiff</string>
</dict></plist>
EOF
codesign --force --sign - "$input"
codesign --verify --strict "$input"
ditto -c -k --keepParent "$input" "target/ShrugInput-$version-$(uname -m).zip"
