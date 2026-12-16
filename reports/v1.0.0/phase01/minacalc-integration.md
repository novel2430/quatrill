# MinaCalc difficulty integration

> Quatrill v1.0.0 development cycle · Phase 01 · Historical engineering record.

## Outcome
Pin `minacalc-rs` and `minacalc-sys` 527.1.0; check native calculator algorithm version 527. Build C++20 with bindgen/libclang; keep native calculations in Content, reuse one calculator per worker/thread, never call FFI on realtime threads.

Serialize judgable nonempty rows, with only Tap/Hold/Roll heads as lane mask bits; a non-press nonempty row may still set the time origin. Exclude tails, mines, lifts, fakes and nonjudgable notes from masks. Use RSSP time, cast elapsed time to f32 before subtraction, do not preapply rate; reject distinct non-increasing float times rather than merge them. Cache/return the 14 × 8 native MSD table (0.7–2.0 rates); interpolate/extrapolate per Etterna, solver goal 0.93. Retain legitimate native zero values separately from unavailable ratings.

## Reference evidence
- Native C++ Etterna and binding probes on 256 synthetic rows (125 ms spacing, repeating masks 1,2,4,8,3,4,1,10) matched all 112 values to eight printed decimals; 1x Overall 14.20149708. Committed synthetic fixture uses absolute tolerance 0.005.
- A second exported real-chart note stream (446 eligible rows) matched 112 values at the same precision. This compared shared serialized input, not independent Etterna parsing or the Rust adapter. Rust FFI tests were not executed in the initial delivery environment.

See `crates/content/tests/fixtures/` and `tools/etterna-msd-reference.sh` for reference artifacts. Phase 03 adds SSR and player aggregation; final validation confirms internal corpus coverage, not universal Etterna parity.
