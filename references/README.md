# Local reference trees

Run from project root. Use your actual Etterna path; do not replace an existing reference directory. No clone is required to build R01.

```bash
mkdir -p references
ln -s /absolute/path/to/etterna references/etterna
# Relevant now
git clone https://github.com/vhspace/sdl3-rs.git references/sdl3-rs
git clone https://github.com/mxmgorin/egui-sdl.git references/egui-sdl
git clone https://github.com/pnn64/deadsync.git references/deadsync
# Useful in R02–R05; optional now
git clone https://github.com/RustAudio/cpal.git references/cpal
git clone https://github.com/pnn64/rssp.git references/rssp
git clone https://github.com/Glubus/minacalc-rs.git references/minacalc-rs
git clone https://github.com/pnn64/itgmania-reference-harness.git references/itgmania-reference-harness
bash tools/diagnostics/reference-versions.sh
```

The upstream default branch may be newer than the selected dependency; inspect tags or Cargo's downloaded crate source (`~/.cargo/registry/src/`) for the exact 0.4.0 and 0.18.4 implementation. Reference URLs for previously selected projects are carried over from the roadmap. Local clones have not been performed or validated here. Preserve license notices if reusing any source. `versions.lock` records checked-out commits; it is independent of Cargo.lock.
