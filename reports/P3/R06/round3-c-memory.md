# R06-R3-C — Memory Footprint Audit

## Basis and scope

Incremental patch against project archive `94bab1d6a119123fed3f1c2a3d8c60373b3c8177` plus R3-A, R3-B, R3-B-Fix1 and R3-C patches in that order. Audit uses the uploaded R3-A/R3-B/Fix1/R3-C results archives. No change to scoring, font selection, cache budgets, media policy or activity ownership. Soak remains deferred to R4.

## Measured baseline (MiB, median of warm samples unless noted)

| Case | PSS | RSS | Evidence |
| --- | ---: | ---: | --- |
| Synthetic idle | 50.86 | 129.01 | results.tar.gz |
| Gameplay, R3-A | 107.33 | 187.53 | results.tar.gz |
| Gameplay, R3-B | 104.82 | 185.30 | results.tar(2).gz |
| Video, R3-B | 190.86 | 302.21 | results.tar(2).gz, process group including FFmpeg |
| Cached Library, no preview | 96.75 | 175.13 | results.tar(3).gz, scenario idle stage |
| Library after first Session | 98.91 | 178.05 | results.tar(3).gz, cycle 1 release sample |
| Library after eighth Session | 100.08 | 179.23 | results.tar(3).gz, cycle 8 release sample |
| Scale 50K, R3-C | 94.32 | 100.39 | results.tar(4).gz, sampled peak, not real Library UI |

Cached Library meets the 100 MiB PSS target in this workload; RSS remains above 100 MiB. After 8 Sessions it is near 100 MiB PSS, not evidence of unbounded growth. Synthetic renderer idle and real Library differ by about 46 MiB PSS, but different code paths and loaded resources mean this is not a component-level attribution. Old results contain no PSS mapping classes, allocator stats or GPU residency. The 70–80 MiB aspiration is not a release gate or verified achievable target.

## Findings and decisions

| Area | Source evidence | Decision |
| --- | --- | --- |
| UI texture upload | `ui_canvas.rs`: Painter kept a `Vec<u8>` across its application lifetime, copied each RGBA image into it, cleared length but retained high-water capacity | Remove redundant staging allocation and copy; SDL receives a borrowed packed Color32 byte slice. No custom unsafe cast. |
| Font data | `ui/qds/theme.rs`, `ui/library.rs`, `session.rs`: install once in browse; session reuses context, direct session installs its own fonts; dedup by path + face index | Preserve. User log shows DejaVuSans face 0 and WQY ZenHei TTC face 0, no duplicated face. Different faces of one TTC may load duplicate file bytes on other systems, but not observed here; no global leak/mmap workaround or font substitution. |
| Catalog | `content/library/mod.rs`, `ui/library.rs`, `ui/model.rs`: one main ChartEntry vector; derived search haystacks, availability IDs, song grouping keys and inline MSD tables | Retain indexes and search speed. MSD payload 14×8×4 = 448 B per populated entry (~0.43 MiB for 1000, ~21.36 MiB for 50K), not evidence of waste. R3-C already removed transient allocations. Do not intern strings or change ChartEntry ABI for this workload. |
| Preview | `ui/media_cache.rs`, `ui/preview.rs`: byte LRU artwork and PCM budgets each 32 MiB, <=256 entries each; PCM payload shared by Arc and preview decode trimmed | Preserve. Budgets are maxima, not upfront reservations; active handles/driver overhead are additional. Idle fixture has no real artwork and preview audio disabled, so its result does not bound a heavily browsed real library. |
| Activities | `ui/activity.rs`: Scores/Profile keep last query snapshots, navigation state and transient resources dropped on exit; sessions released | Intentional caches, preserve; long score histories can increase retained data, not measured by empty-score scenario. |
| Audio | `media/source.rs`: decode to stereo f32 48 kHz, shared Arc<Vec>, no full PCM clone on transport; full-song Vec may retain spare capacity, preview trimmed | Preserve: spare virtual capacity is not necessarily resident and shrink/reallocation can add startup cost. 3-minute PCM payload alone ~65.9 MiB; no streaming rewrite without measurement. |
| SQLite | Library connection scoped to reload; scores store retained; no evidence of oversized page cache in captures | Preserve; no arbitrary pragma or allocator tuning. |
| Video/driver | FFmpeg subprocess and bounded frame channel; shared mapping differences and GPU residency not attributed | Preserve; no GPU-memory claims. |

### Change

Remove `Painter.upload` and convert the existing pixel slice with `bytemuck::cast_slice`. `Color32` packed premultiplied RGBA order is checked by a Rust byte-equivalence regression test covering opaque, transparent and partially transparent pixels. Same SDL format, stride, rect, blend, filtering and texture ownership. The existing `bytemuck` 1.25.2 package is already locked and used by egui-sdl3/ecolor; explicitly declare a direct dependency (Cargo.lock package list unchanged, app dependency list updated). No new package or version change. The actual Rust build and pixel-equivalence test have not run here. The potential eliminated payload is four bytes per texel (e.g. 2048×1024 = 8 MiB); actual high-water size and PSS savings unknown. SDL/driver may still stage their own uploads.

### Measurement improvement

Extend the existing one-second process-group `/proc/*/smaps_rollup` read with Pss_Anon, Pss_File, Pss_Shmem, Private_Clean, Private_Dirty, SwapPss, appended to resources.tsv and summarized in metrics.json/report.md (including actual Library idle metrics). No additional proc walk or file read. Missing fields omitted from summary, not zero; group totals unknown if any observed member lacks that field. Private categories overlap PSS classes, and swap is not resident. These do not identify individual heap objects or VRAM. Old resource row dictionaries remain supported. Short-lived children and peak memory may be missed by periodic sampling as before.

## Validation performed in development container

- Reconstructed exact patch chain and inspected code plus original metrics/logs.
- Python syntax checks; 14/14 Python benchmark infrastructure tests passed (including real Linux process sampling, missing rollup fields and backward-compatible summary, timeout cleanup).
- git diff --check and independent patch application against reconstructed R3-C tree.
- No rustc/cargo available. Rust locked build, new RGBA byte equivalence test and actual UI/Gameplay memory performance are unverified. Do not claim a measured memory improvement until local test.

## Minimal local validation

After applying incremental patch, run:

```bash
cargo test --release --locked -p quatrill-app --bin quatrill ui_canvas::tests && \
    ./tools/benchmark.sh --case scenario --cycles 2 --case gameplay --label r3c-memory
```

Two automated Session cycles suffice for this local smoke, since eight-cycle lifecycle test already passed; compare the cached Library idle stage to previous scenario and Gameplay to R3-B medium fixture (default 20 seconds). Different cycle counts mean whole-scenario medians/peaks are not directly comparable. Use same display/backend, buffer and external workload where possible. Return generated results.tar.gz. No manual play, Full, or Soak. Optional brief glance at font and translucent UI during run; actual screenshot/pixel integration comparison not executed here. If savings small or absent, do not introduce further complexity just to hit a target; if visual or performance regression occurs, revert the isolated upload change while keeping diagnostics.
