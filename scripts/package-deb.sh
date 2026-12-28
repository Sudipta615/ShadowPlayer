#!/usr/bin/env bash
# Package ShadowPlayer into a Debian (.deb) package.
# Usage: scripts/package-deb.sh [binary-path] [target-triple] [output-dir]
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
binary="${1:-$here/target/release/shadowplayer}"
target="${2:-$(uname -m)-unknown-linux-gnu}"
out_dir="${3:-$here/target/distrib}"

# Ship the remote controller alongside the player.
remote_binary="${REMOTE_BINARY:-$(dirname "$binary")/shadowplayer-remote}"

# The version lives once, in [workspace.package] of the root manifest.
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$here/Cargo.toml" | head -1)"
if [[ -z "$version" ]]; then
    version="0.30.0"
fi

if [[ ! -x "$binary" ]]; then
    echo "error: $binary is not an executable; build it first (e.g. cargo build --release -p shadowplayer)" >&2
    exit 1
fi

case "$target" in
    x86_64*) arch="amd64" ;;
    aarch64*) arch="arm64" ;;
    armv7*) arch="armhf" ;;
    *) arch="all" ;;
esac

deb_name="shadowplayer_${version}_${arch}"
pkg_dir="$out_dir/$deb_name"

echo "Creating Debian package for $deb_name..."
rm -rf "$pkg_dir"
mkdir -p "$pkg_dir/DEBIAN" \
         "$pkg_dir/usr/bin" \
         "$pkg_dir/usr/share/applications" \
         "$pkg_dir/usr/share/metainfo" \
         "$pkg_dir/usr/share/doc/shadowplayer"

# 1. Install binaries
cp "$binary" "$pkg_dir/usr/bin/shadowplayer"
chmod 755 "$pkg_dir/usr/bin/shadowplayer"
if [[ -x "$remote_binary" ]]; then
    cp "$remote_binary" "$pkg_dir/usr/bin/shadowplayer-remote"
    chmod 755 "$pkg_dir/usr/bin/shadowplayer-remote"
fi

# 2. Desktop file and metainfo
sed 's|^Exec=shadowplayer |Exec=/usr/bin/shadowplayer |' "$here/crates/app/assets/shadowplayer.desktop" \
    > "$pkg_dir/usr/share/applications/shadowplayer.desktop"
cp "$here/crates/app/assets/io.github.shadowplayer.metainfo.xml" "$pkg_dir/usr/share/metainfo/"

# 3. Icons
for size in 16 24 32 48 64 128 256 512 1024; do
    icon_src="$here/crates/app/assets/icon-${size}.png"
    if [[ -f "$icon_src" ]]; then
        icon_dest="$pkg_dir/usr/share/icons/hicolor/${size}x${size}/apps"
        mkdir -p "$icon_dest"
        cp "$icon_src" "$icon_dest/shadowplayer.png"
    fi
done
mkdir -p "$pkg_dir/usr/share/icons/hicolor/scalable/apps"
cp "$here/crates/app/assets/icon.svg" "$pkg_dir/usr/share/icons/hicolor/scalable/apps/shadowplayer.svg"

# 4. Docs
cp "$here/README.md" "$pkg_dir/usr/share/doc/shadowplayer/"
cp "$here/LICENSE" "$pkg_dir/usr/share/doc/shadowplayer/copyright"

# 5. DEBIAN/control
# The binary links only ALSA/libc directly (`ldd` shows two libraries);
# winit/glutin and the desktop portals dlopen the X11/Wayland/xkbcommon/
# EGL/GL/dbus stacks at runtime. Those must be declared here or the
# package installs cleanly and then fails to start on a minimal system.
# libc6 >= 2.35 matches the oldest glibc the CI build (Ubuntu 22.04)
# targets; libasound2t64 is the Ubuntu 24.04+ name for libasound2.
cat > "$pkg_dir/DEBIAN/control" << EOF
Package: shadowplayer
Version: ${version}
Section: sound
Priority: optional
Architecture: ${arch}
Maintainer: ShadowPlayer Developers <https://github.com/Sudipta615/ShadowPlayer>
Depends: libasound2 (>= 1.2.0) | libasound2t64, libc6 (>= 2.35), libgcc-s1, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libwayland-cursor0, libx11-6, libxcursor1, libxi6, libxrandr2, libxrender1, libxext6, libegl1, libgl1, libdbus-1-3
Description: Audiophile playback for the music you already own.
 A local-first desktop music player built in Rust: bit-perfect output,
 studio-grade DSP chain, 100,000-track library that stays fast, and
 zero accounts, cloud dependencies, or telemetry.
EOF

# 6. Post-install and post-removal triggers
cat > "$pkg_dir/DEBIAN/postinst" << 'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t /usr/share/icons/hicolor || true
fi
EOF
chmod 755 "$pkg_dir/DEBIAN/postinst"

cat > "$pkg_dir/DEBIAN/postrm" << 'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t /usr/share/icons/hicolor || true
fi
EOF
chmod 755 "$pkg_dir/DEBIAN/postrm"

# 7. Build package
mkdir -p "$out_dir"
dpkg-deb --build "$pkg_dir" "$out_dir/${deb_name}.deb"
rm -rf "$pkg_dir"

echo "Created $out_dir/${deb_name}.deb"

