# P2-R07 — Results & Basic Settings

- Full QDS results page, Wife3, grade, max combo, MSD, mean offset, counts, timing histogram, retry/back.
- Separate XDG data `quatrill/scores.db` (not a cache). Completed manual Library attempts only; raw input, clear, judgment TSVs stored atomically alongside summary and engine/config version. CLI and assisted attempts do not affect official scores. PB by chart ID and milli-rate, engine version; ties resolved by combo then earliest record. Recent displays up to 100 unique completed charts. Old launch-only recents are superseded, not promoted to scores.
- Save once at completion per audio epoch, including before Retry. DB errors visible, gameplay/exit still available. No replay playback or full score history browser yet.
- Global offset (real ms), gameplay music volume, FPS/VSync and TOML Songs roots; existing defaults and preview gain retained. CLI benchmarks use default settings and no official scores. No new dependencies.
- Verification: actual SQLite schema/insert/reopen/PB/recent/raw-data checks through Python; Rust compilation and device/UI tests unavailable in authoring environment. Pending real manual completion, retry/abort, Autoplay, restart and multi-song acceptance. Version remains 0.0.1 until Phase 02 acceptance/release.
