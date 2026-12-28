#!/bin/sh
# The desktop entry passes -- before any user-selected files. Read paths as
# data, never as shell code. A package can disappear between launches.
set -eu
dir=${0%/*}
apps="$dir/../../applications"
try_player() {
    player=$1
    shift
    case "$player" in
        /*) ;;
        *) return ;;
    esac
    if [ -f "$player" ] && [ -x "$player" ]; then
        if [ "${1-}" = --prune ]; then exit 0; fi
        exec "$player" "$@"
    fi
}

resolve() {
    if [ -f "$dir/players" ]; then
        while IFS= read -r player <&3; do
            try_player "$player" "$@" 3<&-
        done 3< "$dir/players"
    fi
    # These can be installed after the last time the player ran.
    for player in "$HOME/.local/bin/shadowplayer" /usr/local/bin/shadowplayer /usr/bin/shadowplayer; do
        try_player "$player" "$@"
    done
}

resolve "$@"
# No player remains. An AppImage has no uninstall hook, so retire the
# managed entry on next use. Never remove a replacement desktop file.
(
    flock -x 9 || exit 1
    resolve --prune
    entry="$apps/shadowplayer.desktop"
    if grep -Fxq 'X-ShadowPlayer-Dispatcher=1' "$entry" && grep -Fxq 'X-ShadowPlayer-Managed=true' "$entry"; then
        rm -f -- "$entry"
        update-desktop-database "$apps" || true
    fi
) 9>>"$dir/registration.lock"
if [ "${1-}" = --prune ]; then exit 0; fi
exit 1

