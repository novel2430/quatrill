# Quatrill command-line interface

R06-R2.5-B. Commands use explicit launch intent; the old flat flags are no
longer accepted at the root. No arguments opens the Library. Run the binary
`quatrill` (or `cargo run --release --locked -p quatrill-app --` followed by
its arguments). Run `<command> --help` immediately after the command path for
local help, or `--version` for the Cargo package version. Use separate option
and value tokens; paths with spaces must be quoted. The parser preserves OS
path bytes; downstream simfile/library/media support for a particular path is
not guaranteed by the parser. Use `./` for paths beginning with option tokens.

## Terminal colors

The global option `--color auto|always|never` must precede the command and
other options. The default is `auto`: color is selected independently for
stdout and stderr when the stream is a capable terminal, `TERM` is not `dumb`,
and `NO_COLOR` is absent or empty. Explicit `always`/`never` override the
environment; `always` deliberately emits ANSI even when redirected. Windows
auto mode requires an already VT-enabled console; no console state is changed.

```sh
quatrill --help
quatrill --color never play song.sm
NO_COLOR=1 quatrill dev lab
quatrill --color always dev capture gameplay --help
```

Colors use the terminal's standard ANSI palette, not a fixed RGB theme.
Help, version, app diagnostic labels and errors are styled; no charts or
cursor-control UI. `charts` and Analytics stdout, all capture data files,
and debug/benchmark records remain plain even with `--color always`.
Underlying media-library diagnostics are unchanged. This is transient process
presentation, not a saved game setting.

## Player commands

| Command | Purpose |
| --- | --- |
| `quatrill` | Library |
| `quatrill --songs DIR [--songs DIR ...]` | Set Library roots (existing root persistence behavior) |
| `quatrill --library-db FILE` | Select Library cache |
| `quatrill play FILE [OPTIONS]` | Direct SM/SSC playback |
| `quatrill charts FILE` | Headless chart listing (existing pipe-delimited fields) |

Direct Play has no Library, personal score store or analytics writer. It uses
built-in Options, not saved Library Options, as before. `play` and `charts`
take the file first, before options. A literal path may follow `--`.

Play options: `--chart N` (default 0), `--rate N` (0.5..2, default 1),
`--music FILE`, `--buffer N` (32..8192, default chart request 128),
`--offset-ms N` (-500..500), `--xmod N` (0.25..10), `--autoplay`,
`--exit-on-complete`. Autoplay remains unranked. F2 retries, F3 pauses,
Esc quits direct Play (returns to the source in Library-launched gameplay).

Presentation options on Library, Play and developer graphical commands:
`--fps N` (0 unlimited or 1..1000), `--vsync` or `--no-vsync`. These are
transient overrides, not settings writes. Explicit options override the
selected session Options; explicit `--vsync` without FPS selects no additional
software cap. Idle Library remains event-driven: the FPS override applies to
paced activities (Gameplay/visual calibration), not a continuous Library loop.
Library retains its existing VSync policy outside paced activities.

## Local analytics (headless)

```
quatrill analytics summary activity [--library-db FILE]
quatrill analytics summary patterns
quatrill analytics summary timing
quatrill analytics summary progression
quatrill analytics backfill patterns [--library-db FILE]
quatrill analytics backfill timing [--library-db FILE]
quatrill analytics backfill all [--library-db FILE]
```

Summaries do not trigger backfill but may initialize/migrate local score
storage. Individual commands retain prior TOML/TSV formats. Combined backfill
calls the shared attempt pipeline once and prints three TSV columns: stage,
status, newly_analyzed. A failed stage emits `error`/`NA`; successful stages
remain committed. Exit status 1 if either failed. The library DB option is
rejected where it has no effect. To isolate personal data set absolute XDG
config/data/cache directories before running.

## Developer commands

```
quatrill dev lab [--idle] [--audio | --music FILE]
quatrill dev lab --simfile FILE --chart 0
quatrill dev capture renderer --output DIR --seconds 20 --fps 120 --no-vsync
quatrill dev capture gameplay FILE --autoplay --output DIR --seconds 20
quatrill dev capture audio --output DIR --buffer 128 --seconds 20
quatrill dev scenario WORKSPACE CYCLES IDLE_SECONDS
quatrill dev scale COUNT NEW_DB
```

Capture requires `--output DIR`; omitting `--seconds` allows manual exit.
Seconds must be finite and in (0,3600]. Existing output-directory behavior is
retained; tools choose new directories. `dev lab` accepts optional output and
seconds; chart-only options require `--simfile`. Synthetic `--buffer`/`--rate`
require explicit audio (`--audio` or `--music FILE`); renderer capture is
silent. Synthetic idle can be selected for Lab or renderer capture only.
Gameplay capture accepts Play options, and `--capture-options FILE` (requires
`--autoplay`) loads existing Options TOML, normalized as before. Explicit
presentation and X-mod arguments override loaded Options. `--unattended` is
accepted only by `dev capture gameplay` with both `--autoplay` and `--seconds`;
it bypasses the automatic focus-loss/minimize pause for this capture only.
Normal play and other captures retain their existing focus behavior. Close
requests and explicit transport controls still work. Replay uses its
recorded rate/offset independently of caller defaults. The existing developer
environment variables `QUATRILL_FEEDBACK_MODE`, `QUATRILL_DEBUG_RESULTS` retain
their behavior. Benchmark scripts unset them when isolation is required.

`dev scenario` and `dev scale` are benchmark-only commands, normally invoked
through `tools/benchmark.sh`. The coordinator prepares a dedicated workspace,
synthetic charts and isolated XDG directories for the scenario; scale requires
a new score database path. Never point these commands at personal data.
Scenario exercises internal production runtime transitions with unranked
Autoplay; scale exercises synthetic catalog and score queries without SDL.

## Exit codes and migration

0: success (including help/version); 1: operational error; 2: invalid command
or options. Duplicate single-valued flags, conflicting VSync flags, missing
arguments and inapplicable flags are rejected before SDL startup.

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

No legacy parser remains; old top-level flags emit a migration hint. Historic
reports describe their original versions; active scripts are migrated. See
[Testing](Testing.md).
