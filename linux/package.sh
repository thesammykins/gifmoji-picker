#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="$PWD/target"
cargo build --release --locked
version=$(awk -F '"' '/^version = / {print $2; exit}' Cargo.toml)
arch=$(dpkg --print-architecture)
root=$(mktemp -d target/deb.XXXXXXXX)
trap 'rm -rf "$root"' EXIT
chmod 755 "$root"
install -Dm755 -s target/release/shrug "$root/usr/bin/shrug"
install -Dm644 linux/shrug.xml "$root/usr/share/ibus/component/shrug.xml"
sed -i 's|/usr/local/bin/shrug|/usr/bin/shrug|' "$root/usr/share/ibus/component/shrug.xml"
install -d "$root/DEBIAN" "$root/usr/share/applications"
cat > "$root/usr/share/applications/shrug.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Shrug
Exec=/usr/bin/shrug
Icon=face-smile
Categories=Utility;
EOF
cat > "$root/DEBIAN/control" <<EOF
Package: shrug
Version: $version
Architecture: $arch
Maintainer: Shrug contributors <thesammykins@users.noreply.github.com>
Depends: libc6 (>= 2.41), libgcc-s1, libxcb1, libdbus-1-3, libx11-6, libxkbcommon-x11-0, libwayland-client0, libfontconfig1, libvulkan1, fonts-noto-color-emoji
Recommends: ibus, ibus-gtk3, gnome-keyring, mesa-vulkan-drivers
Description: Emoji and text reaction picker with IBus completion
EOF
dpkg-deb --root-owner-group -Zgzip --build "$root" "target/shrug_${version}_${arch}.deb"
