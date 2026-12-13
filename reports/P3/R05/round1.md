# P3-R05-R1 — Cross-Pack Fuzzy Search

## Scope

Baseline: user-supplied `quatrill-current(4).zip` (completed P3-R04).
No matcher, persistence schema, media/score handling, or navigation framework changes.

- A nonblank query searches all indexed Packs and Songs roots in normal browsing.
- Favorites and Recently played retain chart-level membership filters across roots.
- Clearing the query (including whitespace-only input) restores the currently selected browsing scope, without mutating its Pack/root during search.
- Explicit Pack/collection selection while a query is active changes the browsing scope, not the query. Normal Pack-to-Pack switching retains all-pack search; collection changes immediately restrict the results.
- Keep Nucleo fields/scoring, deterministic ordering, chart grouping by `(root, pack, song)`, and MSD/rate/sort semantics.
- Search result rows display Pack on a separate muted line, with root path on hover. Existing row height, viewport calculation, cursor IDs, and search Enter/Escape behavior remain unchanged.
- No attempt to restore a separate pre-search chart selection or scroll snapshot; existing selection reconciliation applies. Go to song uses the canonical All songs scope.

## Automated checks

`cargo test --locked -p quatrill-app ui::model::query_tests`

New tests cover cross-root/pack identity, clearing and whitespace, no matches, collection membership, and the rate/MSD and sort filters. Existing scope test updated for the new semantics.

## Manual acceptance

1. Select a small Pack, search a title exclusive to a different Pack/root, and confirm it appears with the correct source Pack. The original Pack remains selected.
2. Confirm with Enter, use j/k, preview, and open the selected chart; Escape while editing retains the live query.
3. Test a nonexistent query; Enter remains on Search. Clear via button or delete the text, including whitespace-only input; verify normal Pack browsing returns.
4. Search Favorites and Recently played; no nonmembers should appear. Switch between Collections and Packs with a query active, verify the effective scope label and clear behavior.
5. Try MSD min/max, Music Rate and all Sort modes with the query active. Check duplicates in separate roots (hover to distinguish), narrow panes, and long metadata.
6. Compare search typing latency with a full library; verify existing virtual scrolling and selection behavior. Check Go to song from Recorded Results.

## Validation limits

Source and patch checks only in the development container: no Rust toolchain available. Unit tests, compilation, visual verification and latency measurements require the target environment.
