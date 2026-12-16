#!/usr/bin/env bash
# Package ShadowPlayer for Windows into portable zip and setup installer.
# Usage: scripts/package-windows.sh [binary-path] [target-triple] [output-dir]
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
binary="${1:-$here/target/release/shadowplayer.exe}"
target="${2:-x86_64-pc-windows-msvc}"
out_dir="${3:-$here/target/distrib}"

remote_binary="${REMOTE_BINARY:-$(dirname "$binary")/shadowplayer-remote.exe}"

# The version lives once, in [workspace.package] of the root manifest.
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$here/Cargo.toml" | head -1)"
if [[ -z "$version" ]]; then
    version="0.30.0"
fi

echo "Packaging Windows distribution for target $target..."
mkdir -p "$out_dir"

base_name="shadowplayer-${version}-${target}"
stage="$out_dir/$base_name"

rm -rf "$stage"
mkdir -p "$stage"

# 1. Install binaries
cp "$binary" "$stage/shadowplayer.exe"
if [[ -x "$remote_binary" ]]; then
    cp "$remote_binary" "$stage/shadowplayer-remote.exe"
fi
cp "$here/crates/app/assets/icon.ico" "$stage/"
cp "$here/README.md" "$stage/"
cp "$here/LICENSE" "$stage/"

# 2. Create portable zip
# Git Bash on a stock Windows runner has no `zip`, and 7-Zip is installed
# but not always on PATH. Fall back in order: zip, 7z on PATH, 7z at its
# default install location, then PowerShell `Compress-Archive`. Failing
# every one must fail the package step loudly — silently shipping no zip
# used to surface only as an empty-artifact upload error in CI.
# Each attempt runs in an `if` condition so a failing tool falls through
# to the next one instead of aborting the script under `set -e`.
zip_created=0
if command -v zip >/dev/null 2>&1 && (cd "$out_dir" && zip -r "${base_name}.zip" "$base_name"); then
    zip_created=1
elif command -v 7z >/dev/null 2>&1 && (cd "$out_dir" && 7z a "${base_name}.zip" "$base_name"); then
    zip_created=1
elif [[ -n "${PROGRAMFILES:-}" && -x "${PROGRAMFILES}/7-Zip/7z.exe" ]] \
    && (cd "$out_dir" && "${PROGRAMFILES}/7-Zip/7z.exe" a "${base_name}.zip" "$base_name"); then
    zip_created=1
elif command -v powershell >/dev/null 2>&1; then
    stage_win="$(cygpath -w "$out_dir/$base_name" 2>/dev/null || echo "$out_dir/$base_name")"
    zip_win="$(cygpath -w "$out_dir/${base_name}.zip" 2>/dev/null || echo "$out_dir/${base_name}.zip")"
    if powershell -NoProfile -Command "Compress-Archive -LiteralPath '$stage_win' -DestinationPath '$zip_win' -Force"; then
        zip_created=1
    fi
fi
rm -rf "$stage"
if [[ "$zip_created" -ne 1 || ! -f "$out_dir/${base_name}.zip" ]]; then
    echo "error: failed to create portable zip $out_dir/${base_name}.zip" >&2
    exit 1
fi
echo "Created $out_dir/${base_name}.zip"

# 3. Compile Inno Setup installer if iscc is available.
#
# The script lives in `scripts/`, so the `.iss` resolves relative `Source:`
# paths against that directory. A cross-target build puts the binary under
# `target/<triple>/release/`, which the script's default `target\release`
# does not match — pass the real path and the architecture instead of
# assuming the host layout.
if command -v iscc >/dev/null 2>&1; then
    case "$target" in
        aarch64*) arch="arm64" ;;
        *) arch="x86_64" ;;
    esac
    arm64=0
    if [[ "$arch" == "arm64" ]]; then
        arm64=1
    fi

    # Native Windows executables (ISCC.exe) do not understand Git Bash
    # POSIX paths (`/c/...`): every path handed to iscc — the .iss file
    # itself included — must be a Windows path. Passing the POSIX script
    # path made the compiler exit 1 with "file not found" on CI runners,
    # which failed the whole packaging step (and lost the portable zip
    # with it). Convert everything through cygpath when available.
    to_windows_path() {
        if command -v cygpath >/dev/null 2>&1; then
            cygpath -w "$1"
        else
            echo "$1"
        fi
    }
    iscc_binary="$(to_windows_path "$binary")"
    iscc_script="$(to_windows_path "$here/scripts/shadowplayer.iss")"

    echo "Compiling Inno Setup installer for $arch..."
    if MSYS_NO_PATHCONV=1 iscc "/DMyAppVersion=$version" "/DMyAppArch=$arch" \
        "/DMyAppArm64=$arm64" "/DMyAppBinary=$iscc_binary" \
        "/DMyAppRemote=$(to_windows_path "$remote_binary")" \
        "$iscc_script"; then
        echo "Installer generated successfully."
    else
        # The portable zip above is the primary Windows artefact; a
        # missing/failed optional installer must not discard it.
        echo "::warning::Inno Setup installer generation failed; shipping the portable zip only."
    fi
else
    echo "Notice: iscc (Inno Setup Compiler) not found in PATH; skipping installer generation."
fi

