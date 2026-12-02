# glint

Fast screenshots for KDE Plasma Wayland, straight through KWin's `ScreenShot2` interface:
no xdg-desktop-portal, no Qt, no virtual-desktop stitch.

[![crates.io](https://img.shields.io/crates/v/glint-shot?style=flat-square&label=crates.io)](https://crates.io/crates/glint-shot)
[![AUR](https://img.shields.io/aur/version/glint-shot?style=flat-square&label=AUR)](https://aur.archlinux.org/packages/glint-shot)
[![release](https://img.shields.io/github/v/release/guitaripod/glint?style=flat-square&label=release)](https://github.com/guitaripod/glint/releases)
[![license](https://img.shields.io/badge/license-GPL--3.0--or--later-3ddc97?style=flat-square)](#license)
[![platform](https://img.shields.io/badge/platform-Plasma%206%20%C2%B7%20Wayland-1d99f3?style=flat-square)](#requirements)

![the glint editor: a crop with an arrow, a blurred heading, a text note and a numbered marker, the toolbar below](https://raw.githubusercontent.com/guitaripod/glint/master/docs/images/editor.png)

## Numbers

| | glint | Spectacle 6.8.3 |
| --- | --- | --- |
| region drag → saved | **83 ms** | ~3400 ms |
| one 4K display, saved | **68 ms** | 381 ms |
| whole workspace, saved | **199 ms** | 3442 ms |

Median of 9–13 runs on Plasma 6.8.3 with four displays (3840×2160, 1920×1200, a
2160×3840 portrait, and a 4K TV at 200 % scale).

![bar chart: glint 83 ms versus Spectacle 3400 ms for a region capture, 68 versus 381 for one 4K display](https://raw.githubusercontent.com/guitaripod/glint/master/docs/images/latency.png)

## Editing

The selection opens in place — the frozen screen, dimmed outside your crop, with a
floating toolbar next to it. The crop is resizable from any edge or corner.

![the toolbar: arrow, rectangle, ellipse, pen, highlighter, text, marker, blur, mosaic, eight colours, width, fill, undo, redo, copy, save, discard, with the blur tool hovered and named](https://raw.githubusercontent.com/guitaripod/glint/master/docs/images/toolbar.png)

| | tool | key | | tool | key |
| --- | --- | --- | --- | --- | --- |
| → | arrow | `A` | T | text | `T` |
| ▭ | rectangle | `R` | ① | numbered marker | `N` |
| ◯ | ellipse | `E` | ◉ | gaussian blur | `B` |
| ✎ | pen | `P` | ▦ | mosaic | `M` |
| ▬ | highlighter | `H` | | | |

Eight colours, filled shapes `F`, `Ctrl+Z` / `Ctrl+Shift+Z` undo and redo. `[` and `]`
step the active tool's size, and the bar shows the value: stroke thickness for the
drawing tools, blur strength from 4 to 50 px, mosaic block from 6 to 28 px. Each tool
remembers its own level, disabled buttons dim, and hovering names the tool with its
current value. `Ctrl+C` copies, `Ctrl+S` saves, `Enter` does both, `Esc` or a right
click throws the capture away. Hover a button and it lifts, then names itself with its
shortcut.

Blur is a separable Gaussian (three box passes) computed once at native resolution
and cached as a patch, so painting stays a blit; the mosaic samples the frozen frame,
so nothing under it survives in the file. Annotations are stored in image pixels:
a crop from a 200 %-scale output exports at 4K with strokes to match.

## Install

```
yay -S glint-shot                 # AUR
cargo install glint-shot          # crates.io, installs the glint binary
```

Prebuilt tarball from the [releases](https://github.com/guitaripod/glint/releases):
`install.sh` puts `glint` and its desktop entry in `~/.local`. From source:
`scripts/install.sh`.

Then bind a key: System Settings → Shortcuts → Add → Command/URL → `glint`.

## Usage

```
glint                 select a region, then edit it
glint screen          the monitor under the cursor
glint window          the active window
glint full            every display
glint area x,y,w,h    an explicit rectangle
```

```
-o, --out <path>      write here instead of ~/Pictures/Screenshots
    --print           PNG to stdout, nothing else
    --no-copy         leave the clipboard alone
    --no-save         write no file
    --no-notify       no notification
-c, --cursor          include the mouse cursor
-v, --verbose         print timings
```

## Why it is fast

- **No portal.** xdg-desktop-portal-kde re-encodes the frame to a temporary PNG
  before answering; that alone is ~400 ms for 4K.
- **No stitch.** Spectacle's region mode captures every output at `ceil(max scale)`
  and composes one 15840×7994 RGBA canvas (506 MB) before you may drag. glint
  captures one output and crops.
- **No toolkit tax.** GSK's Vulkan renderer costs 100–150 ms on first frame; glint
  pins the cairo renderer (2 ms) and overlaps the capture with GTK init.

Design notes, budgets and the measured component breakdown: [docs/design.md](docs/design.md).

## Requirements

KDE Plasma 6 with KWin on Wayland, GTK4, `wl-clipboard`, `libnotify`. X11 and wlroots
compositors are not supported.

## License

GPL-3.0-or-later.
