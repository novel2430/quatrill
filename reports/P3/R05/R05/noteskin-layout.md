# R05-R5 — NoteSkin layout

Final UI polish after Classic. All eleven NoteSkins remain peers. No dropdown, group headings, extra settings or rendering changes.

- Display three equal-width columns, in visual row order: Block Flat / Circle Flat / Classic; Block Layered / Circle Layered / Arrow Flat; Block Outline / Circle Outline / Arrow Layered; empty / Circle Orbit / Arrow Outline. The blank cell is purely layout space. Each actual row registers its real buttons left-to-right with SettingsNav; existing `style` indices and serialized IDs remain unchanged.
- Use the full Appearance width for this control, native square selectable buttons, 36 pt height, 12 pt column gaps and 4 pt row gaps. Measure the longest actual label using the Button font and local horizontal padding. Preserve the side-by-side preview when the left column fits all three groups. Otherwise put the existing preview above the controls; when even full content width is too narrow, stack groups in their original order, with a small extra gap between groups. Only extremely narrow windows that cannot fit a single full name truncate it; hover exposes the full label.
- Keep the deferred Preview paint, other settings, all skins, and existing navigation controller unchanged. `h/l` move within a visual row; `j/k` use existing FirstEnabled behavior; the blank cell is never focusable. Do not advance the development round until user acceptance.

Validation: added tests for the eleven stable option indices, exact wide and narrow ordering, native button alignment and dimensions; updated responsive preview-width test. Patch forward/reverse and tree checks passed. No Rust toolchain available in this environment, so compilation, tests and live UI remain unverified.

## Compact button follow-up

Cap each button at the measured width of the longest label (including existing padding); leave the remaining panel space unused. This applies to both three-column and stacked layouts, with shrinking only when a single full label does not fit. Keep the same row order, gaps, height, preview split and IDs. Explicitly type the Preview fallback special-note stroke width as `1.0_f32` to resolve the reported compiler warning. Added width-cap regression coverage and strengthened the native-button width assertion. Patch application and independent width arithmetic checked; Rust build and real UI still require local verification.

## Full label width follow-up

Measure all eleven labels with the actual active Button font, add the full QDS horizontal padding (normally 12 pt each side) plus 1 pt frame allowance each side, and round upward. All eleven buttons use the resulting width, without expansion to fill the panel. Remove the native text truncation path: render the same unwrapped galley in an otherwise native, accessible button, matching the existing QDS action-button pattern. Preserve the responsive Preview split and stacked-group fallback; even an exceptionally narrow viewport does not shrink the button below its text budget (the surrounding viewport may clip). Existing option IDs, navigation order, 36 pt height, gaps, and prior warning fix remain unchanged. Added regression coverage for different fonts/padding, full label budget and narrow stacked layout. Rust toolchain not available for execution here.
