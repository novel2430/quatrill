# Audio foundation and clock mapping

> Quatrill v1.0.0 development cycle · Phase 01 · Historical engineering record.

## Outcome
CPAL became the sole audio-output path, leaving SDL3 responsible for window/render/input. The Rust mixer preallocates SFX voices, keeps independent music/SFX gain and uses bounded command/clock queues. Dense chord gain is attenuated by the square root of voice count; clipping is counted. Linear interpolation makes pitch follow playback rate; this is not bandlimited resampling.

## Timing and media decisions
- Map CPAL predicted device timestamps to SDL ticks using recent clock-offset observations (initial median window: 63). Keep submitted audio segments so queued pause/restart/rate commands do not prematurely move estimated audible position. Clamp to known submitted segments; track discontinuities and epochs.
- Decode local audio via an FFmpeg child (no shell) to stereo 48 kHz f32 PCM, with an initial 256 MiB bound. This avoided FFmpeg ABI/bindgen coupling. No file I/O or logging in the audio callback.
- Device format is negotiated; chart play requests 128 frames, later falls back to larger/default buffers on open/start failure. Requested size is not proof of physical latency or hardware xruns.

## Evidence and limits
Initial tests were authored for rate, EOF, bounded voices, epochs and outliers; real Rust/device execution was deferred. Internal clock residual target was P99 <2 ms; loopback or independent hardware measurement is required for end-to-end latency. Playback and callback error counts alone do not establish hardware xrun absence. See [performance](../phase03/benchmark-and-performance.md) and [final acceptance](../phase03/release-candidate-validation.md) for later measurements.
