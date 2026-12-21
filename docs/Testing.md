# Testing and measurements

Run commands from the repository root. Rust/native prerequisites are listed in
[Building](Building.md). Python tooling uses only the standard library. Every run
uses a new output directory; inspect logs before sharing local path information.

## Validation

```sh
./tools/validate.sh --quick
./tools/validate.sh --ci
./tools/validate.sh --full --songs "$HOME/.local/share/etterna/Songs"
```

| Scope | Coverage |
| --- | --- |
| Quick | Prerequisites, Python tool tests, locked workspace tests, locked release binaries, rustfmt, headless CLI |
| CI | Locked workspace and release binaries, Clippy, CLI, all 20 decoder fixtures, Rust media tests, synthetic SM/SSC and cold/warm library scans |
| Full | Quick plus Clippy, ignored FFmpeg audio/RGBA/avatar tests, synthetic SM/SSC parsing/MSD/autoplay, synthetic library cold/warm scans, bounded real chart scans |
| Targeted | Only the requested check and its prerequisites/build |

CI runs the same headless checks on Linux, Apple Silicon and Windows (Git Bash).
A separate Ubuntu job checks rustfmt, Python tooling, ShellCheck, actionlint and
package inputs once. Each native job writes timings, logs and a report under
`benchmark-output/native`. The CI scope needs no private songs. To exercise a
local binary directly, run `target/release/quatrill dev media-check tests/fixtures/media`.
See [decoder checks](../packaging/README.md#decoder-and-archive-validation).

Without a mode, `validate.sh` retains the Full default. No validation mode
launches a GUI, audio playback, Benchmark or Soak. All selected stages must pass.
Full requires at least 500 real files and 500 compiled 4K charts (default limit
500 files, change with `--max-files`). Missing Songs or FFmpeg is UNVERIFIED,
not PASS. Real chart scans cover parsing, MSD and autoplay settlement at
0.8x/1x/1.5x; perfect autoplay is required for synthetic taps only.

Rustfmt checks the four Quatrill crates and their included test modules, not
vendored rssp-core; it never reformats source. Clippy must execute successfully,
but warnings remain visible and do not block release (`-D warnings` is not used).

Every run writes `report.md`, `validation.json`, `status.tsv`, `status.txt`,
source and binary identity where available, exact commands and per-stage logs
under a fresh `benchmark-output/validate-*` or explicit `--output NEW_DIR`.
`validation.json` records the scope and `release_gate_passed`; Quick, CI and targeted
PASS cannot certify Full. Exit 0 = selected stages PASS, 1 = failed, 2 =
incomplete. The share archive excludes fixtures and isolated XDG databases.
Tests and app processes use isolated config, data, cache and state paths; builds
retain the normal Cargo environment. No real Songs writes or personal score DB
access. Commands have timeouts and process-group cleanup; detached sessions and
SIGKILL are outside that guarantee.

See [feature coverage](Validation_Coverage.md) and the historical
[RC acceptance report](../reports/v1.0.0/phase03/release-candidate-validation.md).
Automated Full PASS is not final release approval: packaging, physical input,
GUI acceptance and performance evidence remain separate.

### Targeted checks

```sh
./tools/validate.sh --case charts --songs "$SONGS" --max-files 500
./tools/validate.sh --case library --songs "$SONGS"
./tools/validate.sh --case media
./tools/validate.sh --case clippy
./tools/validate.sh --case format
./tools/validate.sh --case cli
```

Charts and library cases use synthetic fixtures without `--songs`. The library
case accepts repeatable `--songs` and tests a fresh isolated database, cold/warm
reuse and diagnostic TSVs. Real library diagnostics remain visible; warm-cache
PASS is not a clean chart-parser verdict. Targeted chart checks accept smaller
nonempty samples without satisfying the Full coverage threshold.

For focused changes, use the owning Rust test directly, for example:

```sh
cargo test --locked -p quatrill-core
cargo test --locked -p quatrill-app ui::navigation
cargo test --locked -p quatrill-app analytics::attempt
python3 -B -m unittest discover -s tools/lib -p 'test_*.py' -v
```

### Test ownership

- Small unit tests may remain next to their implementation. Large suites live
  under the owning module (e.g. `game/tests.rs` or `render/block_style_tests.rs`),
  connected by `#[cfg(test)] mod …;`. Existing test module names and test
  filters are retained, including historical names used in reports.
- Integration tests and golden inputs live in the owning crate's `tests/`.
  Keep parser/MinaCalc/Etterna fixtures and saved-format compatibility tests.
- `tests/support/temp_dir.rs` is a workspace-only test fixture included by
  explicit test-only paths. It creates exclusive directories and removes only
  its own directory on normal drop/unwind. App also has `src/test_support.rs`
  for its common synthetic note fixture. Use these rather than reusing PID-only
  filenames. Do not put test setup into production modules or introduce a
  general fixture framework.
- Separate tests that protect different layers or edge cases even if they use
  similar inputs: e.g. core score vs replay, media PAM format vs artwork policy,
  navigation registry vs Activity restoration. Do not remove assertions just
  to reduce the test count. External process/audio/display-dependent tests must
  have an explicit entry point and document their prerequisites.

## Benchmark

```sh
./tools/benchmark.sh --quick
./tools/benchmark.sh --full
./tools/benchmark.sh --soak
./tools/benchmark.sh --all
./tools/benchmark.sh --quick --label baseline --conditions 'OBS off; desktop idle'
./tools/benchmark.sh --case gameplay --case audio
./tools/benchmark.sh --case library --library-count 500
./tools/benchmark.sh --case library --songs "$HOME/.local/share/etterna/Songs"
./tools/benchmark.sh --case gameplay --simfile /path/to/long-song.sm --chart 0
```

Default Quick runs binary/ELF inspection, renderer, synthetic idle, production
Autoplay gameplay, audio and cold/warm library scans. Four timed captures use
20 seconds each at fixed 120 FPS with VSync disabled; 100 short unique charts
are scanned. No keys need to be pressed. Use the normal graphical/audio session;
keep the display awake and the windows visible (no resize, minimize, overlays,
transport changes or load changes during measurements). A focus change no
longer pauses a timed unattended gameplay capture. Audio is a quiet generated
stereo tone; it is not a test of physical end-to-end latency. The idle case is
the existing synthetic event-driven renderer, not idle Library CPU/RSS.

One locked release build per invocation; build and scans have separate timeouts
and are not included in the four timed capture windows. `--seconds 10..30`,
`--library-count 1..50000`, `--output NEW_DIR` and repeatable `--case`/`--songs`
are available. Custom local charts should have at least 30 seconds of active
notes for default capture. A chart that finishes during the measurement is
rejected rather than benchmarking Results as Gameplay. Local songs are read
only; do not use a real song directory as the output directory. XDG config,
data, cache and state directories are isolated for app processes. The Cargo
build retains the user's normal build environment. No personal score DB is used.

Every run writes `report.md`, `metrics.json`, `summary.tsv`, `status.txt`,
`environment.json`/`.txt`, per-case raw capture and `resources.tsv`, and build
logs beneath a new `benchmark-output/benchmark-*` directory. `results.tar.gz` contains
reports and raw/log data but excludes fixtures, isolated config/data and library
DB files. It can still contain paths and metadata for explicitly chosen local
songs; inspect before sharing. `CAPTURED` means data passed coverage checks,
not a performance target or correctness verdict. `FAIL`, `SKIP` and `UNVERIFIED`
are explicit and cause a nonzero overall exit. A case's JSON contains its exact
command and exit/timeout state. Missing toolchain or interrupted runs still
produce an incomplete report. SIGINT/SIGTERM kill the active child group;
SIGKILL cannot be handled. Child processes that create an independent session
are outside the sampler/cleanup boundary.

Resource metrics are sampled once per second from Linux `/proc`, summed over
the spawned process group (normally includes FFmpeg). RSS can double-count
shared pages; PSS and FD availability depend on kernel permissions. Missing
values are omitted; CPU is an interval estimate in percent of one logical CPU,
and short-lived processes can be missed. Warm resource medians exclude the
first two seconds of process lifetime, not measured UI-ready time. Sampling
and capture introduce overhead; keep the same procedure when comparing runs.
Cold library means a new DB, not a flushed OS filesystem cache. Build time is
not startup time. Do not interpret synthetic renderer idle as Library idle.

Full adds real application startup with a new library DB, cached startup and
Library idle, a production-runtime scenario with eight completed unranked
sessions (pause/resume/retry/results and Profile navigation), 1K/10K/50K
synthetic catalog and SQLite score query workloads, density/skin/FPS/VSync
captures and a generated 720p30 video. Full uses 1,000 generated chart files
for library scans by default. `--cycles` controls scenario repetition.
The scale case measures real model queries and score-store queries, not full
large-scale Profile rendering or replay backfill. The scenario uses internal
runtime actions rather than real keyboard/mouse input; no player score is saved.

Soak is continuous synthetic audio with a 128-frame buffer request and a
60 FPS renderer cap, 1,800 seconds by default. `--soak-seconds 20..1800`
allows diagnostic runs; a shorter run never qualifies as the 30-minute test.
It measures software clocks and reported errors/drops, not physical latency or
hardware xruns. Startup and steady-state audio statistics are separate. All
combines Full and Soak in one build and archive. GPU utilization, automatic
historical comparison, Etterna comparison and targeted optimization are not
implemented here.

## Targeted performance captures

Use a separate run per desktop/OBS condition, with the actual graphical session
and a long enough chart/audio file to cover the full capture. Default Quick,
Full, Soak and All keep their original cases and parameters. Overrides are
explicit targeted measurements, not comparable to defaults without accounting
for the changed conditions.

```sh
SDL_VIDEO_DRIVER=wayland ./tools/benchmark.sh --case renderer --vsync --fps 0 --seconds 30
SDL_VIDEO_DRIVER=x11 ./tools/benchmark.sh --case renderer --fps 144 --no-vsync --seconds 30
./tools/benchmark.sh --case idle
./tools/benchmark.sh --case audio --buffer 128 --audio-file /path/to/audio.wav --seconds 30
./tools/benchmark.sh --case pace-vsync --case pace-60 --case pace-120 --case pace-144 \
    --simfile /path/to/long-song.sm --chart 0 --rate 1.0 --seconds 30 --conditions 'OBS off'
```

`pace-120` is targeted only; Full/All retain the original matrix. The unified
capture requires 10–30 seconds and sufficient continuous samples; a chart that
ends early fails coverage. For arbitrary or complete manual captures, use the
[developer CLI](CLI.md). Native X11 claims require an actual X11 session, not
XWayland. No audio metric is a physical latency measurement.

## Independent diagnostics

| Command (under `tools/diagnostics/`) | Scope |
| --- | --- |
| `autoplay-regression.py --songs ROOT` | Historical anomaly/control corpus; per-note regression comparisons |
| `replay-audit.py --db SCORES_DB` | Explicit read-only local score storage audit |
| `check-reference.sh msd ROWS.tsv [ETTERNA_ROOT]` | Native MinaCalc v527 MSD output |
| `check-reference.sh ssr [ETTERNA_ROOT]` | Native SSR output |
| `check-reference.sh aggregate [ETTERNA_ROOT]` | Native aggregate output |
| `reference-versions.sh` | Update reference checkout version inventory |
| `bench-feedback.sh SIMFILE CHART RATE NEW_OUTPUT_DIR [manual\|auto]` | Four feedback modes, complete chart comparison |
| `bench-noteskins.sh SIMFILE CHART RATE NEW_OUTPUT_DIR [SECONDS] [smoke\|full]` | Extended skin/presentation matrix |
| `bench-replay.sh [NEW_OUTPUT_DIR]` | Ignored release-mode journal microbenchmark |

Invoke Python diagnostics with `python3 -B`; reference probes need local Etterna
v527 (default `references/etterna`) and C++20. Oracle output is not full parity.
Diagnostic capture directories contain local chart paths; do not share blindly.
Replay audit is never called by ordinary validation and requires an explicit DB.

Historical reports may name removed scripts; they are retained as evidence of
the commands used at that time. Current entry points are in
[tools/README.md](../tools/README.md). Do not keep parallel legacy wrappers.
