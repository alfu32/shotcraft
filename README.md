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

On GNOME with Wayland the desktop usually refuses to hand over a picture silently, so
Shotcraft opens GNOME's own screenshot screen instead and takes your picture straight
into the editor.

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
