# Release candidate validation

> Quatrill v1.0.0 development cycle · Phase 03 · Historical engineering record.

Date: 2026-12-17 (project local date).

**Decision: ACCEPTED for R07, with documented limitations.** R06 is closed; the tested development build is the release-candidate baseline. No known blocking defect was found in the exercised paths. This is not approval of an unbuilt distribution package, universal Etterna parity, or a claim that every manual workflow was exercised. Feature freeze remains in effect.

## 1. Evidence identity

- Tested source: `ae622f0c53fba6e4949a6e00b5aa3972b5f3f1d4`; all three supplied archives report this commit and a clean working tree. The supplied source ZIP identifies the same commit.
- Cargo.lock SHA256: `361b09b72a71c7bbafb225295f14cfa45f972d1ce98ec9c674595045877df6dd` (also matches the supplied source snapshot).
- Application binary SHA256 (validation and both benchmarks): `5016e2c24384b679b7d71457d28e213cd3866a837e91536e4859ce5a39fd79d8`.
- Environment: Linux x86_64, Ryzen 5 5600G, kernel `7.3.9+deb14-amd64`, Rust/Cargo 1.100.1, FFmpeg 9.1-3; SDL OpenGL renderer; 60 Hz display, fixed 120 FPS cap, VSync off; PipeWire 48 kHz stereo F32, requested/selected 128-frame buffer in gameplay.

| Supplied evidence | SHA256 |
|---|---|
| `results.tar(9).gz` — release validation | `9672db351b56747c8bb11f7efba8d0cb74c9dbed6147ce89fdc57201b38c38eb` |
| `results.tar(10).gz` — X11 Quick, label `release-candidate` | `7ef57a9cbf34bb49ce30baefcf7cec39852a8c0618d8194030152c8f9266c27a` |
| `results.tar(20261216-175241).gz` — Wayland renderer/gameplay, label `wayland-rc` | `710c9926ba35a2a445b060fd4596b7216d352d8fb060bf30d6c412f7f65b37a9` |

The archives are external evidence, not committed artifacts. Retain the originals privately; logs may contain local song paths. The operator also supplied an X11 `smoke.sh` transcript and manual play confirmations for both backends. Those are supplemental operator evidence, not additional hashed archives.

## 2. Automated regression — PASS

The `validate.sh --songs ROOT` report and status record PASS (10/10 required stages). The workspace test log sums to 470 passed, zero failed, four ignored; explicit FFmpeg media/avatar fixtures passed separately. Locked release build, Python tooling, CLI, synthetic charts/cache and Clippy completed successfully. Clippy warnings are retained, not treated as errors.

The real read-only sample contains 500 SM/SSC files, 1,877 valid 4K charts, and 42 skipped non-4K charts. Parse and MSD scans: 1,877 OK, zero errors; no zero MSD at 1x. Autoplay at each of 0.8x, 1x and 1.5x: 1,877 OK, zero imperfect, zero errors (5,631 rate/chart cases total). These are internal regression results, not an independent Etterna oracle.

Rustfmt is an advisory FAIL (exit 1, no timeout): diff output names 152 files. In addition, stderr reports that `vendor/rssp-core/src/bpm.rs` references an absent test-only module at `../../rssp/benches/support/bpm_edges.rs`. Formatting alone may therefore not make `cargo fmt --all -- --check` succeed. The workspace excludes `vendor/rssp-core` as a member, but it is a path dependency; the required workspace/build gate passed. R07 must investigate the vendor test/format boundary and resolve the missing fixture or explicitly justified scope before completing the independent format commit. No source change is made here.

## 3. Performance and display backends — ACCEPTED (measured scope)

`benchmark.sh` reports CAPTURED, not an automatic performance verdict. The following acceptance is a review of the actual measurements. The X11 run captured all six Quick cases (binary, renderer, idle, gameplay, audio, library); the native Wayland run captured renderer and gameplay. Both record actual SDL `video_driver` and `renderer`, with identical application hashes and synthetic fixture hashes. The X11 environment metadata says `window_session=tty`, `DISPLAY=:0`, no `WAYLAND_DISPLAY`; SDL X11 operation is established, but the session metadata alone does not certify the compositor/session architecture. The Wayland run records `window_session=wayland` and actual SDL Wayland, not XWayland.

| Warm metric | X11 | Wayland |
|---|---:|---:|
| Renderer FPS | 119.999 | 120.000 |
| Gameplay FPS | 120.000 | 119.999 |
| Renderer interval P99 (ms) | 8.633 | 8.627 |
| Gameplay interval P99 (ms) | 8.624 | 8.622 |
| Renderer CPU median (% of one logical core) | 8.86 | 9.84 |
| Gameplay CPU median (% of one logical core) | 6.90 | 7.87 |
| Renderer PSS (MiB) | 55.25 | 42.22 |
| Gameplay PSS (MiB) | 104.41 | 92.88 |
| Gameplay software clock mapping absolute residual P99 (ms) | 0.342 | 0.282 |
| Gameplay audio callbacks | 7,418 | 7,420 |
| Gameplay stream errors / command / clock / hit drops | 0 / 0 / 0 / 0 | 0 / 0 / 0 / 0 |
| Renderer + gameplay intervals >12.5 ms (warm) | 0 / 4,320 | 0 / 4,320 |

Both gameplay captures recorded 72 autoplay hits; the short capture ends before the chart finishes and is not a full-score test. Warm thread/FD end-minus-start is zero in each measured case. The X11 Quick idle case has median CPU 0.00%, PSS 51.58 MiB and RSS 129.02 MiB (PSS/RSS are distinct; the 100 MiB target is not met by RSS). The independent X11 audio case has P99 mapping residual 0.326 ms and zero reported errors/drops. The 100-file synthetic library scan takes 53 ms cold and 4 ms warm, reusing all files without new diagnostics; this is not time to first interactive frame on a real library. Application size is approximately 14.66 MiB, with eight direct ELF NEEDED entries; FFmpeg remains an external process/runtime dependency. The binary figure excludes installed dependencies.

The 120 FPS software frame rate is stable on the tested 60 Hz display; it does not establish 120 Hz physical presentation. One startup interval of 38.82 ms (X11) and 48.02 ms (Wayland) is recorded separately from warm frames. Neither is treated as a blocker based on stable captures and manual feedback. No claim of systematic CPU or memory advantage for either backend follows from these single runs. The X11 short smoke transcript independently records gameplay/renderer P99 of 8.598/8.586 ms and audio P99 of 0.338 ms, with zero reported drops/errors; it is corroboration only, not a separate mandatory gate.

### Historical performance evidence

R3 Full, scale, startup/scenario and earlier 30-minute software audio/renderer Soak evidence are carried forward as historical, not remeasured on this binary. See [historical benchmark and memory evidence](benchmark-and-performance.md), [regression and autoplay follow-up](developer-tooling-and-regression.md) and [configuration/avatar follow-up](configuration-and-avatar.md). R4-A documents source comparison and the previously accepted Soak; the original Soak archive is not among the three supplied here. Later changes include autoplay/persistence/avatar code and changed binary identity. The change reports describe no audio clock/frame-pacing rewrite; the same-binary short captures and regression results support accepting historical evidence for this milestone. This is a scoped engineering decision, not a fresh 30-minute run or an independent reinspection of its raw logs. Rerun relevant cases if R07 changes runtime or packaging conditions in a way that invalidates this evidence.

## 4. Manual acceptance — core play PASS (operator reported)

- X11: approximately 20–30 minutes, 6–7 songs, no issues reported.
- Wayland: actual manual gameplay, no issues reported; duration and song count were not specified.

These confirmations establish ordinary physical gameplay in both environments, complementing autoplay and timing captures. They do not separately certify every Pause/Retry/Replay route, Profile tab, config/avatar migration, IME/DPI/resize, device-loss or window-close path. See the [feature coverage matrix](../../../docs/Validation_Coverage.md) for test mapping and remaining limitations. No additional blanket manual checklist or duplicate smoke run is required to close R06.

## 5. Known limitations and release risks

| Item | Disposition |
|---|---|
| Rustfmt advisory failure (including missing vendor test module) | R07-R1: resolve format scope/fixture and finish a separate formatting commit; verify check and tests. |
| Historical Clippy warnings | Review during repository cleanup; no new blanket `-D warnings` requirement. |
| Full independent Etterna Timing/SM/SSC/Wife3/MSD/SSR parity | Not certified; committed golden tests and sampled internal regression passed. State compatibility scope publicly. |
| Historical long-duration/scale/real-library startup results | Accepted with provenance limitation; latest Quick does not remeasure these. |
| Hardware output latency, hardware xruns, GPU utilization, actual high-refresh presentation | Not measured by this gate; software clock metrics are not physical latency. No universal no-leak claim from short resource samples. |
| Manual edge cases and alternate audio/render backends | Not separately confirmed; do not mark as passed. OpenGL/PipeWire on the tested Linux machine is the measured configuration. |
| Distribution/installation compatibility, minimum GLIBC/GLIBCXX, SDL3/FFmpeg delivery, third-party licenses/assets | R07 release gates, not solved by source-build acceptance. |

No observed defect currently blocks entry to R07. Any newly reproduced crash, corrupted/lost score or Replay, timing/scoring error, resource runaway, or packaging blocker must be addressed before the public release.

## 6. R07 handoff

- [ ] Repository & Licensing: investigate vendor formatting/test fixture failure; run `cargo fmt --all`, obtain a successful `cargo fmt --all -- --check` and workspace tests, and commit formatting separately (`style: format entire Rust workspace with rustfmt`). Keep vendor fixture/scope fixes and any functional changes in their own commits; preserve upstream notices.
- [ ] Review historical tooling and callers, consolidate redundant Smoke/Benchmark entry points and update docs. Retire `smoke.sh` only if no independent use or required caller remains. `validate.sh` is the regression gate; `benchmark.sh` is the standard performance/backend capture entry point. Do not confuse old source-tree smoke with R07 clean installed-package smoke.
- [ ] Audit first-party license, third-party code/dependencies and bundled assets; exclude unauthorized song packs/private data.
- [ ] Decide Linux package/dependency strategy, minimum supported runtime and reproducible release build; test installation/uninstallation and actual package startup/gameplay on clean supported environments.
- [ ] Finalize README, user guide, release notes, known limitations, version metadata, tag and release artifacts. Public target remains v1.0.0, not the current workspace version 0.0.1.

This closeout patch is documentation only. The tested source commit above is the RC reference; the documentation commit is its intended successor, not a newly measured binary. No version bump, tag creation, release upload, runtime change, dependency change or test rerun is performed by this patch.
