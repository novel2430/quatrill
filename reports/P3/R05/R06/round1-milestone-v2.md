# R05-R6-r1 — Milestone v2 (corrected patch)

Regenerated against the accepted R6-r1 tree, replacing the malformed hand-authored patch. Ordinary Combo (1.18x / 110 ms cubic) and judgment event handling are unchanged.

- Milestone scale: 1.40x, full for 70 ms, smoothstep recovery through 250 ms.
- Gold tint: full for 140 ms, linear decay through 420 ms. Tint is drawn even after scale reaches 1.0.
- Outline: full for 70 ms, linear fade and expansion through 350 ms; 2.2 pt, peak alpha 217/255. The fixed combo row reserves peak text height plus 20 pt to contain the expanded outline (+16 pt maximum height).
- Updated state/integration test references and added plateau, boundary, monotonic decay and independent-tail assertions.

Strict whitespace check, application to a clean R6-r1 tree, resulting tree equality, reverse application and baseline equality, and independent numerical envelope checks performed. Rust compilation/tests and in-game visual verification remain local (cargo/rustc unavailable).
