# Performance

The port must be faster than MultiFunPlayer 1.32.1 on the same work. The first comparison covers the per-tick and per-script hot paths that have a self-contained upstream implementation:

| Workload | Work per iteration |
|---|---|
| `funscript/parse` | Read a 20,000-action funscript into keyframes |
| `keyframes/playback_linear`, `_pchip`, `_makima` | 10,000 ticks at 200 Hz: advance the cursor and interpolate |
| `keyframes/seek` | 10,000 binary searches at random positions |
| `tcode/frame_sr6` | Format 1,000 six-axis TCode frames with an interval |

## Method

[`crates/rfp-core/benches/upstream.rs`](../crates/rfp-core/benches/upstream.rs) measures the port with [Criterion](https://github.com/bheisler/criterion.rs). [`tools/bench/upstream`](../tools/bench/upstream/Program.cs) runs the same generated inputs through the untouched upstream `FunscriptReader`, `KeyframeCollection` and `DeviceAxis.ToString`, linked from [`reference/upstream`](../reference/upstream), and measures them with [BenchmarkDotNet](https://benchmarkdotnet.org/). The upstream harness verifies that Newtonsoft.Json and NLog are the exact DLLs shipped with the release. Both files must keep the same generators, sizes and benchmark names.

The port is built with the release profile's thin LTO. The upstream code runs on .NET 10.0.15 with tiered PGO, the runtime that the plugin helper pins. The original release runs on .NET 9, so the newer runtime can only favor upstream. The TCode workload formats one reused dictionary per frame, as `SerialOutputTarget` does, without the dirty-value and enabled-axis filters that upstream also applies.

Run both suites one after the other and compare their medians:

```sh
nix develop
DOTNET=$(nix build --no-link --print-out-paths .#plugin-host.sdk)/bin/dotnet python3 tools/bench/compare.py --run
```

The script fails unless the port's median is below upstream's for every workload. Without `--run` it compares the most recent results in `target/criterion` and `target/bench-upstream`. `cargo bench -p rfp-core --bench upstream` runs the Rust side alone.

Benchmarks on a laptop vary with power and thermal state. Compare runs from the same session, on mains power with a performance profile when possible.

## Results

Medians from 2026-11-29 on a laptop, on battery with the `low-power` platform profile:

| Workload | Upstream | Port | Speedup |
|---|---:|---:|---:|
| `funscript/parse` | 13.38 ms | 3.32 ms | 4.04x |
| `keyframes/playback_linear` | 33.13 µs | 26.10 µs | 1.27x |
| `keyframes/playback_pchip` | 149.56 µs | 118.60 µs | 1.26x |
| `keyframes/playback_makima` | 239.10 µs | 136.47 µs | 1.75x |
| `keyframes/seek` | 1.42 ms | 981.51 µs | 1.45x |
| `tcode/frame_sr6` | 1.70 ms | 252.86 µs | 6.72x |

These benchmarks cover isolated algorithms, not the full engine tick, the output transports or the UI.

## Desktop comparison with Wine

`nix run .#bench-wine -- <out-dir>` runs the whole application against MultiFunPlayer 1.32.1 under Wine. It pins the official self-contained release by hash, builds this checkout, and runs both apps on a private headless sway session with the same imported profile. A stand-in OpenFunScripter server streams six axis scripts. It records startup time, CPU, PSS, threads and processes when idle, while playing, and while playing with Axis Values open, and counts the frames the compositor receives in the last case. [`nix/bench-wine.nix`](../nix/bench-wine.nix) and [`tools/bench/wine-comparison`](../tools/bench/wine-comparison) hold the harness; the [performance tests page](../website/src/performance.md) describes the method for users.

The benchmark turns **Limit background FPS** off for RustyFunPlayer, because the headless window never receives keyboard focus. Keep the power profile at `balanced` or `performance`: in `power-saver`, GPUI limits frames to 30 fps. Other heavy processes, such as builds or an Android emulator, visibly distort the results.

[The 2026-12-03 results](benchmarks/wine-comparison-2026-12-03.json): startup 0.41 s against 5.61 s, 3.7 % against 112.9 % CPU during six-axis playback, 84 MiB against 472 MiB PSS at idle, and 61 against 55 fps on Axis Values.
