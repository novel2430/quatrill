# R05-R6.5-r2 — Profile UI & Activity Dashboard

## Scope
- Library toolbar Profile entry, PageStack back, shared Vim/normal routing, per-tab scroll and stable controls. Only Overview and Activity are available. SSR, Patterns, Timing, progression are later rounds; Difficulty Frontier excluded.
- Overview: play time, attempts, charts, best combo, active days, judged heads, daily stacked bars and outcome donut. Activity: selectable calendar, daily/weekly/monthly time bars, outcome donut, MSD/rate distributions and top eight pack names with remaining total.
- Theme-aware Painter charts; no new crate, no schema migration, no edits to score or gameplay persistence. Query snapshot cached on entry, range switch, explicit Reload, library refresh or session return. External writes and date rollover while remaining on the page require Reload. Aggregation is synchronous on these boundaries, not per frame; long-history UI latency has not been measured.

## Definitions
- Local dates via SQLite localtime on each original timestamp (including historical DST); dates select inclusive 7/30/90 local days including today, All through today. One attempt belongs to its start date; legacy score to completion date; no splitting across midnight. CLI r1 UTC output unchanged.
- Tracked ended attempts only in completion-rate denominator, including interruptions. Legacy completions are separate, as are in-progress attempts. Active days count dates with any attempt; current streak allows yesterday when today has no play, clipped to selected range.
- Linked scores excluded before date filtering; orphan attempt with matching score attempt_key excluded as in r1. Legacy duration from available chart metadata and rate, not measured. Unknowns remain explicit. Pack labels inferred from current library for legacy only; missing/conflicting pack names go to Unknown pack. Same named packs are combined. Rate rounded to nearest tenth for distribution; MSD is saved score/attempt value, not recalculated.
- Calendar uses up to 26 most recent weeks within selected range (fewer on narrow screens); zero days are explicit, slash indicates unknown duration or a zero-time attempt. Date selection displays a summary, not a score list. Time chart uses at most 90 latest selected-period buckets, truncation labeled. Weekly buckets start Monday, monthly use Gregorian calendar. All totals use entire selected range. Date-range and granularity control, category scroll retained for current application session; no new persistent preferences. Shared page focus, not separately persisted per category.

## Verification
- Source SQL executed against fixture with cross-midnight linked score, legacy missing chart, fallback match, and retry; verified 4 time zones and denied judgment payload reads. Gregorian day/date and Monday alignment checked for 20,003 values against Python datetime. Rust tests added for dedup, buckets, axes, stable nav IDs and reload state. Rust compiler/SDL runtime unavailable; no claim of successful build or actual screenshots.
- Patch verification performed on r1 post-image with strict whitespace and exact forward/reverse trees. No changes to core/media/feedback/replay/schema. Visual parameters, narrow/wide layouts and keyboard navigation need local acceptance.

## Overview layout follow-up
- Daily Play Time and Attempt Breakdown share one top-aligned row when space permits. Reserve the original 160pt donut and measured legend width; the remaining width belongs to the time chart, with a 280pt minimum and 16pt gap. Below that threshold retain vertical stacking. Chart heights, colors, data and Activity layout unchanged.
- Remove the long bottom methodology paragraph from Overview only; retain it in Activity. Unknown-time warnings and chart legends remain.
- Layout arithmetic regression added. Actual egui sizing and visual acceptance require local execution.

## Attempt breakdown follow-up
- Remove the completion-rate label and its denominator caption from the shared outcome chart (Overview and Activity). Keep all six outcome counts, donut size and colors unchanged. Measure only visible legend rows for the Overview column. No changes to stored records or outcome aggregation.

## Overview chart alignment follow-up
- Attempt Breakdown moves to the left; Daily Play Time fills the remaining width on the right. The donut and its legend keep their dimensions. Measure the outcome body after layout and use the same height for the time bars plus their compact single-row legend and spacing. Keep the standard Activity chart height and layout. In narrow windows stack outcomes first.
- The limited-bucket hint is moved into the aligned time chart's hover text, not a permanent caption that would disrupt the alignment. Added height arithmetic coverage; actual egui visual alignment requires local execution.

## Overview chart breathing room follow-up
- Increase only the horizontal separation between the two charts from 16pt to 48pt, reducing the time chart width by 32pt. Keep the previous inner widget spacing, measured outcome width, shared body height and 280pt minimum time chart width. Stack vertically if the wider gap would make the time chart too narrow. Activity is unchanged.

## Activity top-row follow-up
- Place Activity Calendar on the left and Attempt Outcomes on the right, with the same 48pt separation and measured outcome width as Overview. Match the calendar grid and selected-day detail to the measured outcome body, keeping square cells and falling back to vertical stacking when narrow. Very large wrapped summaries may require extra height.
- Remove the calendar range/legend caption and visible streak line; keep individual day tooltips, selected-day detail and streak counts on hover over the selected date. No changes to Activity data, other charts, or Overview.

## Activity compact row follow-up
- Keep the calendar and outcome chart in one left-aligned group with a 48pt gap. The calendar requests 200pt minimum (or the measured heading width if larger) and 12pt per displayed week plus the label gutter, capped by available width. Spare page width remains outside the group. Keep measured height alignment, original donut size, existing narrow-window fallback, and selected-day detail. Overview and analytics are unchanged.

## Activity fixed calendar cells follow-up
- Increase only the Activity gap from 48pt to 72pt. Freeze the previously adaptive calendar grid at 10pt squares with 2pt spacing (12pt pitch, based on the previous per-week width allowance; actual prior 7D cell size varied with the measured body and summary). Retain the 7D column width as the base; each additional displayed week adds one pitch. Outcomes follows the growing calendar rather than the page edge.
- Keep the 26-week display limit, all day interactions, and measured outcome-body alignment where the fixed grid and summary fit. Narrow windows stack and use horizontal scrolling for the calendar instead of reducing cell sizes or dropping more weeks. Overview unchanged.
