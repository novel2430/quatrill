# quatrill(1) — Command-Line Interface

## NAME

`quatrill` — lightweight, low-latency 4K rhythm game and tooling for Linux

## SYNOPSIS

```text
quatrill [--color auto|always|never] [--songs DIR ...] [--library-db FILE] [--fps N] [--vsync|--no-vsync]
quatrill [--color auto|always|never] <COMMAND> [ARGS...]
quatrill --version | --help
quatrill <COMMAND> --help
```

## DESCRIPTION

Quatrill uses explicit subcommands; legacy flat flags are no longer accepted at the root. Running `quatrill` with no arguments opens the Library.

You can also invoke it from the repository via `cargo run --release --locked -p quatrill-app -- [ARGS...]`.

- Use separate option and value tokens (`--chart 0`, not `--chart=0`).
- Quote paths containing spaces. Use `./` for paths that start with `-`, or place a literal path after `--` where supported.
- The parser preserves OS path bytes verbatim; downstream simfile/library/media support is checked when loaded.

## COMMANDS

### Library (default)

```text
quatrill [--songs DIR ...] [--library-db FILE] [PRESENTATION OPTIONS]
```

Opens the song library UI.

- `--songs DIR` — Override library root directories (repeatable).
- `--library-db FILE` — Select an alternate Library cache database.

### `play` — Direct playback

```text
quatrill play FILE [OPTIONS]
```

Plays a single `.sm` / `.ssc` chart directly without opening the Library, score store, or analytics writer. Uses built-in defaults instead of saved Library options. `FILE` must precede options (or follow `--`).

- `--chart N` — Chart index (default: `0`).
- `--rate N` — Playback rate (`0.5`–`2.0`, default: `1.0`).
- `--music FILE` — Override audio file.
- `--buffer N` — Audio buffer size (`32`–`8192`, default: `128`).
- `--offset-ms N` — Global audio offset in ms (`-500` to `500`).
- `--xmod N` — X-Mod scroll multiplier (`0.25`–`10`).
- `--autoplay` — Enable unranked autoplay.
- `--exit-on-complete` — Exit automatically when the chart finishes.

In direct Play: `F2` retries, `F3` pauses, `Esc` quits.

### `charts` — Headless chart listing

```text
quatrill charts FILE
```

Prints available charts in `FILE` using plain, pipe-delimited output (unaffected by `--color`). `FILE` must precede `--` if used.

### `analytics` — Local analytics (headless)

```text
quatrill analytics summary activity   [--library-db FILE]
quatrill analytics summary patterns
quatrill analytics summary timing
quatrill analytics summary progression
quatrill analytics backfill patterns  [--library-db FILE]
quatrill analytics backfill timing    [--library-db FILE]
quatrill analytics backfill all       [--library-db FILE]
```

- Summaries do not trigger backfill, though they may initialize or migrate local score storage.
- Output uses plain TOML/TSV formats (unaffected by `--color`).
- `backfill all` runs the shared pipeline once and outputs three TSV columns: `stage`, `status`, `newly_analyzed`. A failed stage prints `error`/`NA` while successful stages remain committed (exits `1` if either fails).
- `--library-db FILE` is rejected on subcommands where it has no effect. To isolate personal data, set absolute `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, and `XDG_CACHE_HOME` before running.

### `dev` — Developer & benchmark commands

```text
quatrill dev lab [--idle] [--audio | --music FILE] [--output DIR] [--seconds S]
quatrill dev lab --simfile FILE [--chart N] [...]
quatrill dev capture renderer --output DIR [--seconds S] [--idle] [PRESENTATION OPTIONS]
quatrill dev capture gameplay FILE [PLAY OPTIONS] --output DIR [--seconds S] [--capture-options FILE] [--unattended]
quatrill dev capture audio --output DIR [--buffer N] [--seconds S]
quatrill dev scenario WORKSPACE CYCLES IDLE_SECONDS
quatrill dev scale COUNT NEW_DB
```

- **Capture bounds:** `--output DIR` is required. `--seconds S` must be finite in `(0, 3600]`; omitting it allows manual exit.
- **Lab & audio:** Chart-only options require `--simfile`. Synthetic `--buffer`/`--rate` require explicit `--audio` or `--music FILE`. Renderer capture is silent. `--idle` applies only to `lab` and `capture renderer`.
- **Gameplay capture:** Accepts `play` options. `--capture-options FILE` (requires `--autoplay`) loads an Options TOML; explicit presentation and X-mod flags override it. `--unattended` (requires both `--autoplay` and `--seconds`) skips automatic focus-loss/minimize pausing for that run only.
- **Benchmarks:** `scenario` and `scale` are benchmark-only (normally run via `tools/benchmark.sh`). **Never point them at personal data.** `scenario` runs internal transitions with unranked autoplay in an isolated workspace; `scale` exercises synthetic catalog/score queries without SDL against a new DB path.

## GLOBAL & PRESENTATION OPTIONS

### Presentation options

Accepted by Library, `play`, and graphical `dev` commands. These are transient overrides and are not saved to `config.toml`.

- `--fps N` — Frame cap (`0` = unlimited, or `1`–`1000`).
- `--vsync` — Enable VSync (disables additional software FPS cap if `--fps` is omitted).
- `--no-vsync` — Disable VSync.

Idle Library remains event-driven: `--fps` applies only to paced activities (gameplay and visual calibration).

### Terminal colors

`--color auto|always|never` must precede the command and all other options.

- `auto` *(default)* — Independently enables ANSI colors on stdout/stderr when the stream is a terminal, `TERM` is not `dumb`, and `NO_COLOR` is absent or empty. (On Windows, requires an already VT-enabled console.)
- `always` / `never` — Override environment detection. `always` emits ANSI even when redirected.

Colors use the terminal's standard ANSI palette for help, version, diagnostic labels, and errors. Structured outputs (`charts`, `analytics`, capture files, debug/benchmark records) always remain plain text.

```sh
quatrill --color never play song.sm
NO_COLOR=1 quatrill dev lab
quatrill --color always dev capture gameplay --help
```

## ENVIRONMENT

- `NO_COLOR` — Disables ANSI colors when non-empty (unless `--color always` is passed).
- `TERM` — Colors are disabled in `auto` mode when set to `dumb`.
- `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME` — Override data locations (absolute paths required).
- `QUATRILL_FEEDBACK_MODE`, `QUATRILL_DEBUG_RESULTS` — Developer diagnostic controls (unset by benchmark scripts when isolation is needed).

## EXIT CODES

| Code | Meaning |
| --- | --- |
| `0` | Success (including `--help` and `--version`) |
| `1` | Operational error |
| `2` | Invalid command or options (duplicate flags, conflicting `--vsync`/`--no-vsync`, missing args, or inapplicable flags; rejected before SDL startup) |

## MIGRATION

No legacy parser remains; passing old top-level flags prints a migration hint. See [Testing](Testing.md) for current scripts.

| Old form | New form |
| --- | --- |
| `--simfile FILE` | `play FILE` |
| `--simfile FILE --list-charts` | `charts FILE` |
| `--lab` | `dev lab` |
| `--lab --simfile FILE` | `dev lab --simfile FILE` |
| `--capture DIR` | `dev capture renderer --output DIR` |
| `--simfile FILE --capture DIR` | `dev capture gameplay FILE --output DIR` |
| `--audio` | `dev lab --audio` |
| `--audio --capture DIR` | `dev capture audio --output DIR` |
| `--analytics-summary` | `analytics summary activity` |
| `--pattern-summary` / `--timing-summary` | `analytics summary patterns` / `analytics summary timing` |
| `--progression-summary` | `analytics summary progression` |
| `--pattern-backfill` / `--timing-backfill` | `analytics backfill patterns` / `analytics backfill timing` |
