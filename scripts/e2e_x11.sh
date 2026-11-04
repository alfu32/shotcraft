#!/bin/bash
# Uses the real app from capture to save on a private X display. Everything it
# writes stays in target/e2e, including the "home folder" the app saves into.
#
#   env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE -u DBUS_SESSION_BUS_ADDRESS \
#     xvfb-run -a -s "-screen 0 1280x800x24 -noreset" scripts/e2e_x11.sh
set -u
ROOT=$(cd "$(dirname "$0")/.." && pwd)
BIN=${SHOTCRAFT_BIN:-$ROOT/target/debug/shotcraft}
OUT=$ROOT/target/e2e
mkdir -p "$OUT/home"
export HOME=$OUT/home

step() {
    sleep 0.5
    scrot --overwrite "$OUT/$1.png"
}
drag() {
    xdotool mousemove "$1" "$2"
    sleep .2
    xdotool mousedown 1
    sleep .2
    xdotool mousemove $((($1 + $3) / 2)) $((($2 + $4) / 2))
    sleep .2
    xdotool mousemove "$3" "$4"
    sleep .2
    xdotool mouseup 1
    sleep .3
}
tool() {
    xdotool key "$1"
    sleep .2
}

xsetroot -solid '#2060a0'
timeout 90 xterm -geometry 50x12+120+90 -bg '#ffe040' -fg black -e 'sleep 80' &
sleep 1.5
timeout 80 "$BIN" >"$OUT/app.log" 2>&1 &
sleep 3
WID=$(xdotool search --name '^Shotcraft' | tail -1)
echo "window $WID: $(xdotool getwindowname "$WID")"
xdotool windowfocus "$WID"
xdotool mousemove 1000 300
step 1-overlay
drag 60 60 760 520
step 2-selected
xdotool mousemove 640 720
sleep .3
xdotool click 1
sleep 1
step 3-editor
echo "after the shutter: $(xdotool getwindowname "$WID")"

tool r
drag 300 250 600 450
tool a
drag 200 500 350 400
tool h
drag 300 200 800 200
tool p
drag 700 300 900 500
tool t
xdotool mousemove 400 600
sleep .2
xdotool click 1
sleep .4
xdotool type 'Hello'
sleep .4
xdotool key ctrl+Return
sleep .4
tool n
xdotool mousemove 800 550
sleep .2
xdotool click 1
sleep .4
xdotool type 'Sticky'
sleep .4
xdotool key ctrl+Return
sleep .4
tool b
drag 150 150 280 240
step 4-marks

tool e
drag 690 290 910 510
step 5-erased
xdotool key ctrl+z
sleep .4
step 6-undone

tool c
sleep .3
step 7-crop
drag 150 110 1000 650
xdotool key Return
sleep .6
step 8-cropped
xdotool key ctrl+s
sleep 1
step 9-saved
echo "after saving: $(xdotool getwindowname "$WID")"
find "$HOME" -type f -name 'Screenshot*' -printf 'saved: %f %s bytes\n'
pgrep -f "$BIN" >/dev/null && echo "the app is still running: good"
