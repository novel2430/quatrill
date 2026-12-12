# P2-R02 Fix 12 — Stable song-list scrolling

Baseline: Fix 11. Keyboard navigation used an unbounded 35%-viewport anchor, even when the selected row was already visible. egui 0.34.3 consumes the explicit offset before laying out virtual rows and clamps its stored offset later. This is a plausible cause of the reported bottom-of-list jumping; it has not been reproduced on SDL3 here.

Use the committed ScrollArea offset, retain it when a row is visible, otherwise reveal the nearest edge, and clamp to the list's extent before drawing. The song list explicitly uses zero content margin (the existing default) and a 64-point minimum viewport (the existing egui default). Mouse scrolling and virtualized rows remain intact. The 0.5-point tolerance avoids unnecessary corrections for fractional rounding. Empty filter results invalidate the remembered offset. No changes to the cache, selection rules, media, or gameplay.

Validation: pure Rust unit tests added for bottom navigation, nearest-edge scrolling, short lists, initial selection and fractional viewport resizing. Python arithmetic checks and git patch application checks performed separately; Rust/SDL3 execution unavailable in this environment. Verify with j/k at the end, PageUp/PageDown, Home/End, wheel and scrollbar, search and resizing.
