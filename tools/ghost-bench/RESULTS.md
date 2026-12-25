# Ghost preview measurements

These tests used the [offline demo workload](README.md) at 1920 × 1080 on Windows, with an AMD Ryzen 7 6800H and an NVIDIA GeForce RTX 3070 Laptop GPU running Vulkan driver 566.07. The reference is Rustbbo 1.1.7 at `15526b9` with its cap raised. The optimized client is `c6fcea4`, with the harness at `15858b3`. Both used the same optimized dev profile.

For each build and selection size, three rotated rounds contributed 240 stationary frames, 60 forced redraws and 60 one-tile moves. That gives 4,320 measured frames. Median frame times below include GPU completion when drawing. The [full table](summary.csv) includes p95, time through the engine frame, and the range of round medians.

## Moving a selection

| Ghosts | Before | New client with old plugin | New client with group API | Group speedup | Group p95 |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 500 | 12.48 ms | 11.58 ms | 4.69 ms | 2.66× | 7.70 ms |
| 1,000 | 21.08 ms | 18.66 ms | 6.41 ms | 3.29× | 10.64 ms |
| 2,000 | 40.03 ms | 40.88 ms | 10.43 ms | 3.84× | 24.20 ms |
| 5,000 | 104.87 ms | 84.93 ms | 27.16 ms | 3.86× | 38.52 ms |

At 5,000 ghosts, time through the engine frame alone fell from 92.33 ms to 65.99 ms with the same individual calls and to 6.13 ms with a single offset. The plugin has to adopt the group API to obtain the largest reduction. At this density, the total median of 27.16 ms still exceeds a 16.67 ms frame budget. The plugin receives up to five moves per second in this experiment, with 11 intervening frames excluded from motion timings.

## Stationary selection

| Ghosts | Normal before | Normal grouped | Forced redraw before | Forced redraw grouped |
| ---: | ---: | ---: | ---: | ---: |
| 500 | 0.585 ms | 0.615 ms | 3.117 ms | 2.218 ms |
| 1,000 | 1.074 ms | 1.044 ms | 8.608 ms | 12.214 ms |
| 2,000 | 2.890 ms | 2.345 ms | 10.410 ms | 6.405 ms |
| 5,000 | 7.406 ms | 6.439 ms | 18.732 ms | 14.920 ms |

The renderer skipped 2,862 of 2,880 normal stationary draws. All 720 forced redraws and all 720 movement frames drew. The group API mainly changes how positions reach the renderer. Stationary results vary, including a small slowdown at 500 and a slower forced redraw at 1,000. At 5,000 ghosts the forced redraw p95 rose from 29.25 ms to 38.55 ms. Some round medians overlap, so the data does not establish a general stationary rendering improvement.

Every measured frame checked the count, class, position, opacity, outline and nonempty sprite layers of each ghost. Total scene quad counts varied slightly across frames at 500 and 1,000 ghosts, and the median quad counts matched across all builds per workload. The dense 5,000-ghost case consistently drew from a list of 24,262 quads. This experiment used four repeated classes with 50 overlapping layers at the largest size. Results may differ on other GPUs, in live rooms and with more varied or animated furniture.
