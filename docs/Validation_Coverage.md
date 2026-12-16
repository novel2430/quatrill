# Release validation coverage — R06-R4-A

Status: **R06 accepted for R07 with documented limitations**. See the
[final acceptance report](../reports/v1.0.0/phase03/release-candidate-validation.md) for actual results
and evidence identity. This is a coverage map, not a per-feature PASS table.
The headless gate passed; the real corpus and X11/Wayland runtime and ordinary
manual gameplay were accepted. The last column records limitations or
independent workflows not separately confirmed, not additional mandatory R06
reruns.

| Feature | Current automated evidence | Remaining acceptance / limitation |
|---|---|---|
| M01 Pack management | `quatrill-content` library integration tests: incremental refresh, move/edit/delete/offline, malformed/unsupported isolation, SSC, cancellation, cache DB outside Songs; synthetic SM/SSC cold/warm scans | 500 real files / 1,877 4K charts passed; no assertion that every pack is supported |
| M02 Library | `ui::model` query tests (cross-pack, favorites, scope, rating filters, 240-case sort differential), `ui::library`, `ui::preview`, `ui::library_nav`; R3 real Library scenario | Real keyboard/mouse search, image/preview appearance and selection |
| M03 Engine | `quatrill-core` chart, judgment and autoplay; `game::tests`; real chartcheck parse and deterministic autoplay at 0.8x/1x/1.5x | Autoplay settlement is not perfect play for every real chart; not full independent Timing parity |
| M04 Gameplay control | `ui::gameplay`, `ui::session_nav`, `ui::runtime`, `session`, Replay tests; R3 scenario pause/resume/retry/return | Manual physical inputs and complete ranked Session; actual close during audio playback not repeated here |
| M05 Rendering / HUD | `render` skins, scroll, NoteField and preview tests; `ui_canvas` RGBA equivalence; R3 FPS/skin/video/Soak | X11 and Wayland captures/manual play accepted; visual equivalence and DPI not separately confirmed |
| M06 Hit feedback | `feedback`, `render::hit_effect`, `quatrill-media` mixer tests; R3 short gameplay | Ordinary manual play accepted; physical latency and isolated feedback comparison not measured |
| M07 Media | PCM, PAM, video, process cancellation and preview tests; ignored audio, RGBA and configured avatar FFmpeg integration fixtures; missing audio/invalid preview tests; R3 video | Actual absent FFmpeg UI degradation and audio device failure, video visuals |
| M08 Scoring / difficulty | Core judgment/Wife3 tests, MinaCalc v527 MSD/SSR committed golden fixtures, app aggregate grid and rating tests; real chartcheck MSD | No new native oracle run; full Etterna parser/timing/scoring parity remains unverified |
| M09 Scores / local statistics | `scores`, `analytics` tests (attempt, timing, pattern, progression, profile, rating, migrations), new failing insert/corrupt DB checks; R3 scale | Real ranked save + Profile/History visual confirmation; failure Toast appearance |
| M10 Replay | `replay::tests` deterministic cadence, seek, tampering, legacy and retry; scores migration/replay roundtrip | Real Recorded Results → Replay → Back; no audit of personal DB by default |
| M11 Calibration | `calibration`, `timing`, settings/navigation and offset persistence tests | Actual device calibration and physical end-to-end timing |
| M12 System and settings | Activity Stack, Vim controller/keymap, settings routes, QDS, Toast, CLI process checks; split config/state migration, HEX and disk preferences roundtrip/failure tests | X11/Wayland runtime and ordinary physical play accepted; manual persistence, IME and detailed visual behavior not separately confirmed |
| R05 additions | `ui::profile` six pages, `analytics` pattern/timing/progression, QDS charts/Toast, cross-pack search, skin/feedback and read-only avatar path/cancellation tests | Full visual inspection and real user interactions |

## Evidence and policy

- `cargo test --locked --workspace` runs ordinary tests and committed golden
  inputs once. Ignored FFmpeg tests run explicitly; the ignored Replay timing
  benchmark is not a correctness requirement and is not rerun.
- `chartcheck scan-auto` detects settlement/determinism errors, but prints an
  imperfect counter rather than requiring every real chart to be perfect.
  The two simple synthetic tap fixtures must both be perfect at all three rates.
- Real chart validation requires at least 500 files and 500 compiled 4K charts
  in the bounded sample; actual counts and diagnostics are preserved. Skipped
  unsupported charts are not counted as tested 4K charts. No download, cache
  writes in Songs, or personal scores/replay access is performed.
- Build, workspace tests, CLI, Python tooling, media, synthetic corpus/cache,
  real corpus and Clippy (without `-D warnings`) are required for an automated
  PASS. Missing real corpus or FFmpeg is UNVERIFIED, not a pass. Formatting is
  advisory for the existing compact-style tree; review its log without a global
  reformat. The final gate passed with warnings and advisory formatting FAIL;
  the missing vendor test module and independent full-workspace format commit
  are R07 handoff tasks.
- Performance evidence comes from R3, not this tool. The R4-A development baseline
  `07a07a79d3ba3f79ff8b8f975d889da5f4222f3f` matches the reconstructed R3-C Memory
  tree (all `crates/` contents and `Cargo.lock` compared). R4-A modifies only
  tests, tooling and documentation. R4-B must review provenance if runtime or
  build configuration changes; do not automatically treat any old report as a
  pass for a different binary. Soak verified software audio/renderer stability,
  not hardware xruns, physical latency or all possible leaks.
- The coverage matrix is intentionally not a per-feature automatic PASS table:
  a passed unit test is not equivalent to a passed end-to-end visual workflow.
  Actual X11/Wayland captures and ordinary manual play are accepted at the RC
  baseline; full independent Etterna parity and unconfirmed UI/subjective
  workflows remain documented release limitations.
