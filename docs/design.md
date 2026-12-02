# glint — design

A screenshot tool for KDE Plasma Wayland that measures in tens of milliseconds where
Spectacle measures in seconds.

## The measurements that define the problem

All numbers taken on this machine (Plasma 6.8.3, 4 outputs, DP-3 at 200 % scale):

| path | wall time |
| --- | --- |
| `spectacle -bnm -o` (one output, no stitch) | 381 ms |
| `spectacle -bnm -c` (one output, clipboard) | 682 ms |
| `spectacle -bnf -o` (all outputs, native) | 3442 ms |
| `spectacle -bnf --scaled -o` (all outputs, one scale) | 1047 ms |
| KWin's own `ScreenShot2.CaptureArea`, as reported by the KDE thread | ~30 ms |
| xdg-desktop-portal-kde overhead after KWin replies (PNG re-encode) | ~400 ms |
| glint, region → clipboard + file | see README |

Three independent costs stack in every existing tool:

1. **The portal.** `org.freedesktop.portal.Screenshot` adds a round trip through
   xdg-desktop-portal-kde, which writes the frame to a temporary PNG at Qt's default
   compression before returning a file URI. The KDE bug thread measured 30 ms of KWin
   and ~400 ms of portal, of which the PNG encode is the bulk.
2. **The stitch.** Anything that captures "the desktop" composes every output into one
   surface at `ceil(max scale)` — with one 200 % screen present that is a 15840×7994
   RGBA canvas, 506 MB. Spectacle's region mode hits this too, because
   `RectangularRegion` maps to `PerScreenImageNative`: every screen is captured and
   stitched before you are allowed to drag.
3. **The toolkit.** Spectacle is Qt + KF6; `sysprof` traces in KDE bug 442876 show most
   of its cold start inside `_dl_relocate_object`. The binary takes 94 ms to print
   `--version` here before it has touched the compositor.

## What the compositor actually offers

KWin exposes `org.kde.KWin.ScreenShot2` with a file-descriptor API:

```
CaptureArea(x, y, width, height, options a{sv}, pipe h) → results a{sv}
CaptureScreen(name, options, pipe)
CaptureActiveScreen(options, pipe)
CaptureActiveWindow(options, pipe)
CaptureWorkspace(options, pipe)
```

The reply carries `width`, `height`, `stride`, `format`, `scale` and is sent *before*
the pixels, so the caller can size its buffer and read the pipe to EOF. Options:

- `include-cursor` (b)
- `native-resolution` (b) — **multiplies the area by the maximum scale over all
  outputs**, not by the scale of the output under the area; this is the same trap that
  blows up Spectacle.
- `hide-caller-windows` (b, interface version ≥ 5, default true) — KWin renders a
  fresh scene with every window of the calling PID filtered out
  (`ScreenShotManager::takeScreenShot(area, flags, pidToHide)`), so the tool's own
  overlay can stay on screen during the capture. No hide/show flash, no freeze.

That last option is the key to the interaction model: the selection overlay never has
to be anything but a translucent dim layer over the live desktop, because the pixels
are captured by a second render pass that does not contain the overlay.

## Design

```
keybind → glint
  ├─ GTK4 fullscreen overlay per monitor (translucent ARGB, ~40 ms to map)
  │    drag → selection rect in global logical coords
  │    Esc cancels, release accepts
  └─ capture while the overlay is still up (hide-caller-windows)
       ├─ selection on a scaled output → CaptureScreen(name, native) then crop by s
       └─ selection on a 100 % output  → CaptureArea(logical), already 1:1
     → PNG (fast compression) → wl-copy → ~/Pictures/Screenshots → notification
```

Why capture after the drag instead of freezing the desktop first: the frozen-desktop
model is what forces the 506 MB canvas. KWin can render an exact rectangle on demand,
so the work is proportional to the selection instead of to the workspace.

Why `CaptureScreen` + crop for a single-output selection: `CaptureArea` with
`native-resolution` upscales a 100 %-scale area to the maximum scale of the session, so
a crop of DP-1 comes back 2× blurred on this rig. `CaptureScreen` renders at that
output's own scale and is exact; the extra bytes are a 33 MB readback, a few ms.

Why a GUI toolkit at all: the overlay needs pointer grab, text, HiDPI and a translucent
surface. GTK4 gives all four in ~80 lines. GTK4 costs ~50 ms of startup; the win over
Spectacle is not there, it is in never stitching.

## Latency budget

Measured, whole process, on this machine:

| stage | measured |
| --- | --- |
| process start → first overlay frame (4 outputs) | 158–180 ms |
| `CaptureScreen` 4K native + read | 35–42 ms |
| `CaptureArea` of a 500×350 rectangle | 0–3 ms |
| `CaptureWorkspace`, 7920×3997 logical | 156 ms |
| PNG encode, 4K | 5 ms |
| PNG encode, workspace | 25 ms |
| region capture after the mouse release | under 5 ms |
| one 4K output, saved, whole process | 58–64 ms |
| whole workspace, saved, whole process | 187–198 ms |

Startup is the largest remaining number, and it is GTK4 rather than KWin: the
overlay takes ~170 ms to appear where the capture itself takes 0–42 ms. A resident
mode (`glint serve`, pre-mapped hidden windows re-armed per keypress) is the obvious
next step and would take the region path to the capture cost alone.

## Design decisions worth stating

- **The clipboard needs a live owner on Wayland.** The compositor asks the owner for
  bytes at paste time; a tool that sets the clipboard and exits stores nothing. glint
  pipes the PNG to `wl-copy`, which forks a holder. This is the same route kshot and
  satty take.
- **Logical coordinates everywhere in the UI, device pixels only at the capture.** GDK
  and KWin agree on the global logical layout; `scale` is applied once, at crop time.
- **No toolbar before the capture.** Spectacle's mode selector and KWin's own region UI
  both cost a decision before the drag. Region is the default and the keybind; other
  modes are subcommands.
- **Selections are per-output in this version.** Each output gets its own overlay
  surface and the drag is clamped to it, so a selection cannot straddle two monitors
  yet; `glint full` covers the whole workspace in one image. Cross-output selection
  is on the roadmap, and it will be stitched by us at per-output scale rather than by
  KWin at the maximum scale.

## Prior art

| tool | what it gets right | why it is not this |
| --- | --- | --- |
| satty (Rust, GTK4, MPL-2.0) | annotation model, keybind-first editing | does not capture; wlroots-only; needs grim + slurp |
| kshot (C++/Qt, MIT) | direct `ScreenShot2`, no portal | captures the workspace then crops; Qt cold start; young editor |
| Spectacle | complete feature set, KDE integration | pays portal, stitch and Qt load on every invocation |
| HyprCapture (C++ plugin) | fusion region/window, recording, pins | Hyprland-only, compositor-pinned |
| cosmic-screenshot | clean portal client in Rust | portal latency, COSMIC-specific capture helpers |

## Roadmap

1. Region capture, copy, save, notify (this commit).
2. Inline annotation on the captured frame: arrow, rect, ellipse, pen, highlighter,
   text, numbered marker, mosaic. Same overlay window, shrunk to the selection.
3. Selection across outputs, stitched per output at its own scale.
4. Window snap while dragging (`org.kde.KWin /KWin queryWindowInfo`).
5. Pixel magnifier and colour readout, sampled through 64×64 `CaptureArea` probes.
6. Pins (always-on-top captured frames) and scrolling capture.
7. OCR through tesseract, selectable text on the captured frame.
