# Ghost preview demo and stress test

This branch raises the client budget to **10,000 ghosts per plugin**, shared by single ghosts and groups. There is no change to the hotel or to the number of real items that can be placed. A plugin that imposes a smaller preview limit will keep doing so.

## Rustbbo 1.2.0 compatibility

Use Ghost benchmark **0.2.0** with this build. The [upstream v1.2.0 release](https://github.com/michyaraque/rustbbo/tree/v1.2.0) assigned scenery calls 17–22 to lighting and atmosphere. This branch preserves those numbers, appends the three group calls at 23–25 and raises the plugin API additions counter to 7. Standard 1.2.0 plugins retain their original interface. Rebuild any experimental 1.1.7 plugins that used the earlier group calls, including the benchmark. Keep the two demos in separate folders.

Ghost previews are unlit and cast no shadows. Combining a run of ghost sprites removes its extra light, surface and shadow entries together so the next real item keeps its own lighting.

## Run the Windows demo

Open **Run ghost demo.cmd** in the standalone package. For a manual start, run `rustbbo.exe --demo --var demo.quiet=true --plugins plugins` from its directory. The dedicated demo folder should contain only this plugin.

| Room chat | Result |
| --- | --- |
| `:ghostbench` | Load 500 |
| `:ghostbench 5000` | Load 5,000 |
| `:ghostbench 10k` or `:ghostbench 10000` | Load 10,000 |
| `:ghostbench shift 1` | Move one tile along X |
| `:ghostbench shift 0` | Return to the original positions |
| `:ghostbench clear` | Remove the group |

Each shift is measured from the initial position. Alternate offsets to test continuous movement. The demo uses a 10 by 10 footprint with 100 elevations at the largest size. Moving the room view can help you see the top of the stack.

## What changes in rendering

- The plugin transfers one group and moves it with one absolute offset. It does not need to send the same 10,000 definitions again.
- In large selections, identical plain static furniture can share a visualization and a local sprite template. Animated and specialized furniture follow their individual update paths.
- At native scale, dense runs of normally blended ghost sprites can be composited into reusable textures. The renderer accounts for the order of ordinary room items and splits the runs at their depths. Within moving groups with explicit elevations, the tiny screen X ordering adjustment follows the original position. Ghost depths are rounded to ten decimal places to remove numerical noise. At most three new textures are built per frame. When more are needed, the renderer draws the remaining sprites normally until it catches up. Walls, captured views, filters, unsupported sprite attributes, sparse runs and non-native scales can still use ordinary drawing.
- Texture reuse checks relative positions, source rectangles, colours, flips and order. The cache holds up to 24 Mi texels (96 MiB of RGBA payload) and 400,000 sprite descriptors, with an age limit and a fallback if allocation fails. Allocation padding, GPU atlas pages and CPU storage are additional. Intermediate blending can cause small rounding differences.
- Loading the whole selection is still synchronous. Expect a first-frame cost. The benchmark uses four repeated classes with a warmed asset cache. Timing varies with graphics hardware, class variety, overlap, room complexity and animation.

## Measure it

Build the client and harness with `cargo build -p client --bin rustbbo --bin ghost_bench --locked`. The plugin is a standalone workspace. Build the matching `cargo-plugin` from this branch and run `cargo plugin pack` in this directory for the timing variant. For a manual chat demo use `default = ["interactive"]` under `[features]` in the guest manifest before packing. Store the two packages in separate directories.

Set `OC_CACHE` to a populated Rustbbo asset cache and use an absolute path for the timed plugin. In PowerShell 7 from the client checkout with both executables built in the default dev target, use the following commands.

```powershell
$env:GHOST_STRESS = "1"
$env:GHOST_RAW = "1"
./target/debug/ghost_bench.exe $pluginDirectory 15 10000 > raw.csv 2> raw.log
$env:GHOST_RAW = $null
./target/debug/ghost_bench.exe $pluginDirectory 15 10000 > cached.csv 2> cached.log
node tools/ghost-bench/stress.mjs raw.csv cached.csv
```

Set `$env:GHOST_LIGHTING` to `"off"`, `"soft"` or `"night"` before launching the harness to test that lighting mode. Set it to `$null` to use the default. The harness verifies that the selected mode takes effect and that the number of surfaces and caster assignments matches the scene's quad count when lighting is on.

`GHOST_RAW` disables the dense layer cache in the benchmark. Both cases keep the same group API and static sprite sharing. Each measured frame verifies every ghost's position, class, opacity, outline and nonempty visual layers. The harness logs the initial load and slowest of the next 80 frames separately. At 1920 × 1080 it measures four workloads.

- **still** keeps positions fixed and allows skipping identical GPU submissions.
- **redraw** forces redraws at the same position.
- **move** measures discrete shifts at up to five inputs per second. Eleven unchanged frames and any pacing sleeps are excluded.
- **drag** sends a new offset every frame for 120 frames with no pacing. It sweeps from −2 to +4 tiles, including the first visit to each position.

All frame times include GPU completion when drawing. Verification runs outside the frame timer. The number of quads changes with the cache and does not indicate the number of ghosts.

## Measurements

See the [1.2.0 lighting and movement checks](v1.2.0.md) and [per-run measurements](v1.2.0.csv). The [initial 10,000-ghost results](10000.md) and [round summaries](10000.csv) are from the 1.1.7 build.

## Previous benchmark

[The 5,000-ghost results](RESULTS.md), `run.ps1`, `report.mjs` and `summary.csv` describe the earlier three-way comparison on [perf/ghost-groups](https://github.com/Shen-lon/rustbbo/tree/perf/ghost-groups/tools/ghost-bench). Use that branch for the original control harness. The 10,000-ghost run uses `stress.mjs`.
