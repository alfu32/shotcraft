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
HOME_WINDOW=$(xdotool search --name '^Shotcraft' | tail -1)
echo "start window $HOME_WINDOW: $(xdotool getwindowname "$HOME_WINDOW")"
HOME_PROCESS=$(xdotool getwindowpid "$HOME_WINDOW")
step 0-home
eval "$(xdotool getwindowgeometry --shell "$HOME_WINDOW")"
# The Rectangle button, fourth of five.
xdotool mousemove $((X + 442)) $((Y + 106))
sleep .3
xdotool click 1
sleep .6
# The next window can get the same number, so the process tells them apart.
NOW=$(xdotool search --name '^Shotcraft' | tail -1)
[ -n "$NOW" ] && [ "$(xdotool getwindowpid "$NOW")" = "$HOME_PROCESS" ] && echo "WRONG: the start window is still there"
sleep 2.5
WID=$(xdotool search --name '^Shotcraft' | tail -1)
echo "capture window $WID: $(xdotool getwindowname "$WID")"
xdotool windowfocus "$WID"
xdotool mousemove 1000 300
step 1-overlay
drag 60 60 760 520
sleep 1
step 3-editor
echo "after drawing the rectangle: $(xdotool getwindowname "$WID")"

tool r
drag 300 340 600 540
tool a
drag 320 590 350 490
tool h
drag 300 290 800 290
tool p
drag 700 390 900 590
tool t
xdotool mousemove 400 660
sleep .2
xdotool click 1
sleep .4
xdotool type 'Hello'
sleep .4
xdotool key ctrl+Return
sleep .4
tool n
xdotool mousemove 800 610
sleep .2
xdotool click 1
sleep .4
xdotool type 'Sticky'
sleep .4
xdotool key ctrl+Return
sleep .4
tool b
drag 300 560 420 680
step 4-marks

tool e
drag 690 380 910 600
step 5-erased
xdotool key ctrl+z
sleep .4
step 6-undone

tool c
sleep .3
step 7-crop
drag 291 243 800 600
xdotool key Return
sleep .6
step 8-cropped
xdotool key ctrl+s
sleep 1
step 9-saved
echo "after saving: $(xdotool getwindowname "$WID")"
find "$HOME" -type f -name 'Screenshot*' -printf 'saved: %f %s bytes\n'
pgrep -f "^$BIN --capture rectangle" >/dev/null && echo "the app is still running: good"
