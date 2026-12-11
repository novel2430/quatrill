# P1-R05 — MinaCalc integration

Status: source delivery, native calculator smoke/parity tests passed; Rust compilation, actual SM/SSC adapter and GUI validation pending. Based on user-provided `rhythm-current(2).zip` and `minacalc-rs-source.zip`.

## Decisions
- Pin registry versions `minacalc-rs = =527.1.0`, `minacalc-sys = =527.1.0`. The uploaded reference source has the same version; the published package has not been byte-for-byte compared to the ZIP. Cargo.lock is intentionally updated by Cargo locally, not fabricated. Native code is built with C++20, bindgen/libclang and Git by the upstream build script. No changes to RSSP vendor or runtime audio/render/judgment behavior. Remove the old Mixer constructor dead-code warning by compiling it only in tests.
- Implement `difficulty` in quatrill-content, independent of SDL/CPAL; use one calculator per calling thread, reuse it in headless corpus scan. No FFI on realtime threads. `Calculator::new` checks actual algorithm version 527.
- `NoteData::SerializeNoteData2` and `TapNote::IsNote`: take judgable nonempty rows (including non-tap-only rows as possible time origin), build one mask per row, only Tap/Hold/Roll heads included. Do not include tails, mines, lifts, explicit fakes or nonjudgable notes as mask bits. Use RSSP timing directly, cast elapsed time to f32 before subtraction as Etterna does; never preapply rate. Distinct rows with non-increasing float times return unavailable instead of merging. Exact original nonempty row preservation (e.g. auto keysounds) and float timing parity are not established.
- `Steps::GetMSD`: use the native table of 14 rates 0.7 through 2.0, all 8 skillsets; interpolate between tenths, extrapolate below 0.7/above 2.0 by Etterna's rule. Standard MSD solver goal 0.93. No SSR calculation.
- For future cache: chart content/identity, timing, MinaCalc version, serialization version (1), config/defaults. Persistent cache belongs to Phase 2. Native all-zero scores (short chart or internal skip) are retained and counted separately; zero does not certify a valid rating on a dense/pathological chart.

## Actual tests in delivery environment
- Built native C++ `API.cpp`, `Guarded.cpp`, `MinaCalc.cpp` from provided minacalc-sys source with its configurable-calc patch, g++ C++20/O2/NDEBUG/STANDALONE_CALC. Version reported 527.
- Built standalone C++ oracle from supplied Etterna source; unguarded disk parameter loader call removed from temporary standalone translation unit only. Both default calculator implementations report 527.
- Synthetic input: 256 rows, row times i*0.125 sec, masks repeating 1,2,4,8,3,4,1,10. 14×8 comparisons: all exact to 8 printed decimal places. At 1.0x overall 14.20149708. Golden table stored under crates/content/tests/fixtures; Rust test compares with absolute tolerance 0.005 (not a strict display-rounding assertion). Test remains unexecuted until local cargo test.
- Previous real-chart `notes.tsv`: 446 eligible tap/head rows, masks grouped by row, origin from first judgable nonempty row, float seconds derived from exported microseconds. Both C++ calculators produced identical 112 values to 8 printed decimals. 1.0x values: 8.73499870, 6.90000010, 5.22000027, 4.10000086, 7.45943689, 4.98000050, 2.60855007, 8.73499870. Not a native Etterna SM/SSC parse or a Rust adapter result. R05 actual app values may differ because the adapter uses unrounded RSSP times.
- No Rust toolchain in this environment; compile/test and UI still pending. The native probe is not a substitute for Rust FFI validation.

## Local initial validation
- [ ] `cargo test -p quatrill-content` passes (row serialization, time origin, chord grouping, invalid timing, rates, native golden, reuse).
- [ ] `cargo build --workspace && cargo test --workspace`.
- [ ] `chartcheck msd "$SM_FILE" 0 all` prints 14 rows and 8 finite values.
- [ ] `chartcheck msd-rows "$SM_FILE" 0 > msd-rows.tsv`.
- [ ] Optional same-input native comparison: `bash tools/etterna-msd-reference.sh msd-rows.tsv references/etterna > etterna-msd.tsv`.
- [ ] Start familiar chart at 1.0 and 1.2 rates; check console/HUD and actual play.
- [ ] Small scan: `chartcheck scan-msd "$HOME/.local/share/etterna/Songs" 50`; report zeros and errors separately.
- [ ] Later R06: real Etterna parser/Timing/score parity, larger corpus and performance/long-run tests.

Audio feedback tuning remains in P2-R04/R05, unchanged here.
