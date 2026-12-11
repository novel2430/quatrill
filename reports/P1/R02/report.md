# P1-R02 — Audio Foundation (source delivery)

Status: implementation candidate, pending local build and device tests. B v0.1 / Tech Stack v0.4 remain authoritative.

## Setup

On Debian: `sudo apt install ffmpeg libasound2-dev libpulse-dev libpipewire-0.3-dev libclang-dev clang pkg-config`. CPAL 0.18.2 uses native PipeWire and PulseAudio features with ALSA available. SDL3 remains window/render/input only.

`cargo build --workspace` and `cargo test --workspace`; use `cargo run --release -p quatrill-app -- --audio` for a continuous 120 BPM metronome. `--music /path/file.ogg` predecodes a real song, `--buffer 128` requests (not guarantees) a callback buffer size, `--rate 0.8` sets initial speed. Without audio flags R01 behavior remains. DFJK triggers test SFX, F1 enables UI text. Audio Lab has pause/restart, rate, independent music and sound volume, and three synthesized effects. Synthetic animation uses estimated song position; it is not a true chart yet. End-of-file freezes song clock; restart to replay. Pause is music-only, so SFX still works. The button tracks requested state, not EOF confirmation.

## Implementation and limitations

- CPAL supplies output callbacks and predicted device timestamps. SDL ticks are sampled at callback entry; median of 63 recent clock-offset observations maps the CPAL domain to SDL. A bounded history of audio segments prevents a future pause/restart/rate command from jumping the currently estimated audible time. Time is estimated, not a measured DAC clock. Clock queries clamp to the known submitted segment; backend discontinuities may cause stalls/jumps. Drift correction, transport calibration and physical verification remain open.
- Native Rust mixer, preallocated SFX pool, independent gain, linear source-rate interpolation (pitch follows rate). No file I/O or logging in audio callback. Bounded queues report overflow. Dense chords attenuated by sqrt(voice count); hard clipping counter is a diagnostic. This is basic interpolation, not bandlimited resampling; high-rate aliasing, click-free transport and effect tuning remain open.
- **Temporary decoder decision:** FFmpeg executable used as a predecode adapter (no shell, stereo 48kHz float32, bounded 256 MiB). It is not an ffmpeg-next binding yet. This keeps the first CPAL test independent of FFmpeg ABI/bindgen issues; the native adapter and streaming video remain later work. Does not preserve original stream PTS/edit lists as chart offsets; evaluate real packs in R03. Entire audio fits memory only up to ~699 s at 48k stereo float32. No networking or video playback in R02.
- Device uses default output format (common float/integer formats, mono/stereo supported; extra channels silent). Unsupported default sample format or buffer requests produce explicit errors. No automatic device reconnection. CPAL error callback count is not a true hardware xrun counter.
- SFX event measurement estimates first output buffer containing the command; when muted or voices stolen a recorded request may not produce an audible hit. Input-feedback sound, not scoring. No per-judgment logic.
- R01 rendering and input unchanged except clock source and new debug window. No user Cargo.lock provided; Cargo updates it locally.

## Verify

- [ ] `cargo build --workspace` / `cargo test --workspace`
- [ ] `--audio`: audible steady metronome; DFJK SFX independently audible, polyphonic and no clipping/noise.
- [ ] `--music FILE`: test MP3, OGG, WAV, pause, resume, restart, EOF and 0.5x/1.0x/1.5x rates.
- [ ] Buffer sweep `bash tools/bench-audio.sh default 30`, then 128/256/512; some requests may be unsupported. Press DFJK repeatedly during captures; no inputs means latency stats null.
- [ ] Run `bash tools/bench-audio.sh default 1800` with metronome; inspect stream errors, queue drops, callback cadence and mapping residuals, plus subjective listening. R01 frame capture caps at 120k records; R02 callback CSV is streamed separately for full run.
- [ ] Check low FPS (`--fps 30`) and window interaction; audio should keep playing without blocking. Use high refresh baseline too.
- [ ] Compare P99 absolute mapping residual against provisional 2 ms internal target. This does NOT establish physical accuracy. Hardware loopback/recording or another independent measurement is needed to validate end-to-end latency and actual drift. Use `pw-top` ERR counters for PipeWire as supplementary xrun evidence if available, not CPAL errors alone.

Files: audio_clock.csv, audio_hits.csv, audio_environment.txt, audio-summary.json, and R01 frame/input captures. Source tests cover rate, EOF, bounded voices, clock epochs and timestamp outliers; not run in delivery environment.

References: https://docs.rs/cpal/0.18.2/cpal/traits/trait.DeviceTrait.html ; https://docs.rs/cpal/0.18.2/cpal/struct.OutputStreamTimestamp.html ; https://github.com/RustAudio/cpal ; https://ffmpeg.org/ffmpeg.html
