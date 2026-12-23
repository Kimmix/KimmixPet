# Kimmix playback comparison

Three 60-second runs per implementation on this Windows x64 machine with 16 logical processors. Each row reports the median of the three runs, with the range in parentheses. The fixed playback sequence had similar timing in both applications. Rust saved about 78 MiB of working set and 0.135 percentage points of total CPU capacity.

| Measurement | C# WPF | Rust Win32 |
|---|---:|---:|
| Process CPU as share of machine | 0.1464% (0.1383–0.1481) | 0.0114% (0.0098–0.0163) |
| Mean working set, MiB | 96.38 (96.31–96.49) | 18.32 (18.32–18.35) |
| Peak sampled working set, MiB | 98.77 (98.69–98.89) | 18.34 (18.34–18.38) |
| Mean private bytes, MiB | 38.25 (38.19–38.49) | 10.02 (10.01–10.05) |
| Mean handle count | 481.4 (481.3–481.4) | 110 (110–110) |
| Mean absolute frame interval error, ms | 6.56 (6.55–6.86) | 6.67 (6.61–6.85) |
| 95th percentile absolute error, ms | 12 (12–13) | 13 (13–13) |
| Frame assignments | 497 (496–498) | 498 (497–500) |
| Walking distance within stages, pixels | 978 (977–978) | 984 (977–985) |

The published C# executable is 25.25 MiB and requires the .NET 10 Desktop Runtime. The packaged Rust executable is 1.31 MiB including the statically linked C runtime. Its imports were checked with DUMPBIN. Both contain the same sprite export.

## Scope and reproducibility

- Alternating C# and Rust release runs used the built-in 2× playback sequence. Both exercised the same 79 distinct frames across 12 stages. All six runs had zero within-stage intervals deviating by a full 100 ms frame. Timing records frame assignment, before desktop compositing.
- CPU uses the difference in process CPU milliseconds divided by elapsed milliseconds and 16 logical processors. Startup is excluded. Memory is sampled about once a second. CPU accounting has limited resolution at these low values. The user's already running C# pet stayed open throughout. No other audit ran concurrently. This was a working desktop with other activity, including builds.
- The C# build used .NET SDK 10.0.405. The three Rust runs used Rust 1.100.1 MSVC release with the dynamic C runtime. The subsequent packaged build bundles that runtime and includes additional diagnostics and input fixes. In a separate 60-second run, the packaged executable averaged 18.38 MiB working set and 0.0146% CPU, with 6.56 ms mean absolute frame interval error and 497 frame assignments.
- The fixed sequence disables automatic behavior and does not exercise audio analysis, fullscreen monitoring or gravity. CPU and memory savings apply to this workload. Long-term memory growth, startup latency, GPU usage, compositor cost and game FPS were not measured.
- [Per-run data](measurements.csv) contains the three pairs and the standalone check. [Reproduction steps](../README.md#reproduce-the-comparison) use the current packaged build.
