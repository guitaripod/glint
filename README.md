# glint

Fast screenshots for KDE Plasma Wayland, straight through KWin's `ScreenShot2`
interface. No portal, no Qt, no virtual-desktop stitch.

```
glint                 select a region, copy and save it
glint screen          the monitor under the cursor
glint window          the active window
glint full            every monitor, one image
glint area x,y,w,h    an explicit rectangle in the global layout
```

## Measured on this machine

Plasma 6.8.3, KWin 6.8.3, four outputs (3840×2160 + 1920×1200 + 2160×3840 portrait
+ 3840×2160 at 200 % scale), release build:

| what | glint | Spectacle 6.8.3 |
| --- | --- | --- |
| region: overlay on screen → selection → saved | **83 ms** | ~3400 ms |
| region: overlay visible | **~50 ms** (dim fully drawn by ~80 ms) | ~3400 ms |
| one 4K output, saved to disk (whole process) | **68 ms** | 381 ms |
| whole workspace, 7920×3997 (whole process) | **199 ms** | 3442 ms |
| 500×350 rectangle | **17 ms** | — |
| clipboard through `xdg-desktop-portal` | not used | ~400 ms of PNG re-encode |

The capture is `org.kde.KWin.ScreenShot2.CaptureArea` / `CaptureScreen`: KWin
renders exactly the requested rectangle into a pipe. KWin reports ~30 ms for that;
everything else in the budget is our PNG encode and clipboard handover.

## Why it is fast

1. **No portal.** `xdg-desktop-portal-kde` writes a temporary PNG at Qt's default
   compression before answering — that alone is ~400 ms for a 4K frame.
2. **No stitch.** Tools that capture "the desktop" compose all outputs into one
   surface at `ceil(max scale)`. With one 200 %-scale display that is 15840×7994
   RGBA, 506 MB. glint asks for one output, and one rectangle, and nothing else.
3. **No toolkit tax.** Spectacle is Qt + KF6 and spends most of its cold start in
   the dynamic loader. glint starts in 5 ms, and the two things that dominated its
   own start-up are gone: GSK's Vulkan renderer costs 100–150 ms on first frame
   (glint pins `GSK_RENDERER=cairo`, which needs 2 ms and paints a frame in 105 µs),
   and window mapping is overlapped with the capture by doing the capture on a
   worker thread.
4. **The selection is a frozen frame, not a live window.** The overlay shows the
   output KWin already captured, so the screenshot is exactly what you selected,
   there is no round trip after the mouse release, and no translucent-window
   compositing (which is also why the cairo renderer is usable at all).

## Design

See [docs/design.md](docs/design.md) for the full argument, the KWin interface
details, the latency budget and the roadmap.

Coordinate rule: the overlay works in global logical pixels, the capture is
`CaptureScreen` + crop on a scaled output (exact device pixels) and `CaptureArea`
elsewhere (already 1:1). `CaptureArea` with `native-resolution` is deliberately
never used on a mixed-scale desktop, because KWin multiplies the area by the
maximum scale of the whole session, which would blur a 100 % output by 2×.

## Install

Arch (AUR):

```
yay -S glint-shot
```

Any distribution, from crates.io (`cargo install glint-shot` installs the `glint`
binary):

```
cargo install glint-shot
```

Prebuilt binary from the [releases](https://github.com/guitaripod/glint/releases):
the tarball holds `glint`, `glint.desktop.in` and `install.sh`, which installs both
into `~/.local` (`PREFIX=/usr sudo ./install.sh` for a system install).

From source:

```sh
scripts/install.sh
```

The desktop entry declares `X-KDE-DBUS-Restricted-Interfaces=org.kde.KWin.ScreenShot2`,
which older KWin releases require before they will answer.

Then bind a key: System Settings → Shortcuts → Add → Command/URL → `glint`, and
clear the stock Spectacle rectangle action if you want glint to own the key.

## Options

```
-o, --out <path>      write the image here instead of ~/Pictures/Screenshots
    --print           write the PNG to stdout and nothing else
    --no-copy         do not touch the clipboard
    --no-save         do not write a file
    --no-notify       do not show a notification
-c, --cursor          include the mouse cursor
-v, --verbose         print capture and encode timings
```

In the overlay: drag to select, `Esc` or right click cancels. The overlay covers the
output under the cursor; `glint full` is the one that spans every display.

## Editing

The selection opens an editor with the crop at full resolution and a toolbar:

| | tool | key |
| --- | --- | --- |
| → | arrow | `A` |
| ▭ | rectangle | `R` |
| ◯ | ellipse | `E` |
| ✎ | pen | `P` |
| ▬ | highlighter | `H` |
| T | text | `T` |
| ① | numbered marker | `N` |
| ▦ | mosaic | `M` |

Colours are the six swatches, stroke width is `[` and `]`, `Ctrl+Z` and `Ctrl+Shift+Z`
undo and redo. `Enter` or the green tick
finishes and delivers; `Esc`, the red cross or a right click throws the capture away.
Text is typed in place, `Enter` commits it and `Esc` drops it.

Annotations live in image pixels, not screen pixels, so a selection on a 200 %-scale
output exports at 4K with annotation strokes to match. The mosaic samples the frozen
frame, so nothing under it is recoverable from the file.

## Requirements

KDE Plasma 6 with KWin on Wayland, GTK4 (runtime), `wl-copy` from wl-clipboard,
`notify-send` for the confirmation. X11 and wlroots compositors are not supported;
`org.kde.KWin.ScreenShot2` is KWin's.

## Tests

```sh
cargo test
scripts/e2e.sh          # drives a scripted rectangle through the real overlay
```

## Licence

GPL-3.0-or-later.
