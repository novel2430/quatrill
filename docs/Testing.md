# Testing and measurements

R06-R2.5: use task names, not the phase that first introduced a test.
Commands below run from the repository root. The tools require the normal Rust
and native build prerequisites in README. Use a new output directory per run;
relative output paths are relative to the repository root. No new dependency is
required. Python tools use the standard library.

## Release regression — R06-R4-A

```sh
./tools/validate.sh --songs "$HOME/.local/share/etterna/Songs"
```

Headless, unattended release gate. Runs the ordinary locked workspace tests,
locked release build of workspace binaries, existing CLI checks, Python tool
suite, both ignored FFmpeg fixtures, synthetic SM/SSC parser/MSD/autoplay and
cold/warm cache checks, real chart corpus scans (bounded to 500 files by default),
Clippy and a read-only rustfmt check. No game window, manual gameplay, Full,
Quick or Soak is launched. Build and scan time depends on the local machine.

- `--songs ROOT` is read-only and necessary for complete real-chart coverage.
  Omitting it, or testing fewer than 500 files and 500 valid 4K charts, leaves
  that stage UNVERIFIED. `--max-files N` can increase the sample limit; smaller
  values are diagnostic only. `--output NEW_DIR` selects a new output directory.
- Output includes `report.md`, `validation.json`, `status.tsv`, environment and
  release binary hashes, exact commands, per-stage exit/timeout data and logs.
  Share `results.tar.gz`; fixtures and isolated XDG directories/databases are
  excluded. Real-chart paths and diagnostic messages, plus formatting diffs,
  can appear in logs; inspect before sharing.
- Exit 0 = all required automated stages pass; 1 = required failure; 2 =
  incomplete required coverage. A failed advisory format check is still
  reported as FAIL, but does not alone block the gate. Clippy warnings are
  logged; no new blanket warning-denial or automatic formatting policy.
- All app/test XDG config, data, cache and state paths are isolated; normal
  Cargo environment is retained. Processes have timeouts and group cleanup
  (independently detached sessions are outside that boundary). No real score DB,
  configuration, Replay files, or song writes. SIGKILL cannot produce a report.
- See [feature coverage](Validation_Coverage.md) and the
  [R06 final acceptance report](../reports/v1.0.0/phase03/release-candidate-validation.md).
  Automated PASS is not final RC approval. Existing R3 performance results and
  Soak are reviewed rather than rerun; real GUI, physical inputs, backend and
  subjective acceptance are separate. The original `check.sh` remains the short
  everyday correctness entry point.

## Normal development

```sh
./tools/check.sh benchmark-output/check-local
```

This is the normal headless gate: `cargo test --locked --workspace`, the locked
application release build, and headless CLI process checks from the effective Cargo target
directory (`tools/check-cli.sh`: help, version, chart listing, exit codes, isolated analytics). Tests run once, not again per subsystem. Logs and a final status are
written to the output directory. It requires neither a display nor an audio
device and does not launch gameplay. XDG config/data/cache paths are isolated
inside the output directory. A missing tool, test failure, build failure or CLI
failure returns nonzero. It does not run ignored tests or performance captures.

For a focused edit:

```sh
cargo test --locked -p quatrill-core
cargo test --locked -p quatrill-content
cargo test --locked -p quatrill-media
cargo test --locked -p quatrill-app ui::navigation
cargo test --locked -p quatrill-app analytics::attempt
cargo test --locked -p quatrill-app game::tests
cargo test --locked -p quatrill-app -- --list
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
  general fixture framework. Individual crates are not being prepared for
  standalone crates.io publication in this round.
- Separate tests that protect different layers or edge cases even if they use
  similar inputs: e.g. core score vs replay, media PAM format vs artwork policy,
  navigation registry vs Activity restoration. Do not remove assertions just
  to reduce the test count. External process/audio/display-dependent tests must
  have an explicit entry point and document their prerequisites.

## Optional correctness checks

| Command | Scope |
| --- | --- |
| `./tools/check-media.sh [NEW_OUTPUT_DIR]` | Both ignored FFmpeg PCM and RGBA fixtures, explicitly requires FFmpeg. No audio device. |
| `./tools/check-charts.sh SONGS_ROOT [MAX_FILES]` | Bounded SM/SSC parsing, MSD and autoplay scans at 0.8x/1x/1.5x, with exit codes. Default limit 500. |
| `./tools/check-library.sh SONGS_ROOT [MORE_ROOTS ...]` | Cold/warm library scan; isolated temporary DB, warm-cache invariants and diagnostic TSVs. Optional `QUATRILL_CHECK_LIBRARY_OUTPUT` specifies a new output directory. |
| `./tools/check-reference.sh msd ROWS.tsv [ETTERNA_ROOT]` | Native Etterna v527 MSD output for chartcheck's `msd-rows` data. |
| `./tools/check-reference.sh ssr [ETTERNA_ROOT]` | Native Etterna v527 SSR output for synthetic rows. |
| `./tools/check-reference.sh aggregate [ETTERNA_ROOT]` | Native Etterna v527 aggregation output. |
| `python3 tools/replay-audit.py [--db SCORES_DB]` | Read-only audit of explicitly selected or default local score storage; opt-in, never part of ordinary checks. |

Chart and library checks build only their required headless executable. Run
`check.sh` separately for the normal gate. Reference probes print TSV for
comparison; they do not certify full parser/score parity. They require a local
Etterna v527 source tree and a C++20 compiler. Default reference root is
`references/etterna`. No real Songs files are changed by these checks.

See [CLI reference](CLI.md) for the supported command tree. All active scripts
resolve the effective Cargo target directory using `tools/lib/cargo.sh` when
invoking a release binary, except the R3-A coordinator which reads the exact
executable paths from Cargo compiler-artifact JSON; historical reports retain
their original commands.

## Unified benchmark — R06-R3-B

```sh
./tools/benchmark.sh --quick
./tools/benchmark.sh --full
./tools/benchmark.sh --soak
./tools/benchmark.sh --all
./tools/benchmark.sh --quick --label after-r2 --conditions 'OBS off; desktop idle'
./tools/benchmark.sh --case gameplay --case audio
./tools/benchmark.sh --case library --library-count 500
./tools/benchmark.sh --case library --songs "$HOME/.local/share/etterna/Songs"
./tools/benchmark.sh --case gameplay --simfile /path/to/long-song.sm --chart 0
python3 -B tools/lib/test_benchmark.py -v
python3 -B tools/lib/test_benchmark_extended.py -v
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
`--library-count 1..1000`, `--output NEW_DIR` and repeatable `--case`/`--songs`
are available. Custom local charts should have at least 30 seconds of active
notes for default capture. A chart that finishes during the measurement is
rejected rather than benchmarking Results as Gameplay. Local songs are read
only; do not use a real song directory as the output directory. XDG config,
data, cache and state directories are isolated for app processes. The Cargo
build retains the user's normal build environment. No personal score DB is used.

Every run writes `report.md`, `metrics.json`, `summary.tsv`, `status.txt`,
`environment.json`/`.txt`, per-case raw capture and `resources.tsv`, and build
logs beneath a new `benchmark-output/r06-*` directory. `results.tar.gz` contains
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
implemented here. The prior targeted scripts (including replay) stay available.

## Legacy short smoke capture (not a correctness gate)

Quick Benchmark already covers these renderer/gameplay paths. Do not require
a duplicate run on the same backend for RC acceptance. For another backend,
use targeted benchmark cases in that graphical session, e.g.:

```sh
SDL_VIDEO_DRIVER=wayland ./tools/benchmark.sh --case renderer --case gameplay --label wayland-rc
```

The legacy script remains available until the R07 tool/caller audit. A clean
installed-package smoke test is a distinct release task.

```sh
./tools/smoke.sh benchmark-output/smoke-local
```

Builds the locked application and uses the same deterministic 32-second
synthetic SM/WAV fixture, 120 FPS cap, renderer and gameplay captures (20 seconds
apiece) as the former R06 baseline. Keep the window focused and desktop/OBS
conditions unchanged. No manual key presses. Uses isolated XDG paths, preserves
raw captures and summaries, checks capture coverage, and writes
`short-summary.tsv`. Requires a graphical session, audio device, FFmpeg and
`timeout`. No Workspace tests are run by this command. Successful status is
`CAPTURED`, not performance acceptance. Capture quality failure is nonzero.

## Existing performance tools (R3 will consolidate these further)

| Command | Scope |
| --- | --- |
| `./tools/bench.sh [auto\|wayland\|x11] [FPS] [SECONDS] [vsync\|no-vsync\|idle]` | Existing renderer measurement. |
| `./tools/bench-audio.sh [default\|128\|256\|512] [SECONDS] [AUDIO]` | Existing device buffer/audio timing measurement. |
| `./tools/bench-feedback.sh SIMFILE CHART RATE NEW_OUTPUT_DIR [manual\|auto]` | Four feedback modes; autoplay checks judgment/score equality. Manual mode requires the operator. |
| `./tools/bench-pacing.sh SIMFILE CHART RATE NEW_OUTPUT_DIR [SECONDS]` | VSync vs fixed FPS. Run separately for each desktop/OBS condition. |
| `./tools/bench-noteskins.sh SIMFILE CHART RATE NEW_OUTPUT_DIR [SECONDS] [smoke\|full]` | Existing NoteSkin and presentation factor comparisons. |
| `./tools/bench-replay.sh [NEW_OUTPUT_DIR]` | Ignored release-only synthetic journal benchmark, including score/judgment equivalence. No personal DB access. |

`tools/summarize.py` and `tools/summarize-audio.py` remain the capture summarizers.
The older specialized benchmarks retain their existing scenario definitions and
legacy CLI flags until R2.5-B/R3. Some still assume the default target directory;
`check.sh`, `check-library.sh`, `check-charts.sh` and `smoke.sh` resolve the actual
Cargo target directory. Capture measurements are software estimates, not
hardware latency or verified hardware xruns. Manual acceptance remains separate.

## Historical script migration

Reports are immutable historical records and may use the old command names.
The following replacements cover their active capabilities. The phase-named
scripts are removed rather than kept as parallel entry points.

| Former entry | Current replacement |
| --- | --- |
| `phase1-check.sh` | `check.sh` + `check-charts.sh` |
| `phase2-r01-check.sh` | `check.sh` + `check-library.sh` |
| `phase2-r02-check.sh` | `check.sh` + optional `check-media.sh` |
| `phase2-r05-check.sh` | `bench-feedback.sh` |
| `phase2-r09-check.sh` | `bench-pacing.sh` |
| `phase3-r01-check.sh` | `check.sh` + `bench-replay.sh` + optional `replay-audit.py` |
| `phase3-r03-check.sh` | `check.sh` |
| `phase3-r04-check.sh` | `check.sh` (or targeted `ui::navigation` test) |
| `phase3-r05-r6-check.sh` | `check.sh` |
| `phase3-r05-r6-bench.sh` | `bench-noteskins.sh` |
| `phase3-r06-r1-baseline.sh` | `check.sh` and, only if capture is wanted, `smoke.sh` |

Historical result files and reports are retained. In particular, previously
collected benchmark data should not be overwritten or used as test fixtures.
