# Developer tools

Run from the repository root. See [Testing](../docs/Testing.md) for scope,
arguments, evidence and limitations.

| Entry | Purpose |
| --- | --- |
| `validate.sh --ci` | Native CI checks without a private Songs directory |
| `validate.sh --quick` | Everyday correctness checks |
| `validate.sh --full --songs ROOT` | Headless release gate |
| `validate.sh --case NAME` | Targeted correctness check |
| `benchmark.sh --quick / --full / --soak / --all` | Performance measurement suites |
| `benchmark.sh --case NAME` | Targeted performance capture |
| `diagnostics/` | Independent reference, Replay, autoplay and specialized experiments |
| `check-env.sh`, `setup-debian.sh` | Development environment |
| `lib/` | Internal implementation and tool tests; not parallel public entry points |

Prefer Rust tests for new correctness coverage and extend the existing validation
or benchmark coordinator for new routine checks. Add a diagnostic only when it
has independent value. Do not create permanent phase/round/patch-specific scripts
or compatibility wrappers for removed tools. Reuse internal capture/reporting
helpers. Use the standard library, isolated data/config directories and explicit
read-only local inputs. Never default to a player's score database or write into
Songs. A targeted result must not claim full release coverage.

Historical reports retain their original command names; this index and Testing
are authoritative for current tools.
