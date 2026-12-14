# R06-R2.5-B — CLI Consolidation

## Scope and implementation

Baseline: `quatrill-current(9).zip` + accepted R2.5-A patch. This is the
second and final R2.5 round. Life/fail rules are unchanged. Cargo dependencies,
lockfile, score schema, analysis cache versions and replay format are unchanged.

- Replace the flat `Args` parser with `cli/{mod,parse,help,dispatch,tests}.rs`.
  Commands dispatch explicitly to Library/Direct roots or headless operations.
  Parse errors exit 2, operational errors exit 1, help/version exit 0. No
  compatibility parser; legacy options at the root report a migration hint.
  `args_os()` retains native path bytes. Numeric ranges, duplicate single-value
  options, conflicting VSync flags and inapplicable options are checked.
- `session/request.rs` owns the launch model: `SessionSource`, `PlayMode`,
  `Presentation`, `CapturePolicy` and `SessionRequest`. Library, replay, direct
  play, lab and capture share this boundary; replay metadata takes precedence.
  Session retains only `RunPolicy` for capture/termination and display metadata,
  not CLI parsing state or the full launch request. The single runtime and
  activity lifecycle remain in place. The real-time step/advance/draw methods
  are textually unchanged except `self.args` -> `self.policy`.
- `analytics backfill all` invokes the existing combined pipeline once, after
  initializing score storage. Both cache outcomes are reported separately in
  TSV; either failure returns an operational error without rolling back the
  other stage. Individual summaries/backfills preserve their formats.
- Move live benchmark tools to `dev capture renderer|gameplay|audio` and
  `--output`. Shared `tools/lib/cargo.sh` resolves the effective target path.
  `check.sh` invokes `check-cli.sh` with a release binary, isolated XDG data,
  invalid SDL driver names, generated chart, and expected exit-code checks.
  `docs/CLI.md` records commands, defaults and migration. Historical reports
  retain their original syntax.

## Test plan and local acceptance

```
git apply --check ~/Downloads/quatrill-p3-r06-r25-b.patch
git apply ~/Downloads/quatrill-p3-r06-r25-b.patch
./tools/check.sh benchmark-output/r06-r25-b
./tools/smoke.sh benchmark-output/r06-r25-b-smoke
```

`check.sh` runs workspace tests, release build and headless CLI tests. The
smoke script performs the same two 20s captures as before with unchanged
fixture/flags apart from command syntax. No additional extended manual run.
Optionally open Library and launch a song/replay once. No real score database
is needed for automated CLI checks. Existing presentation tests were moved
and eight additional unit-test declarations were added (423 -> 431 on Unix).

## Validation performed in the editing environment

- Reconstructed the baseline by applying R2.5-A to the supplied ZIP.
- Compared Session step/advance/draw section against baseline after replacing
  policy field names: identical.
- Bash syntax checked all current tools and the new helper.
- Mock-process verification: CLI harness success and incorrect-exit-code
  rejection; shared target helper handles spaces and rejects missing binary.
  These are checks of the harness, not execution of the Rust application.
- Cargo/rustc unavailable. Rust compile, actual headless CLI dispatch, SQLite
  integration in the release binary, graphical smoke and performance acceptance
  remain unverified in this environment.

## Intentional constraints and decisions

- The direct player still uses built-in Options and does not scan the Library
  or write personal scores. Library FPS overrides apply only to paced
  activities; event-driven browse pacing remains unchanged. Explicit CLI
  presentation and X-mod override selected Options. No configuration migration.
- Help is requested immediately after a command path, not interspersed with
  other options. The file is positional and precedes options in Play/Charts.
  Parser preserves path bytes; downstream non-UTF8 support is not asserted.
- Capture requires an output path; time limit is optional. Lab may specify
  its own optional output/time limit. Synthetic audio must be explicitly
  enabled before specifying buffer/rate. Output-directory behavior is retained
  for scripts that create directories for logs and Options before launching.
- No new dependencies. The parser intentionally supports separate tokens, not
  a general-purpose CLI grammar (`--flag=value`, completion, aliases).
- Tests protect existing behavior; this round does not claim new realtime
  optimization. R3 can build on the new stable command surface after acceptance.
