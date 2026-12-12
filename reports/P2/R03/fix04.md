# P2-R03 Fix 04 — Compact NoteField

- Hide lane key legends in production gameplay, for either scroll direction. The diagnostic lab retains them; input bindings are unchanged.
- Default field width is 36% of viewport width (previously 43%). Settings retains the existing 25–55% range and respects saved values. Existing installations with a saved width can set NoteField width to 0.36 in Settings; Reset gameplay defaults also changes it but resets unrelated gameplay settings.
- Keep Fix 03 receptor-to-feedback spacing based on viewport width rather than the new narrower field. Feedback text sizes continue to scale with field width. No scoring, timing or scroll speed changes.

Git patch verification only; Rust and visual validation remain local.
