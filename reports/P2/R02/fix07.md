# P2-R02 Fix 07 — Natural-aspect artwork

Base: R02 + Fix 01–06.

The previous FFmpeg filter scaled and padded artwork to 320x180, and the detail
panel independently enforced 16:9. Both constraints are removed. Decode a
single RGBA PAM frame with its dimensions, downscaling proportionally only if
needed to fit 1024x1024. No padding, cropping or decode-time upscaling. The
1024-pixel edge cap limits the uploaded texture to 4 MiB; extremely small
artwork may still appear soft when enlarged in the UI. Existing black pixels
in source artwork are not removed.

Display the texture at the available width of the detail scroll area, deriving
height from its actual texture dimensions. Keep the same artwork selection
priority (banner, then background if no existing banner), worker/debounce,
linear texture sampling and scroll behavior. Panel resizing changes only the
display geometry, not the decode. Missing/loading artwork occupies no fixed
placeholder area. The rest of the panel flows below the image, including for
portrait images; scroll vertically if needed. No database or audio changes.

Added Rust tests for header/payload validation and display aspect ratios.
FFmpeg fixture decoding and patch checks were executed separately; Rust
compilation and actual SDL3 rendering remain local acceptance checks.
