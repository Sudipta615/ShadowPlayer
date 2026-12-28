#!/usr/bin/env bash
# Package ShadowPlayer into a portable Linux tarball with install/uninstall scripts.
# Usage: scripts/package-tarball.sh [binary-path] [target-triple] [output-dir]
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
binary="${1:-$here/target/release/shadowplayer}"
target="${2:-$(uname -m)-unknown-linux-gnu}"
out_dir="${3:-$here/target/distrib}"

# The version lives once, in [workspace.package] of the root manifest.
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$here/Cargo.toml" | head -1)"
if [[ -z "$version" ]]; then
    version="0.30.0"
fi

if [[ ! -x "$binary" ]]; then
    echo "error: $binary is not an executable; build it first (e.g. cargo build --release -p shadowplayer)" >&2
    exit 1
fi

archive_name="shadowplayer-${version}-${target}"
stage="$out_dir/$archive_name"

# `cargo build -p shadowplayer` builds both binaries. Ship the remote next to
# the player so the documented headless/remote workflow works from the tarball.
remote_binary="${REMOTE_BINARY:-$(dirname "$binary")/shadowplayer-remote}"

echo "Creating portable tarball for $archive_name..."
rm -rf "$stage"
mkdir -p "$stage/bin" "$stage/share/applications" "$stage/share/metainfo"

# 1. Install binaries
cp "$binary" "$stage/bin/shadowplayer"
chmod 755 "$stage/bin/shadowplayer"
if [[ -x "$remote_binary" ]]; then
    cp "$remote_binary" "$stage/bin/shadowplayer-remote"
    chmod 755 "$stage/bin/shadowplayer-remote"
else
    echo "notice: $remote_binary not found; tarball will not include shadowplayer-remote" >&2
fi

# 2. Desktop file and metainfo
cp "$here/crates/app/assets/shadowplayer.desktop" "$stage/share/applications/"
cp "$here/crates/app/assets/io.github.shadowplayer.metainfo.xml" "$stage/share/metainfo/"

# 3. Icons
for size in 16 24 32 48 64 128 256 512 1024; do
    icon_src="$here/crates/app/assets/icon-${size}.png"
    if [[ -f "$icon_src" ]]; then
        icon_dest="$stage/share/icons/hicolor/${size}x${size}/apps"
        mkdir -p "$icon_dest"
        cp "$icon_src" "$icon_dest/shadowplayer.png"
    fi
done
mkdir -p "$stage/share/icons/hicolor/scalable/apps"
cp "$here/crates/app/assets/icon.svg" "$stage/share/icons/hicolor/scalable/apps/shadowplayer.svg"

# 4. Docs and licenses
cp "$here/README.md" "$stage/"
cp "$here/LICENSE" "$stage/"

# 5. install.sh
cat > "$stage/install.sh" << 'EOF'
#!/usr/bin/env bash
# Install ShadowPlayer to system or user directory
set -euo pipefail

prefix="${PREFIX:-}"
if [[ -z "$prefix" ]]; then
    if [[ $EUID -eq 0 ]]; then
        prefix="/usr/local"
    else
        prefix="$HOME/.local"
    fi
fi

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

echo "Installing ShadowPlayer to $prefix..."
mkdir -p "$prefix/bin" "$prefix/share/applications" "$prefix/share/metainfo" "$prefix/share/icons"

cp "$here/bin/shadowplayer" "$prefix/bin/"
chmod 755 "$prefix/bin/shadowplayer"
if [[ -f "$here/bin/shadowplayer-remote" ]]; then
    cp "$here/bin/shadowplayer-remote" "$prefix/bin/"
    chmod 755 "$prefix/bin/shadowplayer-remote"
fi

if [[ $EUID -ne 0 ]]; then
    # Add the installed binary as a fallback. Launching it promotes it.
    if ! "$prefix/bin/shadowplayer" --install-desktop; then
        echo "warning: Installed ShadowPlayer, but could not update Open With." >&2
    fi
else
    # A system installation must not write to any user's profile.
    desktop="$prefix/share/applications/shadowplayer.desktop"
    if [[ "$prefix" == /usr/local ]]; then
        sed 's|^Exec=shadowplayer |Exec=/usr/local/bin/shadowplayer |' \
            "$here/share/applications/shadowplayer.desktop" > "$desktop"
    else
        cp "$here/share/applications/shadowplayer.desktop" "$desktop"
    fi
fi
cp "$here/share/metainfo/io.github.shadowplayer.metainfo.xml" "$prefix/share/metainfo/"
cp -r "$here/share/icons/hicolor" "$prefix/share/icons/"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$prefix/share/applications" || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$prefix/share/icons/hicolor" || true
fi

# The binary links ALSA directly and dlopens the X11/Wayland/xkbcommon
# stacks at runtime; warn now rather than failing silently at launch.
if command -v ldd >/dev/null 2>&1; then
    missing="$(ldd "$prefix/bin/shadowplayer" 2>/dev/null | grep 'not found' || true)"
    if [[ -n "$missing" ]]; then
        echo "warning: some libraries are missing on this system:" >&2
        echo "$missing" >&2
        echo "Install the runtime packages for your distribution (Debian/Ubuntu:" >&2
        echo "libasound2 libxkbcommon0 libwayland-client0 libwayland-cursor0 libx11-6" >&2
        echo "libxcursor1 libxi6 libxrandr2 libxrender1 libxext6 libegl1 libgl1 libdbus-1-3)" >&2
    fi
fi

echo "Installation complete! Run 'shadowplayer' to start."
EOF
chmod 755 "$stage/install.sh"

# 6. uninstall.sh
cat > "$stage/uninstall.sh" << 'EOF'
#!/usr/bin/env bash
# Uninstall ShadowPlayer
set -euo pipefail

prefix="${PREFIX:-}"
if [[ -z "$prefix" ]]; then
    if [[ $EUID -eq 0 ]]; then
        prefix="/usr/local"
    else
        prefix="$HOME/.local"
    fi
fi

echo "Uninstalling ShadowPlayer from $prefix..."
rm -f "$prefix/bin/shadowplayer"
rm -f "$prefix/bin/shadowplayer-remote"
desktop="$prefix/share/applications/shadowplayer.desktop"
if [[ $EUID -ne 0 ]]; then
    dispatcher="${XDG_DATA_HOME:-$HOME/.local/share}/shadowplayer/desktop/open"
    if [[ -x "$dispatcher" ]]; then
        "$dispatcher" --prune
    fi
elif [[ -f "$desktop" ]] && ! grep -Fxq 'X-ShadowPlayer-Managed=true' "$desktop"; then
    rm -f "$desktop"
fi
rm -f "$prefix/share/metainfo/io.github.shadowplayer.metainfo.xml"
rm -f "$prefix/share/icons/hicolor/"*"/apps/shadowplayer."*

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$prefix/share/applications" || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$prefix/share/icons/hicolor" || true
fi

echo "Uninstall complete."
EOF
chmod 755 "$stage/uninstall.sh"

# 7. Create tarball
tar -czf "$out_dir/${archive_name}.tar.gz" -C "$out_dir" "$archive_name"
rm -rf "$stage"

echo "Created $out_dir/${archive_name}.tar.gz"

