# P2-R02 Fix 09 — Static artwork selection

The previous preview chose an existing BANNER path regardless of its media type, then decoded its first video frame. Both reported directories contain AVI banners and static images. Their actual SM tags and image bytes were not supplied, so a black first frame is a likely cause, not a confirmed diagnosis for those songs.

- Resolve static image candidates in the existing worker rather than in the UI frame. Try declared banner, case-insensitive filename and same-stem sibling, then filename-based banner hints when a banner is declared; try declared background and its alternatives, then conventional bn/bg (including numbered bg) names. Skip video extensions; avoid guessing unrelated logos. Multiple inferred candidates use stable filename ordering.
- Retry other candidates on decode errors, retain FFmpeg error text, and add opt-in `QUATRILL_ARTWORK_DEBUG=1` logging of declared and selected paths. Preserve genuinely black static artwork; no brightness heuristics. If no candidate, no image placeholder.
- Preserve Fix 07 natural aspect ratio and preview audio behavior; no DB changes or rescan required. Animated banners remain outside R02.

Validation: synthetic AVI black first frame decoded successfully with the previous command, and synthetic nonblack PNG/JPEG decoded with preserved dimensions. Rust regression tests for reported filename patterns, fallback and explicit priority added but not run (no Rust toolchain). Real songs and SDL rendering not tested.
