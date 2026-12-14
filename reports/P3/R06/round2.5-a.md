# R06-R2.5-A — Test consolidation

Baseline: user-supplied `quatrill-current(9).zip`, archive comment
`dd3adfeab355995525dcde106e94ed81e43657c3`. R2-D automated and short
performance checks passed locally before this change. No CLI or gameplay-rule
change is part of A; Life is explicitly deferred. R2.5-B owns CLI redesign.

## Audit and implementation

The primary redundancy was in the historical shell checks: repeated workspace
tests, repeated application builds, and the optional capture nested inside a
historically named check. Similar Rust tests generally protect different layers
or edge cases. There is no test-count reduction target.

| Contract | Decision |
| --- | --- |
| Core timing, deterministic judgment, score, autoplay | Retain. |
| Content parser, MinaCalc goldens, cache scan, local resource resolution | Retain. |
| Replay encoding, verification, seek, rate/cadence, retry | Retain. The opt-in journal benchmark has an explicit performance entry point. |
| Audio/decoder/mixer, worker/texture lifecycle | Retain. FFmpeg fixtures remain opt-in; shared temporary filesystem fixture replaces PID-only filenames. |
| Activity navigation, library virtual rows, editing and restoration | Retain different layer contracts; extract large suites without changing module names. |
| QDS, NoteSkin, chart geometry, settings and old configuration | Retain geometry and compatibility assertions. Extract large suites. |
| Analytics, cache payloads, database failures | Retain. Use isolated RAII test directories for real SQLite integration fixtures. |
| Historic shell check duplication | Remove/rename 11 phase-named entries, migrate still-useful capabilities to task-named tools. |

22 large or related test modules are extracted from 13 App files (game, replay,
feedback, calibration, render, circle skin, scores, Activity, Gameplay, Model,
Navigation Controller, Preview and Settings Navigation). Their owning module
and full test paths stay intact. A small test-only `test_support` module shares
the row-zero note constructor between Game and Replay. Workspace test-only
`tests/support/temp_dir.rs` is included via explicit paths by App, Content,
Media and the Content library integration test. Exclusive creation avoids stale
path reuse; RAII cleanup is best-effort on drop/unwind, not guaranteed after
process abort. No Cargo dev-dependency or runtime dependency added. The shared
fixture assumes workspace checkout; individual crates.io packaging is not in
scope.

All original Rust test declarations were retained. After inspection, no Rust
assertion set was removed solely for appearing similar. This deliberately
prioritizes known coverage over speculative deletion without a compiler or a
coverage/mutation run. New test: distinct temporary directories and cleanup.

## Tool migration

`tools/check.sh` is the normal gate: workspace tests once, locked App release
build, then actual binary `--help` (via Cargo metadata target directory).
Isolated XDG paths, logs, and nonzero failure status. It does not launch the game.
`tools/check-media.sh` requires FFmpeg and runs the two ignored integration
fixtures, checking that both actually executed. `tools/check-charts.sh` and
`tools/check-library.sh` retain the bounded real-chart and isolated cold/warm
cache checks, without rerunning the normal workspace suite. Reference probes
are available via `tools/check-reference.sh` (MSD, SSR, aggregation); they
produce oracle TSVs and do not independently certify full parity.

`tools/smoke.sh` retains the exact synthetic SM/WAV/options, 120 FPS and two
20-second captures used by the old baseline. It runs only a locked release
build and capture, never the correctness suite. Existing capture quality
conditions are retained; missing FPS or audio summary coverage is rejected
explicitly. The new status is CAPTURED, not a performance acceptance verdict.
The existing renderer/audio, feedback, pacing, NoteSkin and replay benchmarks
remain explicit opt-in tools; R3 will consolidate them further. Historical
reports and collected TSVs are not deleted. `docs/Testing.md` maps all 11 old
phase-named scripts and records their task-named replacements and usage.

## Source inventory

Physical lines include comments and blank lines. Test-only includes files under
crate tests, external test modules, the shared fixture, and inline cfg(test)
items/declarations. The remaining lines are production-side source and spacing,
not a logical statement count. Vendor and non-Rust files excluded.

| Metric | R2-D | R2.5-A |
| --- | ---: | ---: |
| Rust files (including workspace support) | 115 | 139 |
| Total physical Rust lines | 18526 | 18562 |
| Test-only physical lines | 4418 | 4454 |
| Production-side lines incl. spacing | 14108 | 14108 |
| Test declarations | 422 | 423 |
| Ignored declarations | 3 | 3 |

Static comparison of the lexical token streams after removing cfg(test) items
confirmed identical production tokens for all 111 mixed/production files.
Unmodified extracted test bodies also match their original token streams.
This is not Rust type checking or a runtime equivalence proof. Original test
names retained; the three ignored cases remain the two FFmpeg fixtures and the
journal benchmark. No Cargo.lock, replay, data schema, scoring, UI, CLI argument
or runtime behavior change is intended.

## Verification and limits

- All Bash scripts pass syntax checking. The new normal gate was exercised with
  mocked Cargo/rustc and executable, including success, duplicate output refusal,
  failed tests and failed build. CLI help does not run after failed build.
- The media gate was exercised with mocked successful and zero-match test
  output; it rejects a zero-match run.
- The smoke shell flow generated both mock capture datasets. The extended mock
  harness was interrupted by the execution time limit during the final
  summarization, so the real Python summarizers and capture-quality gate were
  subsequently exercised directly with the same synthetic files: valid input
  produced the expected 120 FPS TSV, truncated input was rejected. No real SDL,
  CPAL or gameplay capture was run. Other renamed specialist commands were
  checked statically; their real data execution is optional local verification.
- Static Rust delimiter checking, source inventory and production token equality
  passed; this is not a compiler or a test coverage measurement.
- Rust/Cargo unavailable in delivery environment. All 423 test declarations,
  actual release build, actual CLI help and FFmpeg integration execution remain
  to be verified on the development machine. No real benchmark is required for
  this test-only refactor; it can be exercised on request or in R2.5-B/R3.

## Local acceptance

```sh
./tools/check.sh benchmark-output/r06-r25-a
./tools/check-media.sh benchmark-output/r06-r25-a-media
# Optional: validates the renamed capture entry, not a new performance gate.
./tools/smoke.sh benchmark-output/r06-r25-a-smoke
```

No manual gameplay/UI acceptance is required in A. R2.5-B will change CLI
commands and update all active tools together. No additional A subround is
planned; any local compile issue should be fixed in an incremental patch.
