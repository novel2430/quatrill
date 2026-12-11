# P1-R03 — Simfile & Timing, first delivery

Status: source delivery; compile and runtime validation pending. R02 long-run test deferred to P1 integration.

## Scope
- RSSP core 0.4.292 (supplied snapshot) vendored, MIT license retained. Reference repositories remain optional and ignored. Upstream source unchanged; standalone manifest only; tests from upstream are not vendored. Cargo resolves memchr from crates.io.
- Extract SM/SSC sections, filter dance-single, parse resolved rows/events and compile source-audio microseconds. RSSP supplies split timing, BPM, stop, delay, warp, fake, speed and scroll timing data and legacy conversion. Native notes retain row, lane, head/tail time, kind, judgability and optional keysound index. The runtime does not play keysounds.
- C-style note rendering with time-based visibility index, hold/roll bodies, mines/lifts and dim nonjudgable objects. Actual song clock from R02; no score or judgment. Negative-time notes and chart end beyond audio need later transport work. No pre-roll or calibration. X-mod/display speed/scroll behavior not yet rendered; timing data retained. Rate slider uses requested rate for visual spacing; clock remains authoritative for hit position.
- Chart load uses #MUSIC with optional override; relative paths supported. No case-insensitive asset fallback. Default requested buffer for chart mode is 128; explicit --buffer overrides, no auto fallback yet. Synthetic modes retain R01/R02 behavior.
- Parser inherits RSSP's normalization and repair policy (e.g. invalid hold removal); success is not full Etterna parity.

## Commands
```sh
cargo build --workspace
cargo test --workspace
cargo run --release -p quatrill-content --bin chartcheck -- list /path/chart.sm
cargo run --release -p quatrill-content --bin chartcheck -- dump /path/chart.sm 0
cargo run --release -p quatrill-app -- --simfile /path/chart.sm --chart 0 --buffer 128
cargo run --release -p quatrill-content --bin chartcheck -- scan /path/Songs 500 > r03-scan.tsv 2> r03-scan.log
```
Indices are zero-based among dance-single charts only. Scan limit is files, not charts; .sm and .ssc count separately. Output includes failure details on stderr. Corpus scanner does not open audio files or verify audio assets.

## Acceptance
- [ ] Workspace build/test (synthetic expected-timing tests)
- [ ] Existing R01 and R02 modes still run
- [ ] Real SM and SSC songs render in sync (select chart indices)
- [ ] Hold/roll/mine/lift/fake display and reverse work
- [ ] Pause/restart/rate function with real chart
- [ ] Scan >=500 files or all available, inspect errors and skipped non-4K
- [ ] Compare exported TSV to independent Etterna outputs, <=1 ms hit/tail time on legal in-scope charts; note counts and types match
- [ ] X-mod scroll/speed presentation and pre-roll integration in subsequent work

No Rust toolchain available in authoring environment; git apply and TOML structure checks are not compilation or parity results. Uploaded project snapshot had R01 app files but R02 media; optional restore patch only restores two app files from previously delivered R02 patch if needed.
