# Phase03-R06-R3-A — Benchmark infrastructure

Baseline: `94bab1d6a119123fed3f1c2a3d8c60373b3c8177` (`quatrill-current.zip`).

## Delivered

- `tools/benchmark.sh`: one locked release build, six selectable cases (binary, renderer, synthetic idle, gameplay, audio, library), deterministic fixtures, resource sampling, coverage checks, per-case exit/timeout state, Markdown/JSON/TSV and a shareable result archive.
- `tools/lib/benchmark*.py`: standard-library-only coordinator, fixture generation, Linux process-group sampling and bounded child execution. Original targeted tools remain available; the coordinator reuses the existing frame/audio summarizers and `librarycheck`.
- `dev capture gameplay --unattended`: opt-in only for timed autoplay capture. Normal player focus-loss pause is unchanged. The actual policy is recorded in capture environment data.
- `tools/lib/test_benchmark.py`: headless Python tests; CLI Rust tests for option acceptance and rejection.

## Verification

In the development container: `python3 -B tools/lib/test_benchmark.py -v` passed all 7 tests, covering deterministic fixture structure, non-silent PCM, real Linux process sampling, timeout child cleanup, capture quality and idle semantics, audio/gameplay gates, and mixed/missing-toolchain reporting. `bash -n tools/benchmark.sh` and `git diff --check` passed. The actual missing-toolchain invocation produced exit 1, an incomplete report and a result archive. An early timeout test using a 0.6 s deadline was flaky under container scheduling; it was increased to 3 s and the complete suite passed.

Rust toolchain is absent here. The Rust changes have not been built or run; the synthetic chart parser/MinaCalc, real release binary, SDL renderer, CPAL output and real library scan remain unverified until the user's run. No performance improvement or hardware result is claimed. The audio and capture gate tests use synthetic report data, not hardware measurements.

## User verification

```sh
./tools/benchmark.sh --quick --conditions 'OBS off; desktop idle'
```

Four 20 s timed captures, plus build and cold/warm library scan. No manual play. Keep display awake and benchmark windows visible. Send the `results.tar.gz` printed at the end (even if incomplete); logs can contain local paths. The archive omits fixtures and isolated config/data/library DB files. A normal run should report six CAPTURED cases, not six performance passes. If a capture fails, rerun only that case after diagnosis.

## Decisions and scope boundary

120 fixed FPS, VSync off, 100 short generated charts, original quiet stereo PCM, 1 s resource sampling. These are initial test defaults, not performance acceptance thresholds. No extra runtime dependency beyond Python stdlib; Linux `/proc` only. The idle case measures the synthetic renderer, not Library idle. PSS/FD may be unavailable, CPU may miss short-lived children, and resource sampling/capture has overhead. Cold scan means fresh DB, not cleared OS cache. No hardware end-to-end audio latency or xrun claim. The user may select real song paths read-only, but the synthetic default is preferable for repeatability.

R3-B still owns interactive startup/Library idle, GPU, multiple densities/skins/frame caps, video, search/analytics scale, scenario transitions and long-duration capture. Repeat/comparison and optimization remain for later R3 work. No changes to product scoring, visual settings, player database or normal focus policy intended.
