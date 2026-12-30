#!/bin/sh
# Written by `cimate init`; running it again rewrites this file.

# kitten reads the settings of Kitty too, but has no wallpaper.
read -r reader <"/proc/$PPID/comm"
[ "$reader" = kitten ] && exit

KITTY_LISTEN_ON="unix:${TMPDIR:-${TEMP:-${TMP:-/tmp}}}/cimate-$PPID" \
    COMMAND resume </dev/null >/dev/null 2>&1 &
