# Benchmark infrastructure and measured performance

> Quatrill v1.0.0 development cycle · Phase 03 · Historical engineering record.

## Outcome
Unified `tools/benchmark.sh`: Quick (6 cases), Full (21), independent Soak (1,800 s), selected cases, timeouts, process-group resource samples, isolated XDG/fixtures and JSON/TSV/Markdown archives. CAPTURED means measurement coverage, not automatic performance pass. Scenario drives eight unranked sessions, pause/resume/retry and returns through Library/Profile without personal records. Scale uses 1K/10K/50K generated catalog/score data and actual query paths, not full Profile render/backfill. Video fixture, low/high density, skins and 60/144/240/VSync cases represent selected combinations only.

## Historical measured baseline (before targeted optimizations)
Warm medians in ms from the operator's Full run, not post-change measurements:

| Case | 1K | 10K | 50K |
| --- | ---: | ---: | ---: |
| Empty query/full catalog rebuild | 0.714 | 13.407 | 84.852 |
| Fuzzy (10% matches) | 0.140 | 1.511 | 8.522 |
| Miss | 0.021 | 0.184 | 0.896 |
| Profile activity summary All | 2.360 | 23.811 | 127.266 |
| History snapshot | 1.622 | 16.869 | 94.189 |
| Top Five | 0.025 | 0.061 | 0.076 |

Cached startup 196.22 ms; fresh 1K database startup 502.83 ms (not OS-cold cache). Fixed 60–240 application FPS stable on tested 60 Hz display. Eight scenario cycles restored 5 threads/15 FDs. Historical memory (warm medians, MiB):

| Case | PSS | RSS |
| --- | ---: | ---: |
| Synthetic idle | 50.86 | 129.01 |
| Gameplay early / Full | 107.33 / 104.82 | 187.53 / 185.30 |
| Video (group incl. FFmpeg) | 190.86 | 302.21 |
| Cached Library idle | 96.75 | 175.13 |
| Library after cycle 1 / 8 | 98.91 / 100.08 | 178.05 / 179.23 |
| 50K scale post-query changes (sampled peak) | 94.32 | 100.39 |

PSS target ~100 MiB met by cached Library at this workload, RSS not. Short cycles do not establish absence of leaks; synthetic idle is not real Library. No component memory attribution from aggregate PSS.

## Evidence-based changes
Borrow group keys and precompute sort keys; remove second history PB hash table while preserving scope/ties; remove redundant SQL ORDER BY and build catalog metadata map only for legacy rows. Isolated Python SQLite experiment (50K records, 10 alternating repeats) 374.741→270.742 ms, equivalent row multisets; not comparable to end-to-end Rust Profile times. Remove persistent RGBA staging copy via borrowed `bytemuck::cast_slice`, no claim of measured savings solely from source. Add `/proc/*/smaps_rollup` PSS classes/private/swap metrics; missing fields unknown. Keep legitimate search indexes, 32 MiB each artwork/PCM LRU (≤256 entries each), shared PCM, fonts and retained snapshots. No new async framework, streaming audio rewrite, allocator tuning or speculative optimization.

## Final evidence boundary
Earlier Full/scale/30-minute software Soak accepted historically in R06; original Soak raw archive not rechecked during final closeout. Latest identical-binary X11 Quick and Wayland captures and all required validation outcomes are in [release-candidate-validation.md](release-candidate-validation.md). Report software clock residual separately from physical latency/xruns and frame intervals from scanout; GPU utilization not measured. No universal cross-engine performance or no-leak claim.
