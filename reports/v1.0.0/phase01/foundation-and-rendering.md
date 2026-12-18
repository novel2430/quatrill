# Workspace and rendering foundation

> Quatrill v1.0.0 development cycle · Phase 01 · Historical engineering record.

## Outcome
Phase 01 established the four-crate Rust workspace: Core (headless gameplay), Content (chart compilation), Media (audio/decoding) and App (SDL3, egui and input). SDL3 owns the window, renderer and native textures; egui shares that canvas. The initial lab used a synthetic four-lane field with Arrow/Circle/Block, reverse, density and speed controls.

## Decisions
- SDL key edges carry timestamps; ignore repeat and clear pressed state on focus loss. Separate UI text/IME from lane input. The original F1 lab switch was not yet the later Vim navigation system.
- Request VSync or an explicit cap; skip continuous repaint when idle. Bounded CSV captures record application-loop intervals, work and input events, not physical presentation latency.
- Default to bundled SDL source builds provisionally; source building does not imply static linking. Native Wayland/X11, DPI, clipboard and audio-device compatibility required real-machine tests.

## Evidence and limits
Initial delivery checked TOML and shell syntax and Python summaries on synthetic CSV. Rust, renderer and real input tests were not executed in that delivery environment. The lab's input pulses and synthetic time did not constitute production scoring. Subsequent Phase 01 work integrated real timing and audio; the [release candidate](../phase03/release-candidate-validation.md) records later locked-build and backend evidence.
