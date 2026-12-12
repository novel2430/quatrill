# P2-R02 — Library UI & QDS

Status: implementation delivered; Rust build and interactive acceptance pending.
Base: P2-R01. Real-library acceptance reported by user: 1500 simfiles, 5438 compiled charts,
5190 calculations, 248 cache hits, 34.060s cold / 59ms warm, 41 unsupported files in
Involute Cluster, no reported parse/compile/MSD failures. R02 does not change the R01 cache schema.

## Implementation
- Default launch is Library; `--lab` preserves the old synthetic renderer. The direct chart CLI,
  captures, timing, game engine and audio clock paths remain available.
- One SDL window and renderer, with Library -> existing gameplay -> Library transitions.
  R02 loads selected ChartEntry with chart-id verification and cached MSD, rather than calculating again.
  Esc returns, F2 retries, F3 pause, F1 opens the existing debug controls. Temporary results only.
- Query model groups charts by root/pack/song. Nucleo matcher uses searchable song/artist/pack/charter
  fields; matching, rate-aware MSD filtering and sort run on state changes. Virtualized pack and song rows.
- Normal mode: j/k or arrows, h/l or left/right for chart difficulty, PageUp/Down, Home/End,
  slash enters search, Enter launches, Escape/Enter leaves search. Mouse also works. Modified keys
  are forwarded; Settings text fields do not use Vim keys.
- QDS: square geometry, semantic palette, eight presets, Settings live theme selection and custom
  TOML registry. Built-in light accents darkened for readable labels. No default shadows.
- Preferences stored atomically in XDG_CONFIG_HOME/quatrill/library-ui.toml; favorites and recent
  entries use Quatrill chart IDs, not paths. Most recent 100 distinct charts; records launches
  (including early exits, excluding autoplay), not validated scores. PB placeholder until R07.
- Background scanner with progress; configurable root paths, cache reads only on startup/refresh.
  When no roots configured, detect the conventional Etterna Songs locations, otherwise use Settings.
- Preview worker: 220ms selection debounce, one in-flight decode, stale results ignored, stop audio
  on selection change/launch/exit, preview range 0.25–30s, fallback 12s, playback at 1x, volume 55%.
  First-frame banner or background artwork via FFmpeg, scaled to 320x180 RGBA. No video playback yet.
- Optional installed Noto Sans CJK fallback; no fonts are bundled. Preview/artwork failures are nonfatal.

## Local validation
```
bash tools/phase2-r02-check.sh "$HOME/Games/etterna/Songs"
target/release/quatrill --songs "$HOME/Games/etterna/Songs"
```
The first Cargo command intentionally does not use --locked. Commit the regenerated lockfile locally.
Use `--library-db FILE` to isolate the cache; set XDG_CONFIG_HOME to a test directory for isolated preferences.

Interactive checks:
1. Startup: library loads prior cache or displays scan progress. After scan, compare chart count with R01.
2. Browse all songs and a pack; select a multi-chart song using mouse and h/l. Verify rate changes MSD.
3. Search a partial title, artist, or charter; combine with MSD range, rate and pack. Test zero results.
4. Use /, type j/k/h/l and paste text; ensure no navigation or game inputs occur. Escape and resume browsing.
5. Scroll through thousands of entries, keyboard page navigation, resize the window; check frame behavior.
6. Select a song with preview/banner; switch quickly across songs, disable preview, open Settings.
   Confirm no stale audio, missing assets don't crash, and no preview is heard during gameplay.
7. Switch all eight themes; verify square UI geometry, readability, focus and scrolling. Copy
   assets/themes/example.toml into themes directory; reload, select it, restart. Check malformed themes.
8. Favorite and un-favorite a chart, launch and return, restart. Verify favorite/recent and pack/theme selection.
9. Start normal chart, hit DFJK, Esc returns to same library/window; launch another chart, use F2/F3,
   complete a chart and return. Check close-window exits normally. Autoplay must not enter recent history.
10. Regression: run previous direct `--simfile FILE --chart N --autoplay --exit-on-complete` and `--lab`.
    Run the existing P1/R06 and P2/R01 tests as desired; R02 does not change judge, calc, or schema logic.

## Checks performed in delivery environment
- Git patch application and diff checks; shell syntax check.
- Numeric WCAG relative luminance/contrast calculation for all 8 built-in palettes: primary and muted
  text across background/surface/hover/selected plus button text/accent all >= 4.5:1.
- FFmpeg synthetic 48kHz stereo f32 preview command produced exactly 192000 bytes for 0.5s;
  artwork command produced 230400 bytes (320x180x4) for a portrait fixture.
- No Rust toolchain or external download access in this container. No Cargo check/test, GUI launch,
  screenshots, real audio or real-library UI benchmark run here. Added unit tests are not yet executed.

## Decisions and limitations
- TOML preference store instead of the future scores DB for UI state; R07 will define persistent scores
  and decide whether UI collections need migration. No PB, replay, final results, full settings or MV.
- Nucleo low-level matcher executes synchronously on filter changes (not per frame); large-library
  search latency not benchmarked. Scan uses one worker, preview decoding one worker. Library event loop
  waits for input/repaint and polls workers/audio; no continuous SDL game render while browsing.
- Preview is not looping; switching away or toggling off/on restarts. CPAL stream opens on UI thread
  after decoding; full-song decode at gameplay launch remains synchronous like Phase 01. FFmpeg has no
  decode timeout/cancellation yet; a slow file can delay later previews, but stale output is discarded.
- Initial layout optimized for 1200x760 desktop; very narrow windows, system DPI, IME, CJK fallback,
  focus and renderer state after multiple transitions need real testing. No screenshot claimed.
- The fixed-theme geometry is implemented for QDS and egui widgets; gameplay note/feedback colors
  remain independent. User-defined themes inherit a built-in base and are not contrast-enforced.
- No Cargo.lock delta because R01's user-generated lockfile is unavailable and the container has no Cargo.
