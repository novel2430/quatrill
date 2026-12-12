# P2-R02 Fix 13 — Scroll fade and deprecated API

Disable egui ScrollArea edge fades globally in QDS (`scroll.fade.strength = 0.0`), including built-in and custom themes. Scrollbars, clipping, keyboard navigation and Fix 12 ensure-visible behavior remain unchanged. Replace the deprecated Context::available_rect with Context::content_rect when constructing the shared root UI, before laying out panels.

Validation: reconstructed Fix 12 baseline, checked patch application and whitespace. Rust compilation and visual verification remain local acceptance tasks. The user reported all four Fix 12 scroll tests passing. No new dependencies.
