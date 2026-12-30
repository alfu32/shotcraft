#!/bin/bash
# Takes the store screenshots in packaging/screenshots at 1920x1080.
#
#   scripts/screenshots/take.sh [SHOTCRAFT_BINARY]
#
# Everything happens on a private virtual display showing a made-up desktop, so nothing
# of the real screen ends up in the pictures. Needs Xvfb, xdotool, scrot, ImageMagick and
# Python with Pillow. The clicks use fixed positions: check the pictures after a change
# to the toolbars.
set -e
HERE=$(cd "$(dirname "$0")" && pwd)
APP=$(cd "$HERE/../.." && pwd)
BIN=$(realpath "${1:-$APP/target/release/shotcraft}")
OUT=$APP/packaging/screenshots
WORK=$(mktemp -d)
SCREEN=:57
export DISPLAY=$SCREEN XDG_SESSION_TYPE=x11
unset WAYLAND_DISPLAY WAYLAND_SOCKET
mkdir -p "$OUT"

drag() {
    xdotool mousemove $1 $2; sleep 0.2; xdotool mousedown 1; sleep 0.15
    xdotool mousemove $(( ($1+$3)/2 )) $(( ($2+$4)/2 )); sleep 0.15
    xdotool mousemove $3 $4; sleep 0.15; xdotool mouseup 1; sleep 0.3
}
app_window() {
    for i in $(seq 1 60); do
        w=$(xdotool search --name '^Shotcraft' 2>/dev/null | head -1)
        [ -n "$w" ] && { echo $w; return; }
        sleep 0.5
    done
    echo "Shotcraft's window never appeared; see $WORK/app.log" >&2; exit 1
}
# There is no window manager to make windows fullscreen, so size them by hand.
fill_screen() {
    xdotool windowmove $1 0 0 windowsize $1 1920 1080; sleep 1.5
}
stop_apps() { pkill -f "^$BIN" || true; sleep 1; }
finish() {
    stop_apps
    [ -n "$DESKTOP" ] && kill $DESKTOP 2>/dev/null || true
    [ -n "$XVFB" ] && kill $XVFB 2>/dev/null || true
}
trap finish EXIT

Xvfb $SCREEN -screen 0 1920x1080x24 -nolisten tcp >"$WORK/xvfb.log" 2>&1 &
XVFB=$!
sleep 1
python3 "$HERE/scene.py" "$WORK/scene.png"
display -geometry 1920x1080+0+0 -borderwidth 0 -immutable -title desktop "$WORK/scene.png" &
DESKTOP=$!
# The pointer starts in the middle, where the start window opens.
xdotool mousemove 1900 1000
sleep 2

# 1. The start window
($BIN >>"$WORK/app.log" 2>&1 &)
w=$(app_window); sleep 2
xdotool windowmove $w 640 380; sleep 0.5
# Hover Rectangle for its highlight, but take the picture before its tooltip opens.
scrot -o "$WORK/plain.png"
for try in 1 2 3 4 5 6; do
    xdotool mousemove 1081 485; sleep 0.15
    scrot -o "$OUT/01-start.png"
    changed=$(compare -metric AE -extract 260x40+1010+555 "$WORK/plain.png" "$OUT/01-start.png" null: 2>&1 || true)
    [ "${changed%% *}" = 0 ] && break
    xdotool mousemove 1900 1000; sleep 1.5
done

# 2. Dragging a rectangle
xdotool mousemove 1081 485 click 1; sleep 3
w=$(app_window); fill_screen $w
xdotool mousemove 1085 285; sleep 0.3; xdotool mousedown 1
for p in "1200 400" "1400 560" "1600 700" "1790 815" "1800 822"; do xdotool mousemove $p; sleep 0.25; done
sleep 1; scrot -p -o "$OUT/02-rectangle.png"
xdotool mouseup 1; sleep 4

# 3. The editor with marks and notes
w=$(app_window); fill_screen $w
xdotool mousemove 1864 1064 click 1; sleep 0.6; xdotool click 1; sleep 0.6
xdotool mousemove 398 110 click 1; sleep 0.3; drag 1360 318 1484 728
xdotool mousemove 272 110 click 1; sleep 0.3; drag 1050 300 1345 375
xdotool mousemove 457 110 click 1; sleep 0.3; xdotool mousemove 722 278 click 1; sleep 0.5
xdotool type --delay 60 'Best month yet!'; sleep 0.8; xdotool key ctrl+Return; sleep 0.5
xdotool mousemove 171 110 click 1; sleep 0.2; xdotool mousemove 87 153 click 1; sleep 0.2; drag 436 921 1330 921
xdotool mousemove 542 110 click 1; sleep 0.2; drag 966 952 1075 1000
xdotool mousemove 500 110 click 1; sleep 0.3; xdotool mousemove 87 153 click 1; sleep 0.3; drag 505 335 935 475; sleep 0.6
xdotool type --delay 60 'Send to Sam by Friday'; sleep 0.8; xdotool key ctrl+Return; sleep 0.5
xdotool mousemove 1765 62 click 1; sleep 0.6
xdotool mousemove 1780 400 click 1; sleep 0.4
xdotool type --delay 25 'Numbers from the shop export.'; xdotool key Return
xdotool type --delay 25 'Ask Sam why August shop visits are hidden in the public version.'
xdotool mousemove 1100 1062; sleep 1.2
scrot -o "$OUT/03-editor.png"
stop_apps

# 4. Drawing a freeform outline
($BIN --capture freeform >>"$WORK/app.log" 2>&1 &)
sleep 3; w=$(app_window); fill_screen $w
python3 - <<'EOF' > "$WORK/lasso.txt"
import math
cx, cy, rx, ry = 560, 430, 360, 230
for i in range(0, 150):
    a = math.radians(200 + i * 2.2)
    wobble = 1 + 0.05 * math.sin(math.radians(i * 2.2) * 3) + 0.02 * math.sin(math.radians(i * 2.2) * 7)
    print(int(cx + rx * wobble * math.cos(a)), int(cy + ry * wobble * math.sin(a)))
EOF
read x y < "$WORK/lasso.txt"
xdotool mousemove $x $y; sleep 0.3; xdotool mousedown 1
while read x y; do xdotool mousemove $x $y; sleep 0.02; done < "$WORK/lasso.txt"
sleep 1; scrot -p -o "$OUT/04-freeform.png"
xdotool mouseup 1; sleep 2
stop_apps
file "$OUT"/*.png
