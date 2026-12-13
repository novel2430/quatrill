# Chart History — Score Progression

R05-R5 supplemental UI item, based on the final NoteSkin width fix. No schema, score, replay or skin changes.

- Uses the existing filtered lightweight history summaries. Chronological attempt positions are sorted by `(played_at, id)`; curves never connect different rate keys or engine versions. Mixed groups share an attempt axis, with a tooltip identifying each record's group. Single-record groups are points, not fabricated lines.
- Bottom chart uses the full content width and reserves 40% of the height below the history table header. Minimum chart size 300 × 168 pt, plus 12 pt gap. The title has extra breathing room, and only numeric attempt ticks remain below the plot (no explanatory footer). Preserve at least two 54 pt list rows; hide the plot when its minimum would exceed 45% of the remaining area. Zero or one finite filtered record hides the entire chart and restores the list height.
- Theme colors, adaptive Wife3 axis (at least five percentage points, including negative scores), comparable PB dashed line, first-to-last percentage-point change only for a single series. Hover shows attempt, rate, engine, score, grade, combo and date. Click dispatches the existing history Details action; keyboard navigation stays in the virtualized table.
- Added tests for layout, score range, chronological ordering and series separation. No extra dependencies. Rust toolchain absent in the delivery environment, so compile and interactive behavior are not verified here.
