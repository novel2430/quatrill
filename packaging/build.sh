#!/usr/bin/env bash
set -euo pipefail
usage() {
    echo 'Usage: ./packaging/build.sh deb'
    echo 'Build and test a Debian 13 amd64 package using rootless Podman.'
    echo 'QUATRILL_MAINTAINER="Name <email>" overrides the configured Git identity.'
    echo 'QUATRILL_DEB_REVISION=1 sets the positive numeric Debian revision.'
}
case "${1:-}" in
    -h|--help) usage; exit 0 ;;
    deb) [[ $# == 1 ]] || { usage >&2; exit 2; } ;;
    *) usage >&2; exit 2 ;;
esac
cd -- "$(dirname -- "$0")/.."
root=$PWD
for tool in podman git tar; do
    command -v "$tool" >/dev/null || { echo "Missing host tool: $tool" >&2; exit 1; }
done
[[ $(uname -m) == x86_64 ]] || { echo 'Only Linux x86_64 is supported.' >&2; exit 1; }
[[ $(podman info --format '{{.Host.Security.Rootless}}') == true ]] || {
    echo 'Run with local rootless Podman, not sudo.' >&2; exit 1;
}
maintainer=${QUATRILL_MAINTAINER:-}
if [[ -z $maintainer ]]; then
    name=$(git config --get user.name || true)
    email=$(git config --get user.email || true)
    maintainer="$name <$email>"
fi
# Require an actual supplied identity, never fabricate a project address.
identity_re='^[^[:space:]<>][^<>]* <[^[:space:]<>@]+@[^[:space:]<>@]+>$'
[[ $maintainer != *$'\n'* && $maintainer != *$'\r'* && $maintainer =~ $identity_re ]] || {
    echo 'Set QUATRILL_MAINTAINER="Your Name <your-email>" or configure Git user.name/user.email.' >&2; exit 2;
}
revision=${QUATRILL_DEB_REVISION:-1}
[[ $revision =~ ^[1-9][0-9]*$ ]] || { echo 'Invalid QUATRILL_DEB_REVISION.' >&2; exit 2; }
mkdir -p dist
out=$(mktemp -d "$root/dist/deb-build.XXXXXX")
work=$(mktemp -d)
trap 'rm -rf -- "$work"; echo "Build evidence: $out"' EXIT
mkdir -p "$work/src" "$work/context"
# Include working-tree edits and new nonignored packaging files, but never the
# host target directory, Git metadata, Songs, home directory or local databases.
git ls-files -z --cached --others --exclude-standard -- \
    Cargo.toml Cargo.lock rust-toolchain.toml LICENSE THIRD_PARTY_NOTICES \
    crates vendor licenses assets tests packaging tools/setup-debian.sh |
    while IFS= read -r -d '' path; do
        if [[ -f $path || -L $path ]]; then printf '%s\0' "$path"; fi
    done | tar --null --verbatim-files-from -T - -cf - | tar -xf - -C "$work/src"
cp tools/setup-debian.sh rust-toolchain.toml "$work/context/"
cp packaging/deb/Containerfile "$work/context/"
git rev-parse HEAD > "$out/source-commit.txt"
git status --short --untracked-files=normal > "$out/source-status.txt"
# Archive identity includes uncommitted changes; no claim of a clean release.
(cd "$work/src" && find . -type f -print0 | sort -z | xargs -0 sha256sum) > "$out/source-files.sha256"
base=docker.io/library/debian:13
image=localhost/quatrill-deb-builder:13
podman build --force-rm --pull=missing --tag "$image" "$work/context" 2>&1 | tee "$out/image-build.log"
podman image inspect "$base" "$image" > "$out/images.json"
# A fresh target lives inside the disposable container. No host toolchain or
# target directory is visible. Default rootless root maps to the invoking user.
podman run --rm --userns=host --user 0:0 \
    -v "$work/src:/src:ro" -v "$out:/out:rw" \
    "$image" bash /src/packaging/deb/package.sh build "$maintainer" "$revision" \
    2>&1 | tee "$out/package-build.log"
packages=("$out"/*.deb)
[[ ${#packages[@]} == 1 && -f ${packages[0]} ]] || { echo 'Expected exactly one DEB.' >&2; exit 1; }
# No builder image, source tree, Rust, or compiler in the installation test.
podman run --rm --userns=host --user 0:0 \
    -v "${packages[0]}:/input/quatrill.deb:ro" \
    -v "$work/src/packaging/deb/package.sh:/test.sh:ro" \
    -v "$work/src/crates/content/tests/fixtures/patterns-v1.sm:/input/chart.sm:ro" \
    "$base" bash /test.sh test 2>&1 | tee "$out/install-test.log"
# Publish only after the clean installation gate passes. Logs are retained
# separately, including failed candidates, for diagnosis.
file=${packages[0]##*/}
mv -f -- "${packages[0]}" "$root/dist/$file"
printf 'PASS: %s\n' "$root/dist/$file"
