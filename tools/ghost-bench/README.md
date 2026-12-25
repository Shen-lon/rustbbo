# Ghost preview benchmark

The 1.1.7 reference build is commit `15526b93`. Its only client change for this test is raising `MOST_GHOSTS` to 5,000. The released client stops at 200. Both test clients run the same `crates/client/src/bin/ghost_bench.rs`.

| Run | Client | WebAssembly plugin |
| --- | --- | --- |
| before | Reference with a higher limit | Individual calls |
| legacy | Optimized | Byte-for-byte same plugin as before |
| group | Optimized | One group, one absolute offset per move |

## API

```rust
use plugins::prelude::*;

let items = [Ghost::new("chair_norja", (2, 4)).height(1.0), Ghost::new("bed_polyfon", (3, 5))];
if let Some(group) = GhostGroup::show(&items) {
    group.move_to((3, -1), 0.25);
    // On the next input event, return to the original positions.
    group.move_to((0, 0), 0.0);
    group.remove();
}
```

Save the handle in plugin state between input events. XY offsets are measured from the initial positions. For a ghost with no explicit altitude the floor at the destination is used, then the vertical offset is applied. Wall objects still attach to the wall and ignore vertical offsets. A plugin can mix groups and single items up to 5,000 total. A group that cannot fit is rejected as a whole. Each plugin has its own budget. Old compiled plugins keep their original calls. Clients need the added API for newly compiled group plugins.

## Workload

The engine runs in a quiet demo room, using a local asset cache. A plugin creates 500, 1,000, 2,000 or 5,000 furniture ghosts on a 10 by 10 grid, with 0.125 tiles of height between layers. The four demo classes cycle in a fixed order. Every object uses 78% opacity and a cyan outline. After the room and assets warm up, the test measures frames with fixed positions, then forced redraws with the same positions, then frames where the entire selection alternates between its original X and X + 1. Each sampled frame checks the exact ghost count, class, XYZ, opacity, outline and nonempty sprite layers for every object, outside the timer.

- `client_ms` measures elapsed time through the engine frame, including command dispatch, plugin calls, scene updates and draw list construction.
- `prepared_ms` is cumulative through renderer preparation.
- `total_ms` includes the above, drawing and waiting for GPU completion. Rendering uses a 1920 × 1080 target on a hardware Vulkan adapter. Identical frames normally avoid GPU submission. The `still` mode preserves this behavior and records zero draws on skipped frames. The `redraw` mode invalidates the previous frame before every sample to measure GPU work at rest. Both `move` and `redraw` require a draw on every sample. This is serialized frame latency. Desktop frame pacing, monitor refresh and network latency are excluded.
- Two movement warmups precede motion samples. Between input frames the harness renders 11 ordinary frames and paces inputs to at most five per second. These intervening frames and sleeps do not enter the movement measurements. The measured workload is a complete one-tile nudge on each sampled frame. It does not measure continuous 60 Hz input.
- The arrangement is deliberately dense. It stresses overlapping translucent sprites, while the small number of classes favors asset reuse. The timings do not estimate load time for thousands of unique assets or performance in every room.

## Reproduce

Use the same toolchain, optimization flags, warmed cache and adapter throughout. Build in separate target directories for control and optimized clients. Use the reference checkout and the optimized branch.

1. Copy the benchmark binary source and the `tools/ghost-bench` directory to a clean reference checkout. Change only `MOST_GHOSTS` in `crates/client/src/modules/client_plugins/scenery/decor.rs` from 200 to 5000. In the **reference** guest manifest set `default = []` under `[features]`. This compiles out every reference to the new API.
2. In each checkout build the harness with `cargo build -p client --bin ghost_bench --locked`. The measurements here used the dev profile with `CARGO_PROFILE_DEV_OPT_LEVEL=2`, `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_PROFILE_DEV_INCREMENTAL=false` and `CARGO_PROFILE_DEV_CODEGEN_UNITS=64`. Third party crates retain the workspace optimization override.
3. Build the matching packager with `cargo build -p cargo_plugin --bin cargo-plugin`. Run that executable with `plugin pack` from `tools/ghost-bench`. Put the resulting `.plugin` alone in a dedicated directory for each variant. Keep the original three-way pairing in the table above.
4. Set `OC_CACHE` to a populated Rustbbo cache. Use an absolute plugin directory and run from the client checkout with `ghost_bench.exe PLUGIN_DIR 20 500 1000 2000 5000`. Redirect stdout to a CSV and stderr to a separate log. Only use the provided benchmark plugin in this dedicated folder, as the harness uses developer mode.
5. For each round save `before-N.csv`, `legacy-N.csv` and `group-N.csv` in a raw results directory. Rotate the order between rounds. Run `node tools/ghost-bench/report.mjs raw > summary.csv`. The script rejects missing variants, incomplete runs and unmatched sample counts. It pools equal-sized samples and uses the ordinary median and nearest-rank 95th percentile.

On Windows with PowerShell 7 you can automate the three rounds after building. Make sure both plugin directories contain only the dedicated test package.

```powershell
./tools/ghost-bench/run.ps1 -Reference ../before/ghost_bench.exe -Optimized ../after/ghost_bench.exe -IndividualPlugins ../before/plugins -GroupPlugins ../after/plugins -OutputDirectory ./raw
node tools/ghost-bench/report.mjs ./raw >summary.csv
```

## Try the interactive demo

Use the client and plugin built from the same branch. The plugin belongs in a dedicated directory for this demo. You can package the interactive variant using the branch's `cargo-plugin` by changing the guest manifest's default features to `["interactive"]` before packing. It adds chat feedback and input validation, which are kept out of the measured builds.

Run `rustbbo.exe --demo --var demo.quiet=true --plugins <demo-plugin-directory>`. After the room loads, type a command into room chat. Include the leading colon.

| Command | Effect |
| --- | --- |
| `:ghostbench` | Load 500 ghosts |
| `:ghostbench 5000` | Load 5,000 ghosts. Also accepts `:ghostbench load 5000` |
| `:ghostbench shift 1` | Translate the selection one tile along X |
| `:ghostbench shift 0` | Return to the initial locations |
| `:ghostbench clear` | Remove the selection |

The shift argument is an absolute offset from the initial positions. Alternate 0 and 1 to repeat the motion. Repeating the same offset leaves the ghosts in place.
