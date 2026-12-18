# Source provenance and license audit

> Quatrill v1.0.0 development cycle · Phase 03 · Historical engineering record.

Scope: source provenance and GPL-3.0-only license compliance only. No game
code, dependency selection, repository cleanup, README, CI or packaging
changes. This patch replaces the unapplied initial license patch.

## Evidence and results

- Source snapshot: `quatrill-current.zip`; supplied Etterna, rssp and
  minacalc-rs source archives. Known ports: Wife3, judgment/grade and player
  rating; existing Etterna MIT text retained. rssp source files (16) match
  the supplied upstream archive; its license is retained. MinaCalc C++
  comparison: 68 of 71 files identical to the supplied Etterna source tree;
  three files differ for standalone/SSR/interval handling.
- Original evidence archive SHA256:
  `4689335a992581024cdb4b3d4474c92b6c4c5969c7148494e0f64f029de798a6`.
- Follow-up archive SHA256:
  `0777d955ce8f21608dc775ec8bc4fe2f378a7b5839d965b1dfa10427bd90a976`.
- Cargo.lock SHA256:
  `361b09b72a71c7bbafb225295f14cfa45f972d1ce98ec9c674595045877df6dd`.
  Both evidence lockfiles match the snapshot byte-for-byte.
- Default Linux metadata graph: 156 packages, 151 registry and five local;
  system SDL graph: 147 packages, 142 registry and five local (subset).
  151/151 registry manifests collected and matched to declared licenses.
  816 recorded evidence file hashes verified across the two archives.
- 140/151 packages have at least one collected notice-like file; 11 have
  no standalone notice file in the supplied evidence. 346 notice-file
  references, 164 unique byte sequences, deduplicated with an index.
  A file being present does not establish that all notices for that crate
  or every embedded asset are complete.
- All resolved declarations screened: **no explicit GPLv3 incompatibility
  identified; no dependency replacement recommended**. This is not a legal
  certification or a final binary-content audit. The full Cargo.lock has
  213 registry entries; other targets are outside this Linux screen.

## Compatibility and actions

| Item | Result and action |
| --- | --- |
| L01 MinaCalc | Published manifests and README declare MIT; retain Etterna MIT, add binding author attribution and MIT terms. A separate binding copyright/license file was not supplied or recovered; do not invent one. |
| L02 registry | 151/151 declared licenses screened. Preserve collected texts with path/hash index. Eleven packages without standalone notices listed separately; Apache-2.0 selected where available, MIT-only terms preserved. |
| L03 nucleo-matcher | MPL-2.0 text preserved; collected Rust-source marker scan found no secondary-license exclusion. Preserve MPL notices and fulfill section 3.3/source duties for combined distribution. |
| L04 fonts | Exact collected OFL, UFL and emoji-icon MIT notices retained; Hack/Bitstream Vera/DejaVu attribution and terms added. Actual embedded font binaries and copyright strings not collected. |
| L05 native | SDL 3.4.14 root Zlib, bundled component notices, SQLite wrapper license and SQLite 3.50.2 amalgamation header collected. SQLite core public-domain statement documented. Actual final native build/link set still needs to be identified. |

MIT, Apache-2.0, BSD, ISC, Zlib and Unlicense alternatives are compatible
with GPLv3; `self_cell 1.3.0` offers Apache-2.0 OR GPL-2.0-only, so select
Apache-2.0. Legacy slash-separated dual declarations were screened as
alternatives. Unicode-3.0 and Apache-2.0 WITH LLVM-exception declarations
are not explicit GPLv3 conflicts. Font assets retain their separate terms.
The `sdl3` feature graph includes image/mixer/ttf source packages; their
optional embedded GPLv2/LGPL or other notice files are not evidence that
these components are linked. R06 ELF evidence showed SDL3, not those add-on
libraries. Do not infer final binary compatibility from Cargo metadata alone.

## Remaining release-specific obligations

Source-tree license declaration and collection are ready to apply. Do not
mark binary-distribution compliance fully verified. No additional broad
collection run is required at this point. For the actual R07 release build:

- Resolve exact missing component notices using the pinned VCS references
  in supplemental-attribution.txt, preserving any source copyright notices.
  AccessKit and profiling MIT terms were also found upstream; the egui
  project's current MIT attribution was found, but the exact pinned text
  was not retrieved. MinaCalc published packages declare MIT but have no
  separate notice file in the supplied evidence. Cookie-factory, dasp_sample,
  egui-sdl3 and egui-family exact standalone notice completeness remains open.
- Confirm actual font names, name-table copyright/license strings and all
  font-specific notices from the embedded binaries. The three supplied
  font license files alone do not establish complete font attribution.
- Identify actual native components and their configuration, excluding
  unused add-ons; include any additional applicable notices. If FFmpeg is
  bundled, handle its own licensing separately.
- Provide corresponding source under GPLv3 (including necessary dependency
  sources, patches, and build/install scripts, subject to applicable
  exceptions); preserve MPL obligations. This is a packaging decision,
  not a reason to change the current dependency choices.

References:
https://www.gnu.org/licenses/license-list.html
https://www.mozilla.org/en-US/MPL/2.0/combining-mpl-and-gpl/
https://sqlite.org/copyright.html
https://github.com/Glubus/minacalc-rs
https://github.com/emilk/egui/blob/main/LICENSE-MIT
https://github.com/source-foundry/Hack/blob/master/LICENSE.md
https://raw.githubusercontent.com/AccessKit/accesskit/a55d3e1a18bb9ef0e4bccc9083fb13c3e0ad8969/LICENSE-MIT
https://raw.githubusercontent.com/aclysma/profiling/8271551172eb6fa4cba47369aedd93790c623df9/LICENSE-MIT

## Validation and scope boundary

Root GPLv3 license text matches system canonical GPL-3 text; all four
first-party manifests inherit workspace `GPL-3.0-only`; vendor manifests
and existing source notices are unchanged. Cargo.lock unchanged. No Rust
build or gameplay tests run; only license metadata and text changes.
Notice files preserve upstream text; combined notice line endings normalized
and original file hashes retained. No history/README/CI/formatting or code
changes. Do not start R1-03–05 without user discussion.
