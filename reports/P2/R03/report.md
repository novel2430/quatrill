# P2-R03 — Gameplay Presentation & Control

Baseline: user-supplied `quatrill-current.zip`, archive revision `380d6bce43846493b5eaf53b96bc346a90c2ecec` (R02 Fix 13). Scope: Roadmap v0.1 P2-R03 and Feature Specification B M04/M05. R02 behavior, cache schemas, library scanning and content identifiers are retained.

## Implementation

- Normal play uses a centered SDL NoteField, up/down scrolling, Arrow/Circle/Block, width and opacity controls, independent lane or beat palettes and editable colors. Beat classes are quarter, eighth, twelfth, sixteenth and other using the native 48-row beat grid. Mines/lifts/rolls and ignored notes retain distinct semantic coloring. The previous render lab remains available via `--lab`.
- HUD is an egui paint pass above the SDL field (one present), with judgment and combo in the side gutters and progress at the bottom. Standard adds accuracy, last head offset (Early/Late), current effective BPM, rate, song and MSD; Minimal omits them. Gameplay text uses an independent high-contrast palette; pause and completion controls use QDS. Completion is a temporary summary, not the R07 results screen. No Fail is unchanged.
- Library Settings exposes options and stores them in `[gameplay]` in `library-ui.toml`; missing settings use defaults. Key names are SDL physical scancodes and must be valid, distinct, and not Esc/F1/F2/F3. The Info Panel exposes both C-Mod and X-Mod before play. Music rate remains fixed per attempt via the existing Library rate control; autoplay remains unranked. Direct CLI starts with defaults and honors existing rate/xmod overrides. Use `--lab` to recover diagnostic windows. `--capture` remains available with either path.
- F3 requests pause; the countdown starts only after the audio clock acknowledges a stopped segment and the player requests resume. Countdown is three real seconds, cancellable with F3; input remains blocked until the clock observes playback resume. F2 requests restart and blocks input until a new audio epoch; Esc exits. Focus loss pauses normal gameplay. Existing hold clear/grace semantics are retained; release and re-press held keys after resume to re-grip (250 ms of chart-real-time grace, not countdown wall time). Roll refresh likewise requires new edges. No automatic hits during the countdown. Audio clock, J4/Wife3 rules, and mixer callback are unchanged.
- Existing prototype hit feedback/sounds are deliberately retained. R04 implements the formal feedback system; R05 tunes it; R06 adds video/background media; R07 handles full results and audio settings; later Vim polish is outside this round.

## Verification

Implemented against the actual uploaded source; `git diff --check`, forward application against a clean extracted baseline, and reverse application checked. Rust toolchain and SDL/CPAL live devices are unavailable in this container; compilation, Rust unit tests, and visual/audio validation are pending locally. The added unit tests cover row classification, countdown/ack transitions, restart epoch gating, progress clamping, key validation, TOML roundtrip, and old preferences defaults.

```sh
cargo check --workspace --all-targets
cargo test --workspace
cargo run --release -p quatrill-app
```

Manual acceptance:

1. Open Settings, change Arrow/Circle/Block, lane/beat colors, width, opacity, reverse and HUD. Restart application; verify choices persist. Test valid key changes, duplicate and reserved keys. Play a chart containing taps, holds, rolls, lifts and mines.
2. Play C-Mod at two rates; compare pixel velocity at a fixed window height. Test X-Mod against a variable-BPM chart and a chart with SCROLLS/SPEEDS. Test resize including a narrow window and HiDPI if available.
3. F3 mid-song; observe audio and notes stop together. Resume with F3; verify 3/2/1, no judgments during the frozen interval, and continuation at the same source time. Cancel countdown, resume again; repeat at a hold and re-grip after resume. Switch focus away and back. Try F2 during play, pause, countdown and completion; verify score resets on the new epoch and pre-roll is audible/visible as before. Esc returns to Library; autoplay must remain unranked.
4. Compare Standard/Minimal; no life bar or fail condition. Verify temporary results and retry/back buttons. Use `--lab` for legacy debug controls and `--capture DIR` to inspect timestamp/epoch logs.

Limits: no live device tests or performance measurement here; exact layout and countdown/hold behavior need local acceptance. Media artwork remains Library-only until R06. Key editor takes SDL key names rather than recording a key press. Current gameplay settings apply to the next attempt, not changes during play. The 3-second countdown and gutter HUD are design choices for R03.
