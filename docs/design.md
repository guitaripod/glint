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

`hide-caller-windows` is what makes a *live* translucent overlay possible: KWin renders
a second pass with every window of the calling process filtered out, so the dim you
selected through never reaches the file. glint used exactly that in its first version
and stopped using it for a faster reason, see the next section. The frozen-frame design
keeps the same guarantee structurally: the frame is captured before the window exists,
and `scripts/e2e.sh` asserts that the `captured` stage always precedes `presented`.

## Design

```
keybind → glint
  ├─ worker thread: CaptureActiveScreen(native) ── 40 ms, output name from KWin
  │    → box/nearest resample to logical size, RGB→BGR for cairo
  ├─ main thread: GTK4 window on the matching output, showing that frozen frame
  │    drag → selection in image pixels; Esc / right click cancels
  └─ crop the frozen frame (no second capture) → PNG → wl-copy → file → notification
```

Two decisions carry the numbers.

**The selection is a frozen frame.** The first version kept a translucent overlay over
the live desktop and captured after the drag, using `hide-caller-windows` so KWin's
second render pass excluded the overlay. That works, but a translucent window forces
GSK's Vulkan renderer: 100–150 ms to first frame. The cairo renderer maps in 2 ms and
paints this overlay in 105 µs, but its Wayland surfaces have no alpha, so a translucent
overlay turns into an opaque black rectangle. Freezing the output first makes the
overlay opaque by design, which makes cairo usable, which removes the largest single
cost in the whole tool. It also makes the screenshot exactly what was on screen when
you started selecting.

**Capture and toolkit start-up overlap.** The capture runs on a worker thread while
GTK initialises on the main thread; both take about the same time, so the overlay is
ready in max(capture, GTK init) instead of the sum.

The frozen frame is the *whole output* at native resolution, resampled once to logical
size for display; the crop keeps native pixels, so a selection on the 200 %-scale TV is
still 4K in the file.

Why a GUI toolkit at all: the overlay needs pointer grab, text and HiDPI. GTK4 gives
all three in ~100 lines. Its start-up is now hidden behind the capture.

## Latency budget

Measured, whole process, on this machine:

| stage | measured |
| --- | --- |
| `CaptureActiveScreen`, 4K native | 34–44 ms |
| resample + RGB→BGR for display | 5–6 ms |
| GTK init (runs concurrently with the capture) | ~30 ms |
| window map and first frame | ~1–2 ms |
| overlay visible to the user | ~50–80 ms after launch |
| crop + PNG encode + file write, 500×350 selection | 3 ms |
| region: launch → overlay → selection → saved | 83 ms |
| one 4K output, saved (whole process) | 68 ms |
| whole workspace 7920×3997, saved (whole process) | 199 ms |
| 500×350 explicit rectangle | 17 ms |

The floor is KWin's own render of a 4K output: 34–44 ms of the 68 ms `glint screen`
run and 34–44 ms of the 83 ms region run. Nothing above it is ours to remove; the
rest is 17 ms of process start, clipboard and encode.

Two measurements made the difference: GSK's Vulkan renderer cost 100–150 ms on first
frame (cairo: 2 ms), and mapping translucent GTK windows is only possible with that
renderer. Read the two numbers together and the frozen-frame design follows.

## Memory

Peak RSS is 58 MB for a 4K screen shot and 131 MB for the 7920×3997 workspace, polled
from `VmHWM` every 2 ms by `scripts/bench.py`. The packed frame alone is 25 MB and
95 MB, so the rest is the PNG encoder and the process.

The first version held four copies at once: KWin's raw QImage (4 bytes per pixel, 506 MB
for the workspace), the packed RGB image, a cropped clone of it and an ARGB paint
surface. Now the pipe is read one stride row at a time straight into the packed image,
`surface_of` builds the paint surface from a sub-rectangle without cloning it, `deliver`
drops the frame the moment the PNG bytes exist, and a Focus patch is a quarter-size blur
(2 MB at 4K) cached by strength and shared between shapes.

The blur itself is computed once per strength on that quarter-size copy, which is what
makes a full-frame "blur everything outside this rectangle" cost 40 ms instead of the
half second a native-resolution pass would take.

## Design decisions worth stating

- **The clipboard needs a live owner on Wayland.** The compositor asks the owner for
  bytes at paste time; a tool that sets the clipboard and exits stores nothing. glint
  pipes the PNG to `wl-copy`, which forks a holder. This is the same route kshot and
  satty take.
- **Logical coordinates in the UI, device pixels in the file.** The frozen frame is
  resampled to the output's logical size for display; the selection is mapped back to
  native pixels once, at crop time, so a 200 %-scale output still saves 4K.
- **No toolbar before the capture.** Spectacle's mode selector and KWin's own region UI
  both cost a decision before the drag. Region is the default and the keybind; other
  modes are subcommands.
- **Selections are per-output.** `CaptureActiveScreen` is the output under the cursor,
  so a selection cannot straddle two monitors; `glint full` covers the whole workspace
  in one image. Cross-output selection is on the roadmap and will be stitched per
  output at its own scale rather than by KWin at the maximum scale.
- **A sleeping output captures black.** If the active output is in DPMS standby, the
  frozen frame is black; that is what the compositor renders.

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
2. Done in 0.2.0: the selection opens an in-place editor on the frozen frame with
   resizable crop, arrow, rect, ellipse, pen, highlighter, text, marker, separable
   Gaussian blur (cached as a patch) and mosaic, eight colours, undo/redo, and
   explicit copy/save.
   Done in 0.3.0: Focus (blur everything outside a rectangle) and Spotlight (dim it),
   per-tool size levels with units in the bar and tooltip, a row-streamed capture path
   that halves peak memory, and the benchmark and end-to-end harnesses.
3. Selection across outputs, stitched per output at its own scale.
4. Window snap while dragging (`org.kde.KWin /KWin queryWindowInfo`).
5. Pixel magnifier and colour readout, straight from the frozen frame.
6. Pins (always-on-top captured frames) and scrolling capture.
7. OCR through tesseract, selectable text on the captured frame.
8. Region capture at logical resolution when the output is scaled, then a native
   `CaptureArea` of just the selection: 15 ms instead of 40 ms on a 200 % output.
