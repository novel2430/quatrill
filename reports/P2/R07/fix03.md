# R07 Fix 03 — Results preview

Run `QUATRILL_DEBUG_RESULTS=1 cargo run --release -p quatrill-app` and select a chart normally. Results are generated immediately with the real judgment engine and deterministic synthetic input, without audio/video initialization or saving a score. The banner, selected theme and read-only history remain real. Esc returns to the library. Retry is hidden in preview mode. Capture and exit-on-complete runs are unaffected. The existing Fix 02 width threshold regression assertion is updated from 720 to 760 points.
