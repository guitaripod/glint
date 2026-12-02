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
| one 4K output, saved to disk (whole process) | **58–64 ms** | 381 ms |
| whole workspace, 7920×3997 (whole process) | **187–198 ms** | 3442 ms |
| 500×350 rectangle | **17 ms** | — |
| region after the mouse release | **< 5 ms** | — |
| selection overlay on screen (4 outputs) | **~170 ms** | ~3400 ms before the overlay appears |
| clipboard through `xdg-desktop-portal` | not used | ~400 ms of PNG re-encode |

The capture is `org.kde.KWin.ScreenShot2.CaptureArea` / `CaptureScreen`: KWin
renders exactly the requested rectangle into a pipe. KWin reports ~30 ms for that;
everything else in the budget is our PNG encode and clipboard handover.

## Why it is fast

1. **No portal.** `xdg-desktop-portal-kde` writes a temporary PNG at Qt's default
   compression before answering — that alone is ~400 ms for a 4K frame.
2. **No stitch.** Tools that capture "the desktop" compose all outputs into one
   surface at `ceil(max scale)`. With one 200 %-scale display that is 15840×7994
   RGBA, 506 MB. glint asks for one rectangle, or one output, and nothing else.
3. **No toolkit tax.** Spectacle is Qt + KF6 and spends most of its cold start in
   the dynamic loader; glint is a single Rust binary with GTK4 for the overlay only.
4. **The overlay stays up during the capture.** `hide-caller-windows` makes KWin
   render a second pass without any window of the calling process, so there is no
   hide/show flash, no freeze of the desktop, and the dim you selected through is
   provably absent from the output (verified: RMSE 0 against the same rectangle
   captured without an overlay).

## Design

See [docs/design.md](docs/design.md) for the full argument, the KWin interface
details, the latency budget and the roadmap.

Coordinate rule: the overlay works in global logical pixels, the capture is
`CaptureScreen` + crop on a scaled output (exact device pixels) and `CaptureArea`
elsewhere (already 1:1). `CaptureArea` with `native-resolution` is deliberately
never used on a mixed-scale desktop, because KWin multiplies the area by the
maximum scale of the whole session, which would blur a 100 % output by 2×.

## Install

```sh
~/Dev/rust/glint/scripts/install.sh
```

Installs `~/.local/bin/glint` and `~/.local/share/applications/glint.desktop`
(the desktop entry declares `X-KDE-DBUS-Restricted-Interfaces=org.kde.KWin.ScreenShot2`,
which older KWin releases require before they will answer).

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

In the overlay: drag to select, `Esc` or right click cancels, `Enter` accepts the
current selection.

## Requirements

KDE Plasma 6 with KWin on Wayland, GTK4 (runtime), `wl-copy` from wl-clipboard,
`notify-send` for the confirmation. X11 and wlroots compositors are not supported;
`CaptureArea` and the `hide-caller-windows` semantics are KWin's.

## Tests

```sh
cargo test
scripts/e2e.sh          # drives a scripted rectangle through the real overlay
```

## Licence

GPL-3.0-or-later.
