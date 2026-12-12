# Quatrill UI Design — v0.1 (direction accepted, implementation P2-R02 onward)

The user approved egui + a small Quatrill Design System (QDS). Desired feel: refined,
simple, relaxed, airy. No rounded UI corners. Use square controls, typography,
whitespace, restrained colors and thin dividers instead of gratuitous panels,
shadows or decorative animation. Circle notes are gameplay shapes, not UI corners.

- Keep geometry/layout/typography independent of colors; semantic colors only in
  components. Theme switch should update the egui styles and relevant SDL rendering.
- Built-in themes selectable at runtime; proposed Fog, Linen, Matcha, Coast,
  Graphite, Midnight, Forest, Dusk. Final palette and contrast verification in R02.
- Proposed optional TOML theme files under XDG_CONFIG_HOME/quatrill/themes; no Lua/CSS.
- Application, note, judgment and hit-feedback palettes are independent.
- Keyboard-first; standard keyboard and mouse also work. Four primary screens:
  Library, Gameplay, Results, Settings. Do not create an extra main menu.
- Initial suggested tokens: 0px corner radius, 4px spacing unit, 8/12/16/24px
  spacing, 24–32px page padding, 0–1px border, no default shadow. Exact typography,
  responsive layout, focus/contrast and animation values remain R02 decisions.

R01 does not implement or change GUI rendering. This document preserves the
approved direction and distinguishes it from proposed visual details.

## R02 implementation

QDS lives in `crates/app/src/ui/theme.rs`: eight built-ins (Fog default), semantic colors,
zero corner radii, rectangular slider handles, no window/popup shadows. Main text
and muted text on all four primary surface states, and accent button text, are statically
checked for 4.5:1 contrast. Theme switching is live in Settings and persisted. User
TOML themes inherit a built-in theme (or light/dark alias), override named colors,
and are discovered under XDG_CONFIG_HOME/quatrill/themes. Example in assets/themes.
Gameplay palette is kept independent; only the temporary HUD uses application styling.
Real GUI and font rendering validation is pending. Final Settings/Results and full
NoteField personalization remain later rounds.
