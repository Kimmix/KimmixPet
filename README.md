# KimmixPet-Rust

Planned Windows x64 port of the Kimmix desktop pet. This repository currently contains the [feature checklist](PARITY.md) and comparison plan. The C# reference app lives in the sibling `KimmixPet` folder.

## Comparison plan

- Build both apps in release mode from the same sprite export. Check tag ranges, frame durations and pixel alignment before timing playback.
- Match the C# `Audit.cs` 60-second sequence at 2×, including stage transitions. Use a fresh output directory per run. Run one app at a time, alternating order over at least three runs each on the same monitor and power profile.
- Report median run averages and ranges for CPU as a percentage of total machine capacity, working set and private bytes. Also report peak memory, handle counts, frame timing and missed deadlines. Label frame assignments separately from actual display timing.
- Test automatic mode, window landings, fullscreen pause and DJ analysis separately. Record which workloads and settings were active. Use isolated settings so tests leave the user's pet unchanged.
- Report executable size and runtime prerequisites separately. Document the build versions, hardware and any differences in feature coverage alongside the measurements.

The original C# audit predates newer features. Use fresh measurements for the comparison.
