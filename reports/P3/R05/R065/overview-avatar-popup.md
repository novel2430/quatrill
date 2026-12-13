# Overview avatar toolbar and modal

Baseline: current(6) + overview-avatar + overview-compact + overview-grid patches.

- Avatar maximum 234 pt (1.3 × 180); keep the shared 40:60 grid, 76 pt card height, exact image/card center alignment, and 24–40 pt section gap. Use the finite body viewport to shrink the avatar when necessary; no button row is included in the body budget.
- Change Avatar and Reset are right-aligned in the existing date filter row, using the same 32 pt height. Reset remains visible but disabled with the default avatar; both controls are disabled during an avatar job. Narrow windows use a separate toolbar row, or two rows when even that is too narrow.
- Use egui Modal for the existing local file browser, with a separate bounded scroll area and the existing hidden-file policy. Mouse backdrop, Cancel, and Escape dismiss it. Restrict the logical navigation registry to the modal while open; do not apply body half-page scroll. Restore Choose focus when available on dismissal. The picker never contributes to the body height.
- Existing import, async decoding, persistent PAM file, image crop, and statistical data are unchanged. No dependency or schema change.

Validation: strict Git apply/reverse and tree equality; independent header alignment/height arithmetic. Rust toolchain absent, so actual egui geometry, modal keyboard/mouse interaction and Rust tests require local verification.
