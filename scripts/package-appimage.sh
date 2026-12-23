#!/usr/bin/env bash
# Package ShadowPlayer into a Linux AppImage.
# Usage: scripts/package-appimage.sh [binary-path] [target-triple] [output-dir]
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
binary="${1:-$here/target/release/shadowplayer}"
target="${2:-$(uname -m)-unknown-linux-gnu}"
out_dir="${3:-$here/target/distrib}"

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
    x86_64*) arch="x86_64" ;;
    aarch64*) arch="aarch64" ;;
    *) arch="$(uname -m)" ;;
esac

appdir="$out_dir/ShadowPlayer.AppDir"
appimage="$out_dir/shadowplayer-${version}-${arch}.AppImage"

echo "Creating AppDir for ShadowPlayer..."
rm -rf "$appdir"
mkdir -p "$appdir/usr/bin" \
         "$appdir/usr/share/applications" \
         "$appdir/usr/share/metainfo" \
         "$appdir/usr/share/icons/hicolor/256x256/apps" \
         "$appdir/usr/share/icons/hicolor/scalable/apps"

# 1. Install binaries
cp "$binary" "$appdir/usr/bin/shadowplayer"
chmod 755 "$appdir/usr/bin/shadowplayer"
if [[ -x "$remote_binary" ]]; then
    cp "$remote_binary" "$appdir/usr/bin/shadowplayer-remote"
    chmod 755 "$appdir/usr/bin/shadowplayer-remote"
fi

# 2. Desktop file and metainfo
cp "$here/crates/app/assets/shadowplayer.desktop" "$appdir/usr/share/applications/"
cp "$here/crates/app/assets/shadowplayer.desktop" "$appdir/"
cp "$here/crates/app/assets/io.github.shadowplayer.metainfo.xml" "$appdir/usr/share/metainfo/"

# 3. Icons
cp "$here/crates/app/assets/icon-256.png" "$appdir/usr/share/icons/hicolor/256x256/apps/shadowplayer.png"
cp "$here/crates/app/assets/icon-256.png" "$appdir/shadowplayer.png"
cp "$here/crates/app/assets/icon-256.png" "$appdir/.DirIcon"
cp "$here/crates/app/assets/icon.svg" "$appdir/usr/share/icons/hicolor/scalable/apps/shadowplayer.svg"

# 3b. Bundle the runtime libraries the binary needs but does not link
# directly. winit/glutin dlopen the
# X11 stack and the portals dlopen libdbus, so on
# a minimal system an AppImage with no bundled libraries simply fails
# to start. Copy those libraries (and their dependencies) into usr/lib,
# which AppRun already puts first on LD_LIBRARY_PATH.
#
# Deliberately NOT bundled: libc/libm/ld-linux (must be the host's) and
# libGL/libEGL/libGLX/libdrm (the host's Mesa/driver stack must serve
# its own GPU; a build machine's copies break rendering elsewhere).
# Mesa and the compositor need the host's matching Wayland libraries.
# ALSA loads the host's PCM plugins. Bundling an older libasound hides
# symbols required by newer PipeWire plugins and makes snd_pcm_open fail.
# libxkbcommon-x11 creates keymaps that libxkbcommon reads. Loading
# different versions of the pair can crash on the first key press.
mkdir -p "$appdir/usr/lib"

bundle_excluded() {
    case "$(basename "$1")" in
        libc.so.*|libm.so.*|libpthread.so.*|libdl.so.*|librt.so.*|ld-linux*.so*|\
        libxkbcommon.so.*|libxkbcommon-x11.so.*|libasound.so.*|libasound_module_*.so*|\
        libwayland-*.so.*|libGL.so.*|libEGL.so.*|libGLX.so.*|libGLdispatch.so.*|libdrm.so.*|libgbm.so.*)
            return 0 ;;
        *) return 1 ;;
    esac
}

bundled_count=0
copy_lib() {
    local src="$1" dest="$appdir/usr/lib/$(basename "$1")"
    [[ -f "$dest" ]] && return 0
    cp -L "$src" "$dest"
    bundled_count=$((bundled_count + 1))
}

# Breadth-first over `ldd` output, seeded with the player binary itself
# plus every dlopen'ed soname.
queue=("$binary")
for soname in libX11.so.6 \
              libX11-xcb.so.1 libXcursor.so.1 libXi.so.6 libXrandr.so.2 \
              libXrender.so.1 libXext.so.6 libXfixes.so.3 libdbus-1.so.3 \
              libfontconfig.so.1 libfreetype.so.6 libexpat.so.1; do
    resolved="$(ldconfig -p 2>/dev/null | awk -v n="$soname" '$1 == n {print $NF; exit}')"
    if [[ -n "$resolved" && -f "$resolved" ]]; then
        queue+=("$resolved")
    else
        echo "Notice: $soname not found on this build machine; not bundling it." >&2
    fi
done

seen=" "
qi=0
while [[ $qi -lt ${#queue[@]} ]]; do
    current="${queue[$qi]}"
    qi=$((qi + 1))
    # Seed libraries (dlopen'ed at runtime) are not dependencies of the
    # binary, so copy each seed itself before walking its dependencies.
    if [[ "$current" != "$binary" ]] && ! bundle_excluded "$current"; then
        copy_lib "$current"
    fi
    while IFS= read -r dep; do
        [[ -n "$dep" && -f "$dep" ]] || continue
        bundle_excluded "$dep" && continue
        case "$seen" in *" $(basename "$dep") "*) continue ;; esac
        seen+=" $(basename "$dep") "
        copy_lib "$dep"
        queue+=("$appdir/usr/lib/$(basename "$dep")")
    done < <(ldd "$current" 2>/dev/null | awk '{for (i=1;i<=NF;i++) if ($i ~ /^\//) print $i}')
done
echo "Bundled $bundled_count runtime libraries into the AppImage."

# Check the staged files, including transitive dependencies, before packing.
if find "$appdir/usr" \( -name 'libasound.so*' -o -name 'libasound_module_*.so*' -o -name 'libxkbcommon*.so*' -o -name 'libwayland-*.so*' \) -print -quit | grep -q .; then
    echo "error: AppImage must use the host ALSA, Wayland and xkbcommon libraries" >&2
    exit 1
fi

# 4. AppRun
cat > "$appdir/AppRun" << 'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "${0}")")"
export PATH="${HERE}/usr/bin:${PATH}"
export LD_LIBRARY_PATH="${HERE}/usr/lib:${HERE}/usr/lib64${LD_LIBRARY_PATH:+:${LD_LIBRARY_PATH}}"
export XDG_DATA_DIRS="${HERE}/usr/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
exec "${HERE}/usr/bin/shadowplayer" "$@"
EOF
chmod 755 "$appdir/AppRun"

# 5. Pack into AppImage if appimagetool is available
appimagetool_bin="${APPIMAGETOOL:-appimagetool}"
if command -v "$appimagetool_bin" >/dev/null 2>&1; then
    APPIMAGE_EXTRACT_AND_RUN=1 ARCH="$arch" "$appimagetool_bin" "$appdir" "$appimage"
    echo "Created $appimage"
    rm -rf "$appdir"
else
    echo "Notice: appimagetool not found in PATH."
    echo "AppDir prepared successfully at: $appdir"
    echo "To produce .AppImage, run: ARCH=$arch appimagetool $appdir $appimage"
fi

