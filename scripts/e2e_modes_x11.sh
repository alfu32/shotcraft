#!/bin/bash
# Tries every capture method and the delay on a private display. Run it the same way as
# e2e_x11.sh. Everything it writes stays in target/e2e.
set -u
ROOT=$(cd "$(dirname "$0")/.." && pwd)
BIN=${SHOTCRAFT_BIN:-$ROOT/target/debug/shotcraft}
OUT=$ROOT/target/e2e
mkdir -p "$OUT/home"
export HOME=$OUT/home

window() { xdotool search --name '^Shotcraft' 2>/dev/null | tail -1; }
wait_for_window() {
    for _ in $(seq 60); do
        [ -n "$(window)" ] && break
        sleep .1
    done
    sleep .8
    xdotool windowfocus "$(window)"
}
picture() {
    sleep .3
    scrot --overwrite "$OUT/$1.png"
}
finish() {
    pkill -f "^$BIN --capture"
    while [ -n "$(window)" ]; do sleep .1; done
}

xsetroot -solid '#2060a0'
timeout 100 xterm -title 'Yellow window' -geometry 50x12+120+90 -bg '#ffe040' -fg black -e 'sleep 99' &
sleep 1

"$BIN" --capture all &
wait_for_window
picture m1-all
finish

"$BIN" --capture window &
wait_for_window
xdotool mousemove 250 150
picture m2-window
xdotool click 1
sleep .8
picture m3-window-editor
finish

"$BIN" --capture freeform &
wait_for_window
xdotool mousemove 200 120 mousedown 1
for point in "500 100" "640 300" "420 260" "300 420" "150 300"; do
    # shellcheck disable=SC2086
    xdotool mousemove $point
    sleep .08
done
picture m4-freeform
xdotool mouseup 1
sleep .8
picture m5-freeform-editor
xdotool key ctrl+s
sleep 1.5
finish

# With a delay, the start window leaves at once and what opens meanwhile is in the picture.
"$BIN" &
wait_for_window
START=$(window)
eval "$(xdotool getwindowgeometry --shell "$START")"
xdotool key --window "$START" Tab
xdotool mousemove $((X + 185)) $((Y + 191))
picture m6-delay
xdotool click 1
picture m7-delay-chosen
xdotool mousemove $((X + 76)) $((Y + 106)) click 1
sleep .7
[ -z "$(window)" ] && echo "good: no Shotcraft window while waiting" || echo "WRONG: a window is still there"
timeout 20 xterm -title 'Late popup' -geometry 30x8+700+400 -bg '#ff60a0' -fg black -e 'sleep 19' &
sleep 1
[ -z "$(window)" ] && echo "good: still waiting" || echo "WRONG: the picture came too early"
wait_for_window
picture m8-late-popup
finish
