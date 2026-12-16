# Phase03-R06-R4-A — Automated Regression

## Baseline and intent

- Baseline: `07a07a79d3ba3f79ff8b8f975d889da5f4222f3f`, supplied `quatrill-current(10).zip`.
- Independently extracted the project R2.5 archive (`94bab1d6a119123fed3f1c2a3d8c60373b3c8177`) and applied R3-A, R3-B, R3-B-Fix1, R3-C and R3-C-Memory in that order. Before changes, `diff -qr` on `crates/` and `tools/`, and comparison of `Cargo.lock`, showed no differences. The prior accepted Soak archive recorded the dirty R3 tree, not this later commit ID; source comparison supports carrying the performance evidence forward. R4-A does not modify production logic or dependencies.
- R4-A establishes an automated correctness gate; it does not certify release yet. No new features, performance benchmark or Soak.

## Changes

1. `tools/validate.sh` and `tools/lib/validate.py`: one locked workspace test, one locked release build of the workspace binaries, existing CLI process checks, Python tests, explicit FFmpeg integration fixtures, synthetic SM/SSC corpus and cold/warm cache checks, bounded real chart parser/MSD/autoplay checks at 0.8x/1x/1.5x, Clippy and advisory rustfmt check. Uses the existing benchmark process runner for timeout and process-group cleanup. Checks actual coverage and requires perfect autoplay on the simple synthetic tap fixtures. Real corpus imperfect counts are retained, not equated with correctness failures (the check is settlement/determinism). Empty corpus cannot silently pass.
2. A new output directory contains isolated XDG paths, generated fixtures, environment and source/binary identities, commands, exit/timeout information, logs, a Markdown report, TSV and JSON, and an archive. No fixture/DB or personal profile is bundled; chart paths and diagnostics in logs, and formatting diffs, may still be present. No local song writes. Default headless run does not start SDL windows or audio capture.
3. Five new Rust regression tests: actual preferences disk persistence and failure preserving previous file; malformed preferences; failing score INSERT preserving old score and allowing recovery; corrupt database rejection without replacement; missing audio and invalid preview range. Faults injected only into test fixtures; no production code modified. Existing tests already cover malformed simfiles, cancellation, migrations, replay integrity, note timing, etc.
4. Five new Python tests cover corpus counts, warm cache invariants, XDG isolation/fixture structure, fail/incomplete/advisory policy and timeout/failure/archive isolation. `docs/Validation_Coverage.md` maps M01–M12 plus R05 features to evidence and remaining acceptance; `docs/Testing.md` and README describe the new entry point.

## Verification in the development container

- PASS: 19 Python tests (14 existing + 5 new): `python3 -B -m unittest discover -s tools/lib -p 'test_*.py' -v`.
- PASS: real validation invocation with missing toolchain correctly exited 1, preserved Python PASS, marked remaining stages UNVERIFIED, and produced `results.tar.gz` without isolated data.
- PASS: shell syntax and Git diff checks; patch applied to a clean copy of the supplied snapshot.
- UNVERIFIED: Rust compile/test, FFmpeg Rust fixtures, actual synthetic/real parser/MSD/autoplay scans, Clippy/rustfmt; cargo/rustc are absent in this container. No test count or release correctness is claimed for these.

## Local acceptance

```sh
./tools/validate.sh --songs "$HOME/.local/share/etterna/Songs"
```

One command, no GUI or gameplay. Upload its `results.tar.gz` even on failure. The default real corpus limit is 500 files; the gate requires at least 500 files and 500 compiled 4K charts. If the actual root differs, supply that root explicitly. Without `--songs`, that stage remains UNVERIFIED; required unverified coverage returns 2 rather than certifying release. Required failures return 1; all required stages passing returns 0. Formatting is advisory (existing style is not uniformly rustfmt-formatted); Clippy errors block, warnings are logged, no automatic rewriting. The timeouts are protective ceilings, not runtime estimates.

## R4-B handoff / unresolved limitations

- Review actual workspace, corpus, media and lint results; fix only real blockers.
- Review already collected R3 results (including 30-minute Soak) and ensure source/build comparability; no repeated performance test unless a relevant code change invalidates that evidence.
- Real physical interaction, ranked save, Replay route, Profile and settings persistence, visuals/Toast, X11/Wayland and device-failure UI behavior still need manual or explicit targeted smoke acceptance. No new native Etterna oracle run; committed golden fixtures are not full parser/timing/scoring parity. GPU, hardware xrun, physical latency, Soak growth attribution remain limited as recorded in R3.
- No RC tag/version bump, release freeze, or packaging in R4-A.
