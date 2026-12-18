# Player Profile, activity and skill rating

> Quatrill v1.0.0 development cycle · Phase 03 · Historical engineering record.

## Outcome
Six Profile surfaces: Overview, Activity, Skills, Patterns, Timing, Progression. Overview combines Player Rating, Peak SSR, play time and combo with radar/activity charts. Date scopes, missing data as unavailable, cached query snapshots and consistent QDS charts. No Difficulty Frontier.

Schema v3 adds `play_sessions` and nullable unique score attempt key. Manual Library attempts start after running/focused/audio/epoch conditions; active, paused and elapsed time accumulated with SDL monotonic ns, persist ms. Exclude loading/results/replay/autoplay/CLI/calibration; retry/exit closes attempt without falsely ranking partial runs. Bounded worker checkpoints every 30 s; terminal writes win over stale snapshots. Score/attempt linking and fallback deduplication preserve score if analytics fails. Recover demonstrably dead Linux owners by boot ID/PID/start ticks; crash may lose up to ~30 s or more if writes fail. Legacy duration estimated from chart duration/rate; pretracking retry/abandon counts unknown. Local calendar day attributed to attempt start (legacy score completion), not split across midnight.

Schema v4 derived SSR cache keyed by score/chart/rate/accuracy and engine/calc/serialization/rating versions. Use native v527 SSR at saved J4 Wife3/100, rate once, native 0.965 goal cap and scaling. Only compatible complete positive ≤100% scores with valid grade/rate; legitimate zero SSR allowed. Missing cache is not zero. Select best accuracy per chart/milli-rate, then two highest Overall SSR rate PBs per chart (deterministic ties). Aggregate seven skillsets with original 11-iteration f32 grid/f64 erfc sum, multiplier 1.05, clamp 0–100; Overall mean of seven. All-time rating retains cached removed charts; range-scoped peaks/top performances differ. Etterna validity/chord-cohesion metadata not available; no cross-game equivalence claim.

## Evidence
Native standalone SSR reference: 256 rows × four rates × five goals, 160 skill values, max absolute difference 0.0 for shared input. 66 upstream aggregation fixtures; independent Python f32/f64 simulation difference <1e-7. SQLite migration and 1,000 stale-checkpoint interleavings checked independently. Final Rust regression passed; exact real-song SSR parity and full Profile manual coverage not certified. See committed fixtures and `tools/etterna-ssr-reference.sh`.
