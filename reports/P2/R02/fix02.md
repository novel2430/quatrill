# R02 Fix 02 — UI readability and preview/media compatibility

- Use fontconfig-selected installed Noto Sans, symbol and CJK fallbacks (no bundled font assets); log selected files and DPI/output dimensions. Increased base font sizes. Removed unsupported Return glyph from Play.
- QDS-scoped slider colors, square handles and trailing fill, wider C-Mod slider with 10-unit steps. Native egui interactions preserved.
- Loop decoded preview PCM in the audio callback using a monotonic transport; no FFmpeg re-decode or CPAL reopening. Game audio stays finite. Raw loop boundaries may click; crossfade deferred.
- Resolve missing MUSIC path in the chart folder with exact path priority, unique case-insensitive filename, unique simfile stem, or sole supported audio file. Ambiguous matches are not guessed. Cached original metadata and schema unchanged; library and gameplay share the resolver. Explicit selected library path passed to gameplay. Missing paths shown in UI.
- Regression tests for preview wrap and catalog/game audio path resolution. The user's actual SM file and audio were not supplied: the exact failure is not confirmed.
- Runtime compilation/rendering/CPAL tests pending on Debian. Font change targets glyph coverage/readability; renderer sampling/DPI cause of blur remains unverified. Fontconfig and CJK font packages optional at runtime.
