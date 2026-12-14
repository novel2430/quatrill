# R06-R2-A — Unified QDS & Navigation

## Baseline and scope

Based on the exact `quatrill-current(8).zip` R1-F snapshot (264 files). All baseline file bytes matched the temporary Git HEAD. This round moves shared presentation code into QDS and consolidates navigation registration without changing Runtime, Activity Stack, Core, Content, Media, score persistence or dependencies.

## Implementation

- `ui/qds/`: theme, tokens, icons, widgets, controls, layout, metric, table, header, toast and judgment. Deleted the old top-level theme/widgets/header/icons/toast modules and Settings-only components module; all call sites migrated. Existing theme values and customization format retained. Native egui controls remain where their behavior differs (e.g. Settings numeric editors); no new widget framework.
- Metrics: regular and compact cards use a common function; Scores and Chart History use a shared inline metric; Library and Calibration share fixed metric painter with explicit presentation variants. Overview retains its explicitly placed grid, with its painter now in QDS. Page-owned responsive layouts retained.
- Tables: shared normalized cells, separators, clipping and right-to-left metric column allocator. Scores, Chart History, Skills, Patterns and Timing use those primitives. Virtualized row iteration and per-page column visibility remain local.
- Navigation: new `navigation::Surface<A>` owns frame registration, row construction, mouse gesture observation, and registry construction. Both `Menu<A>` and Library's adapter use this implementation. Supports more than one logical provider, explicit group ordering, and optional empty group slots to preserve Library fallback semantics. Existing Library edit, scrolling and selection state stays local. `NavFrame` and command policy unchanged.
- Judgment: shared head ordering, labels, HUD colors, profile contrast palettes and Results theme colors. W5's display label becomes Boo in Patterns (was Bad). Gameplay and Results retain their existing colors. The Settings preview retains its existing sample color pending R2-C. No scoring or serialized enum changes.

## Verification

Six new tests: head order/labels and palettes; fixed metric geometry; metric columns and narrow cell clipping; multi-provider navigation and frame reset. All pre-existing named tests retained. Existing tests were moved with their implementations and updated for shared paths. Rust source declarations: 394 -> 400 `#[test]` markers, 100 -> 107 files, 17,923 -> 18,074 lines (including tests). This is a structural consolidation, not a net LOC reduction; production and test LOC not separately measured here. No changes to Cargo.toml or Cargo.lock.

Static checks: exact ZIP baseline comparison, lexical delimiter balance for 49 changed/new Rust files, old module path scan, Git whitespace check, and independent forward/reverse patch verification. These are not a Rust build or execution. Cargo/Rustc unavailable in this environment. Local tests and UI acceptance are required.

## Local acceptance

```
git apply --check ~/Downloads/quatrill-p3-r06-r2-a.patch
git apply ~/Downloads/quatrill-p3-r06-r2-a.patch
./tools/phase3-r06-r1-baseline.sh benchmark-output/r06-r2-a
```

No `--capture` required for this round. Briefly check Library search, pack/song selection, Vim group cycling and numeric edits, Settings theme switching, and Scores/History/Profile metric/table layouts. Chart migration (including cross-profile chart-specific helpers) and Results composition are R2-B; native NoteField rendering is R2-C; statistics/search are R2-D. No claim of pixel-identical appearance or measured performance until local acceptance.
