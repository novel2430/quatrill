# P2-R02 Fix 04 — Responsive chart details

Base: R02 + Fix 01 + Fix 02 + Fix 03. No dependency, database, preference, audio or gameplay changes.

- Replace the stacked MSD/notes/duration/BPM labels with equal-width metric cells. At normal panel width use 2×2, at >=552 logical content points (8-point gap) use four columns, and at <272 points use one column. Fixed-size clipped rendering and tooltips prevent long values from widening the panel.
- Rename CHARTS to DIFFICULTY. Present all available charts as two-line, square selectable tiles (difficulty / original meter, then overall MSD); wrap to 1–4 columns at 112-point nominal minimum width. Keep original chart order and identity, including duplicate difficulty names; h/l navigation remains unchanged. Selection and hover styling use existing QDS colors.
- Duration uses m:ss, rounded to whole seconds after rate adjustment, preserving the existing chart extent semantics (last note or hold end, not audio length). BPM remains the original 1.0x simfile BPM/range, clarified by tooltip. Chart-specific actions use newly selected chart in the click frame.
- Keep existing draggable split view and persisted widths. No database refresh required.

Verification: git diff/apply checks and arithmetic spot checks. Added Rust tests for time formatting and responsive column boundaries. Rust compiler unavailable here; cargo check/test, actual font clipping, selection, resizing and theme behavior need local verification.
