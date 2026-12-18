# Sourced by verification/benchmark tools, after changing to the repository.
# Resolve the effective Cargo target directory rather than assuming ./target.
cargo_release_bin() {
    local target
    target=$(cargo metadata --locked --no-deps --format-version 1 | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])') || return
    local bin="$target/release/$1"
    [[ -x "$bin" ]] || { printf 'Missing release binary: %s\n' "$bin" >&2; return 1; }
    printf '%s\n' "$bin"
}
