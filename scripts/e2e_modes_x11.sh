#!/bin/bash
# Tries the capture screen's Screen and Window modes and the pointer option on a private
# display. Run it the same way as e2e_x11.sh. Everything it writes stays in target/e2e.
set -u
ROOT=$(cd "$(dirname "$0")/.." && pwd)
BIN=${SHOTCRAFT_BIN:-$ROOT/target/debug/shotcraft}
OUT=$ROOT/target/e2e
mkdir -p "$OUT/home"
export HOME=$OUT/home

xsetroot -solid '#2060a0'
timeout 60 xterm -title 'Yellow window' -geometry 50x12+120+90 -bg '#ffe040' -fg black -e 'sleep 55' &
sleep 1.5
timeout 50 "$BIN" >"$OUT/modes.log" 2>&1 &
sleep 3
WID=$(xdotool search --name '^Shotcraft' | tail -1)
xdotool windowfocus "$WID"
xdotool mousemove 900 200
sleep .4

xdotool key c
sleep .6
scrot --overwrite "$OUT/m1-screen.png"
xdotool key w
sleep .4
xdotool mousemove 250 150
sleep .6
scrot --overwrite "$OUT/m2-window.png"
xdotool click 1
sleep .3
xdotool key p
sleep .4
scrot --overwrite "$OUT/m3-pointer.png"
xdotool key Return
sleep 1
scrot --overwrite "$OUT/m4-editor.png"
echo "after the shutter: $(xdotool getwindowname "$WID")"
xdotool key t
sleep .2
xdotool mousemove 640 400
sleep .2
xdotool click 1
sleep .4
xdotool type 'Hi'
sleep .4
xdotool key ctrl+Return
sleep .4
xdotool key o
sleep .4
scrot --overwrite "$OUT/m5-enter.png"
