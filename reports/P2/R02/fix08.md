# P2-R02 Fix 08 — Header and primary action alignment

- Remove the successful looping preview status; keep loading and failure diagnostics. Empty status does not allocate a label. Clear loading when the current decode finishes, without overwriting artwork failures on successful audio open.
- Replace the space-padded song-list header with a fixed header painted using the same horizontal anchors as the first visible virtualized row, with the scroll content rectangle as fallback. Preserve the header when filtering to zero songs.
- Center the native primary button label using two equally growing egui atoms, preserving existing button behavior, theme, and dimensions.
- No new dependencies or data changes. Patch checked against reconstructed Fix 07; Rust compilation and GUI rendering remain to be tested locally (no Rust toolchain here).
