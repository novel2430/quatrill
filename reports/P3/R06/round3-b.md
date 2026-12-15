# P3-R06-R3-B — Comprehensive Benchmark

Status: implementation delivered; local release compilation and real benchmark acceptance pending.

## Baseline

Project source snapshot `94bab1d6a119123fed3f1c2a3d8c60373b3c8177` plus the delivered R3-A patch, which passed two local Quick captures. This patch is incremental to R3-A. No optimization or normal player feature is intentionally introduced.

## Implementation

- `--quick` retains six cases. `--full` adds 15 cases (21 total); `--soak` is independent; `--all` combines them. Existing case selection, isolation, timeout, process group sampling and archive interfaces are retained.
- Real Library startup, new/cached library DB, idle and lifecycle scenario. A dev-only runtime scenario searches the synthetic catalog, starts unranked Autoplay, pauses/resumes/retries, completes sessions and returns through Library/Profile. Eight cycles by default, 1,000 short chart fixtures, 12-second idle window. The driver checks transition completion and absence of saved score/attempt records. No physical keyboard or mouse required. Cold DB is not OS-cold cache.
- 1K/10K/50K generated catalog and SQLite records exercise production search and score query paths, including fuzzy and missed queries, profile/history/top queries. This is not full Profile rendering at scale, full Replay navigation or analysis backfill.
- Additional low/high density, Circle/Arrow/Classic skin, 60/144/240 FPS and VSync cases supplement the default 120 FPS capture. Generated 720p30 video checks actual texture upload and decode failures. These are representative cases, not an exhaustive cross product.
- Continuous audio Soak uses generated metronome, 128-frame requested buffer and 60 FPS cap for 1,800 seconds to remain below the frame capture limit. Shorter diagnostic runs do not qualify as the 30-minute test. Audio summary reads rows incrementally into numeric arrays instead of retaining per-row dictionaries. Startup and steady metrics are separate; resource growth is reported, not classified automatically as a leak. Hardware xruns and physical output latency are not measured.
- JSON/TSV/Markdown and archive output retained. CAPTURED means data coverage, not achievement of performance targets. Missing GPU metrics are explicitly unverified. Automatic historical comparison, Etterna comparison, full Replay/backfill workload and optimization are not delivered in this patch; existing standalone Replay benchmark remains available.

## Local development verification

- Existing Python infrastructure tests: 7 passed.
- Extended Python tests: 6 passed.
- Audio summary recomputation from the user's second R3-A Gameplay archive matched the original summary JSON exactly.
- Generated MPEG4 fixture encoded using FFmpeg and inspected with ffprobe (one-second test).
- SQL fixture insertion and linkage checked with Python SQLite against extracted production schema; this is not Rust integration validation.
- Rust CLI parsing tests added, not executed. The development container has no Cargo/rustc; no actual release compile, SDL/CPAL scenario, MinaCalc scale integration or 30-minute Soak was performed here. The user's benchmark run is required before performance conclusions or R3-B acceptance.

## Run

```sh
git apply --check ~/Downloads/quatrill-p3-r06-r3-b.patch
git apply ~/Downloads/quatrill-p3-r06-r3-b.patch
./tools/benchmark.sh --full
# Or one invocation for the full suite and long audio run:
./tools/benchmark.sh --all
# Separate 30-minute run if Full already completed:
./tools/benchmark.sh --soak
```

Use a normal graphical/audio session, leave the display awake and windows visible, do not resize/minimize or interact with the game. No manual play. First build and data generation are additional to capture durations. Send `results.tar.gz` from the reported output directory even if some cases fail. A targeted rerun can use `--case scenario` or another named case; `--soak-seconds 20` is only a short diagnostic. All generated database/config paths are isolated by the runner. Do not use personal data for dev scenario/scale. Inspect archive for local file paths before sharing.

R3-C should use the measured results to identify confirmed bottlenecks rather than assume optimization is necessary.
