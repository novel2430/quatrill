# P2-R02 Fix 03 — Resizable Library split view

Base: R02 + Fix 01 + Fix 02. No new dependencies, database changes, or gameplay changes.

- Enable native egui 0.34.3 horizontal resize on both vertical panel boundaries. The center fills the remaining area. Keep header and footer content-sized.
- Default pack/detail widths are 23%/35% of available width (capped at 360/560 logical points). At 1200 points the nominal layout is 276/504/420. Previously 216/624/360.
- Bounds reserve room for the song list and scale down on narrow windows. Left resize reserves the right panel's last preferred width where feasible. Right resize uses the actual remaining width. Native layout/content minimums can still affect the rendered bounds on very narrow windows.
- Use a six-point grab radius on each side of the one-point separator and existing theme colors. Native cursor output depends on the SDL integration.
- Persist last panel widths for windows >=800 logical points in existing library-ui.toml through normal preference saves (including play and normal exit); avoid per-frame disk writes. Older preferences remain readable. No manual database reset is needed.
- Tests added for default widths, bounds, invalid saved widths, and TOML compatibility.

Verification: source API checked against egui 0.34.3, git diff/apply checks and arithmetic checks. Rust compiler not available in this environment; GUI drag, cursor, persistence and cargo tests remain local acceptance tasks.
