RSSP core source from supplied rssp-source.zip (workspace version 0.4.292).
Archive SHA-256: 439a4227847c3a5b111ff7c1165a1471d38aa6b12027a92c9f71384dd0953636
Upstream: https://github.com/pnn64/rssp
Upstream commit: `9e52485381d055f10012e59d3053e07f65b1cd06` (see `references/versions.lock`).
MIT license retained. The standalone Cargo manifest resolves upstream workspace fields.

Local modifications (v1.0.0 development cycle):
- Remove seven `#[cfg(test)]` module declarations pointing to the omitted upstream `crates/rssp/benches/support/` tree (`bpm`, `math`, `nps`, `parse`, `streams`, `timing`, and `lib`). These dangling paths also prevented rustfmt from traversing the vendored source.
- Remove the two tests in `duration.rs` and `nps.rs` that require the omitted `camellia_mix.ssc` fixture. Do not import the upstream chart into this repository.

All remaining source, including self-contained tests, is unchanged. The vendor library's standalone unit-test and doctest targets remain disabled in `Cargo.toml`; Quatrill's workspace tests continue to exercise its own integration paths. For the complete upstream test suite, use the pinned upstream checkout rather than this reduced vendor copy.
