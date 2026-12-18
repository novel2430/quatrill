# Quatrill Architecture

This document gives contributors a high-level map of Quatrill's workspace, crate boundaries, runtime lifecycle, gameplay pipeline, and persistent data layout.

## Workspace & Crate Dependencies

Quatrill is organized as a four-crate Rust workspace plus a vendored chart parser (`vendor/rssp-core`).

```mermaid
flowchart TD
    app["quatrill-app (bin: quatrill)"]
    content["quatrill-content (bins: chartcheck, librarycheck)"]
    media["quatrill-media"]
    core["quatrill-core"]
    rssp["vendor/rssp-core"]

    app --> core
    app --> content
    app --> media
    content --> core
    content --> rssp
```

| Crate | Responsibility | Key Dependencies |
| --- | --- | --- |
| `quatrill-core` | Pure gameplay logic: `CompiledChart`, 4-lane input state (`LaneState`), deterministic Wife3 judgment `Engine`, `AutoPlayer`, and pattern analysis. Zero external crate dependencies. | None |
| `quatrill-content` | Content ingestion and indexing: SM/SSC parsing adapter (`rssp-core`), beat/BPM/scroll timing (`LoadedChart`), MinaCalc v527 MSD/skillset calculation, background/asset resolution, and SQLite song library (`library`). | `quatrill-core`, `rssp-core`, `minacalc-rs`, `rusqlite`, `sha2` |
| `quatrill-media` | Real-time audio output and external media decoding: CPAL audio stream (`Audio`), lock-free command queue and mixer (`Command`), timestamped audio clock (`Snapshot`), and bounded FFmpeg process management for PCM audio, PAM video frames, and artwork. | `cpal`, `crossbeam-queue` |
| `quatrill-app` | Desktop application: CLI parser, SDL3 + egui window/canvas (`EguiCanvas`), `ActivityStack` and `FrameDriver` runtime, gameplay `Session`, NoteField renderer, QDS UI & navigation, calibration, replay playback, score storage, and analytics. | `quatrill-core`, `quatrill-content`, `quatrill-media`, `sdl3`, `egui-sdl3`, `nucleo-matcher`, `rusqlite`, `serde`/`toml` |

Keeping `quatrill-core` free of I/O, SDL, and audio dependencies allows judgment, replay, and pattern logic to be tested deterministically and reused by headless tools.

## Application Lifecycle & Session / Attempt Model

`main.rs` parses CLI arguments (`cli::parse`) before initializing SDL. Headless commands (`charts`, `analytics`, `dev scale`) run without opening a window. Graphical commands enter the single top-level runtime in `crates/app/src/ui/runtime.rs`.

### Runtime and Activity Stack

The runtime owns:

- **`FrameDriver`**: wraps the SDL3 `EventPump`, event queue, focus/close tracking, `Pacer` (absolute-deadline FPS limiter), and canvas presentation.
- **`ActivityStack`**: an owning stack of interactive views rooted at either the Library (normal launch) or a direct `Session` (`quatrill play` / `quatrill dev lab`).

```mermaid
stateDiagram-v2
    [*] --> Library : default launch
    [*] --> Session : play / dev lab / dev capture

    Library --> Scores : push
    Library --> Profile : push
    Library --> Settings : push
    Library --> Calibration : push
    Library --> ChartHistory : push
    Scores --> RecordedResults : push
    ChartHistory --> RecordedResults : push

    Library --> Session : launch chart
    RecordedResults --> Session : launch replay
    Session --> Library : finish / Esc
    Session --> RecordedResults : exit replay
    Session --> [*] : quit or direct-play exit
```

Idle browse screens (Library, Settings, Scores, Profile) are event-driven and wait on SDL events rather than spinning continuously. Active gameplay and visual calibration switch to paced rendering. On activity transitions, pending input events belonging to the outgoing activity are discarded while window/quit events are preserved.

### Session vs. Attempt

- A **`Session`** (`crates/app/src/session.rs`) is an owned gameplay or lab lifecycle for a loaded chart. It owns the CPAL `Audio` handle, background media loader, `Feedback` state, metrics/capture recorders, and the active `Game` instance. It advances one step per runtime iteration and returns `SessionExit::Back` or `SessionExit::Quit` when finished.
- An **Attempt** corresponds to a single run of `Game` (`crates/app/src/game.rs`) inside a `Session`—wrapping `quatrill_core::judgment::Engine`, `TimingContext`, optional `AutoPlayer` or `replay::Playback`, and hit feedback. Pressing retry (`F2`) resets `Game` and audio transport to start a new attempt without tearing down the `Session` or reloading the chart. Completed ranked attempts are persisted to the score store and fed into the analytics pipeline.

## Audio Clock, Judgment, and Rendering Flow

Gameplay timing is driven by the CPAL audio clock rather than frame delta accumulation.

```mermaid
sequenceDiagram
    participant SDL as SDL3 EventPump
    participant Session as Session / Game
    participant Core as quatrill-core Engine
    participant Media as quatrill-media Audio (CPAL)
    participant Canvas as EguiCanvas (SDL3 + egui)

    SDL->>Session: KeyDown / KeyUp (SDL monotonic ns timestamp)
    Session->>Media: Read clock Snapshot (playback time + monotonic anchor)
    Session->>Session: Map event timestamp + TimingContext offset -> chart time (us)
    Session->>Core: Judge edge (lane, chart time) -> Judgment + Wife3 score
    Core-->>Session: Judgment / hit offset / combo
    Session->>Media: Send lock-free Command (hit sound, pause, seek)
    Session->>Canvas: Draw NoteField & background directly to SDL Canvas
    Session->>Canvas: Paint egui HUD / Results overlay
    Canvas->>Canvas: Single SDL present
```

Key properties of this loop:

1. **Single monotonic time domain**: SDL3 event timestamps (`SDL_GetTicksNS`) are mapped against CPAL's `Snapshot` to compute chart time at the actual input event instant, independent of frame rate.
2. **Timing separation**: `TimingContext` separates judgment offset (`offset_ms`, per-song offset, and music rate) from visual scroll offset (`visual_offset_ms`).
3. **Single-canvas rendering**: `egui-sdl3` owns one SDL `Canvas`. Each frame, gameplay draws the background and NoteField directly onto the canvas, egui paints HUD/menus on top, and one `present()` executes.
4. **External decoding off the hot path**: Audio tracks, artwork, avatars, and background video are decoded in bounded, cancellable FFmpeg child processes (`quatrill-media::process`) rather than blocking the render or audio callback threads.

## Data Management

Quatrill never writes to user song directories. Persistent data is split by lifecycle and stored under XDG base directories:

| Data | Location (default) | Format & Owner | Notes |
| --- | --- | --- | --- |
| User configuration | `~/.config/quatrill/config.toml` | TOML (`ui::model::persistence`) | Controls, NoteField, theme, audio/display, global offsets, song roots. Loaded at startup; atomic writes refuse to clobber external edits. |
| UI & browsing state | `~/.config/quatrill/state.toml` | TOML (`ui::model::persistence`) | Selected pack/chart, favorites, recent list, panel widths, per-song offsets. Stored separately from `config.toml` so dotfiles stay clean. |
| Custom themes | `~/.config/quatrill/themes/*.toml` | TOML (`ui::qds::theme`) | User-defined QDS color palettes (`user:<name>`). |
| Song library index | `~/.cache/quatrill/library.db` | SQLite (`quatrill-content::library`) | Incremental scan cache of song roots, chart metadata, SHA-256 hashes, and cached MinaCalc MSD ratings. Rebuildable from song roots. |
| Scores, replays, analytics | `~/.local/share/quatrill/` | SQLite (`scores`, `replay`, `analytics`) | Ranked attempt records, per-note replay/operation journals, timing/pattern/progression analytics tables, and schema migrations. |

Replays store the recorded rate, offset, and operation journal so `replay::Playback` drives the same `quatrill_core::judgment::Engine` deterministically during playback and seeking.
