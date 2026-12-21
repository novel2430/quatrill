# Changelog

All notable changes to Quatrill will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.0.1] - 2026-12-22

### Added

- Portable archives for Apple Silicon Macs (macOS 13+) and Windows x86_64, each with its own FFmpeg decoder.
- A headless `quatrill dev media-check` command to test audio, previews, artwork and video with the decoder selected by the application.

### Changed

- Linux, macOS and Windows now share the same CI checks and 20 media samples, including legacy MP3-in-WAV files with ID3 tags.
- Package builds validate cached FFmpeg files before reuse and check the decoder in the extracted package. Release assembly verifies package versions and checksums.

## [1.0.0] - 2026-12-19

### Added

- Four-crate Rust workspace (`quatrill-core`, `quatrill-content`, `quatrill-media`, `quatrill-app`) implementing a Linux-first 4K rhythm game with SDL3 and egui.
- StepMania/Etterna `.sm` and `.ssc` chart parsing via vendored `rssp-core`, MinaCalc v527 MSD/skillset calculation, and Wife3 judgment/scoring.
- CPAL-backed audio clock and mixer with external FFmpeg decoding for audio, artwork, avatars, and background video.
- Local SQLite song library with incremental scanning, fuzzy search, favorites, per-song offsets, and split `config.toml` / `state.toml` persistence.
- Keyboard-first UI with Standard and optional Vim navigation, built-in and custom TOML QDS themes, multiple NoteSkins, hit feedback, calibration, replay playback, and local analytics.
- Unified developer validation and benchmark tooling (`tools/validate.sh`, `tools/benchmark.sh`).
- Rootless Podman packaging pipelines for Debian 13 (`amd64` `.deb`) and Linux `x86_64` `.AppImage` with bundled FFmpeg and hicolor desktop icons.
- GitHub Actions workflows for automated CI validation, manual package builds, and tag-triggered draft releases.
