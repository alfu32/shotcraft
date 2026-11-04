# Shotcraft

Take a screenshot, then crop it, draw on it and add notes.

Starting Shotcraft freezes your desktop and shows a capture screen modelled on
GNOME's: choose **Selection**, **Screen** or **Window**, then press the round
button. The picture opens in an editor with tools in the spirit of the Windows
snipping tool:

| Tool | Key | What it does |
| --- | --- | --- |
| Select | V | Click a mark to move, resize, recolour or delete it |
| Crop | C | Change or undo the crop at any time |
| Pen, Highlighter | P, H | Draw freely |
| Eraser | E | Touch a mark to remove it |
| Arrow, Line, Rectangle, Ellipse | A, L, R, O | Hold Shift for straight lines, squares and circles |
| Text, Sticky note | T, N | Words on the picture |
| Hide | B | Replaces an area with flat blocks |

The Notes panel holds longer notes. They are saved in a text file beside the picture.

"New screenshot" opens the next picture in a new window. The window you were in stays open
with its picture, minimized, so you can go back to it.

On GNOME with Wayland, the first capture asks whether Shotcraft may take screenshots, and
GNOME remembers your answer. The desktop doesn't share its list of windows there, so the
Window mode can't pick one; use Selection to draw around it. If you answered no, this
clears the answer so that you're asked again (the last value is empty for Shotcraft started
from a terminal; a Snap or an installed package may use another name):

```sh
gdbus call --session --dest org.freedesktop.impl.portal.PermissionStore \
  --object-path /org/freedesktop/impl/portal/PermissionStore \
  --method org.freedesktop.impl.portal.PermissionStore.DeletePermission \
  screenshot screenshot ''
```

Other keys: Ctrl+Z, Ctrl+Y, Ctrl+C, Ctrl+S, Ctrl+Shift+S, Ctrl+N, Ctrl+O, Ctrl+0, Ctrl+1.

## Graphics

On Linux, Shotcraft draws with OpenGL on the default graphics chip. On Windows and macOS it
uses wgpu and prefers the low-power chip. If the window shows damaged text or dots, set
`SHOTCRAFT_RENDERER` to `glow` or `wgpu` to try the other way of drawing. Shotcraft then
prints which chip it uses. `WGPU_POWER_PREF=high` asks wgpu for the faster chip.

## Build

```sh
cargo build --release
```

`shotcraft --help` lists the command-line options.

## Tests

```sh
cargo test
dbus-run-session -- cargo test portal -- --ignored
python3 -m unittest discover -s scripts/release -p 'test_*.py'
```

`scripts/e2e_x11.sh` uses the real app from capture to save on a private display. Its
header shows how to run it. Clear `WAYLAND_DISPLAY` first: otherwise the app opens on
the real desktop, however private the virtual display is.

## Release

See [packaging/README.md](packaging/README.md).
