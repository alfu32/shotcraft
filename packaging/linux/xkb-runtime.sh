#!/bin/sh
# The X11 bridge uses private core-library structures. Never mix runtime pairs.
# Return success when the ordinary loader search would choose an incomplete or
# split pair. A subshell preserves the caller's IFS and globbing configuration.
shotcraft_needs_bundled_xkb() (
    shotcraft_core_dir=
    shotcraft_bridge_dir=
    IFS=:
    set -f
    for shotcraft_directory in $1; do
        [ -n "$shotcraft_directory" ] || continue
        if [ -z "$shotcraft_core_dir" ] && [ -f "$shotcraft_directory/libxkbcommon.so.0" ]; then
            shotcraft_core_dir=$shotcraft_directory
        fi
        if [ -z "$shotcraft_bridge_dir" ] && [ -f "$shotcraft_directory/libxkbcommon-x11.so.0" ]; then
            shotcraft_bridge_dir=$shotcraft_directory
        fi
    done
    [ -z "$shotcraft_core_dir" ] || [ "$shotcraft_core_dir" != "$shotcraft_bridge_dir" ]
)
