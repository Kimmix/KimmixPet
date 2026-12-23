# Playback benchmarks

Build the release with `.\Release.ps1`, then run `.\benchmarks\Run.ps1` from the repository root. Each of three runs plays a fixed 60-second sequence at 2× scale. The script saves raw samples, frame timings and a summary under a new `benchmarks/audit-*` directory.

The [historical measurements](measurements.csv) include three development runs and a standalone release build. The standalone build averaged 18.38 MiB of working memory and 0.0146% CPU on a machine with 16 logical processors. These figures describe that build and machine. CPU accounting has limited precision at low usage.

Memory is sampled about once a second. CPU usage excludes startup and is normalized by logical processor count. Timing measures frame assignment before desktop compositing.
