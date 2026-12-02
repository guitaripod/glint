# glint — benchmark

`scripts/bench.py` runs the whole loop: 2 warm-up runs and 15 measured runs per mode,
plus 3 for the region flow, each one a fresh process. Wall time is `time.monotonic`
around the process; peak memory is `VmHWM` from `/proc/<pid>/status`, polled every 2 ms
until exit; stage times come from the `GLINT_TRACE` lines glint prints itself. The PNG
is written to a temporary file and the clipboard is left alone. The region path is
driven through `GLINT_SELECT` and `GLINT_AUTOCONFIRM`, which finishes the capture on the
first idle turn, so it costs the same as pressing Enter without any synthetic input.

Run it with:

```
python3 scripts/bench.py --runs 15 --warmup 2
```

## The loop

Plasma 6.8.3, four outputs (3840×2160, a 1920×1200, a 2160×3840 portrait and a 4K TV at
200 %), measured while the desktop was also encoding video, so load average sat between
55 and 70. CPU contention inflates every wall time below; the peak-RSS column and the
0.2.2 → 0.3.0 comparison underneath do not care.

| mode | wall ms (median / p95 / min–max) | peak RSS MB | capture ms | PNG encode ms |
| --- | ---: | ---: | ---: | ---: |
| area 500×350 | 42.3 / 67.7 / 19.5–80.6 | 23.2 | 4 | 5 |
| one 4K output | 201.7 / 260.8 / 150.5–266.6 | 59.0 | 56 | 161 |
| workspace 7920×3997 | 496.3 / 585.4 / 363.7–620.0 | 133.8 | 226 | 445 |
| region → saved | 202.8 / 227.1 / 195.2–229.8 | 98.2 | 80 | 156 |

The region row's `presented` stage (the overlay actually on screen) is 150 ms median
under the same load; the rest is the export.

## 0.2.2 → 0.3.0, back to back

Alternating single runs of the installed 0.2.2 and the new build, 6 each, medians. Same
machine, same load, so the comparison holds even though the absolute times do not.

| mode | wall 0.2.2 | wall 0.3.0 | peak RSS 0.2.2 | peak RSS 0.3.0 |
| --- | ---: | ---: | ---: | ---: |
| one 4K output | 237 ms | 229 ms | 78 MB | 57 MB |
| workspace | 486 ms | 451 ms | 233 MB | 131 MB |

## What the stages say

PNG encode dominates every mode, not the capture: 161 ms of a 201 ms 4K shot and 445 ms
of a 496 ms workspace while the CPU was busy. On an idle desktop the same encode lands
around 30 ms, which is where the README's 68 ms for a 4K shot and 199 ms for the
workspace come from. The capture itself is KWin's: 56 ms for 4K here, 34–44 ms idle.

Peak RSS is close to the floor the frame itself sets: 25 MB of packed pixels for 4K,
95 MB for the workspace, plus the PNG stream and the process. The 0.3.0 path reads KWin's
pipe one row at a time into that packed frame, builds the paint surface from a
sub-rectangle without cloning it, and drops the frame as soon as the PNG exists.
