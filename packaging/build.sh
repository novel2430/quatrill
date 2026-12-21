#!/usr/bin/env bash
set -euo pipefail
usage() {
    echo 'Usage: ./packaging/build.sh deb | appimage | windows | all'
    echo 'Build and test packages using rootless Podman on Linux x86_64.'
    echo 'QUATRILL_MAINTAINER="Name <email>" overrides the configured Git identity.'
    echo 'QUATRILL_DEB_REVISION=1 sets the positive numeric Debian revision.'
    echo 'QUATRILL_DEBIAN_MIRROR=http://mirror/debian/ sets a direct Debian APT mirror (including sibling debian-security).'
    echo 'QUATRILL_UBUNTU_MIRROR=http://mirror/ubuntu/ sets a direct Ubuntu APT mirror for AppImage and Windows builders.'
    echo 'QUATRILL_PODMAN_NETWORK=host optionally overrides Podman network mode (e.g. for local host proxies).'
    echo 'QUATRILL_FFMPEG_CACHE_DIR=/path/to/cache optionally caches AppImage FFmpeg build inputs/outputs across container builds.'
}
case "${1:-}" in
    -h|--help) usage; exit 0 ;;
    deb|appimage|windows|all) [[ $# == 1 ]] || { usage >&2; exit 2; } ;;
    *) usage >&2; exit 2 ;;
esac
target=$1
cd -- "$(dirname -- "$0")/.."
root=$PWD
for tool in podman git tar; do
    command -v "$tool" >/dev/null || { echo "Missing host tool: $tool" >&2; exit 1; }
done
[[ $(uname -m) == x86_64 ]] || { echo 'Only Linux x86_64 is supported.' >&2; exit 1; }
[[ $(podman info --format '{{.Host.Security.Rootless}}') == true ]] || {
    echo 'Run with local rootless Podman, not sudo.' >&2; exit 1;
}
build_target() (
    local_target=$1
    if [[ $local_target == deb ]]; then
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
    fi
    mkdir -p dist
    out=$(mktemp -d "$root/dist/$local_target-build.XXXXXX")
    work=$(mktemp -d)
    trap 'rm -rf -- "$work"; echo "Build evidence: $out"' EXIT
    mkdir -p "$work/src" "$work/context"
    # Include working-tree edits and new nonignored packaging files, but never the
    # host target directory, Git metadata, Songs, home directory or local databases.
    git ls-files -z --cached --others --exclude-standard -- \
        .cargo Cargo.toml Cargo.lock rust-toolchain.toml LICENSE THIRD_PARTY_NOTICES \
        crates vendor licenses assets tests packaging tools/setup-debian.sh tools/lib/check-cli.sh |
        while IFS= read -r -d '' path; do
            if [[ -f $path || -L $path ]]; then printf '%s\0' "$path"; fi
        done | tar --null --verbatim-files-from -T - -cf - | tar -xf - -C "$work/src"
    cp "$work/src/tools/setup-debian.sh" "$work/src/rust-toolchain.toml" "$work/context/"
    cp "$work/src/packaging/$local_target/Containerfile" "$work/context/"
    cp "$work/src/packaging/ffmpeg.flags" "$work/context/"
    net_args=()
    if [[ -n ${QUATRILL_PODMAN_NETWORK:-} ]]; then
        net_args+=(--network "$QUATRILL_PODMAN_NETWORK")
    fi
    build_args=("${net_args[@]}")
    if [[ $local_target == appimage ]]; then
        cp "$work/src/packaging/appimage/"{sources.lock,prepare.sh,apt-mirror.sh} "$work/context/"
        build_args+=(--build-arg "QUATRILL_UBUNTU_MIRROR=${QUATRILL_UBUNTU_MIRROR:-}")
        if [[ -n ${QUATRILL_FFMPEG_CACHE_DIR:-} ]]; then
            mkdir -p "$QUATRILL_FFMPEG_CACHE_DIR"
            build_args+=(-v "$(realpath "$QUATRILL_FFMPEG_CACHE_DIR"):/cache:rw")
        fi
    elif [[ $local_target == windows ]]; then
        cp "$work/src/packaging/windows/"{sources.lock,prepare.sh} "$work/context/"
        cp "$work/src/packaging/appimage/apt-mirror.sh" "$work/context/"
        build_args+=(--build-arg "QUATRILL_UBUNTU_MIRROR=${QUATRILL_UBUNTU_MIRROR:-}")
    else
        cp "$work/src/packaging/deb/apt-mirror.sh" "$work/context/"
        build_args+=(--build-arg "QUATRILL_DEBIAN_MIRROR=${QUATRILL_DEBIAN_MIRROR:-}")
    fi
    git rev-parse HEAD > "$out/source-commit.txt"
    git status --short --untracked-files=normal > "$out/source-status.txt"
    # Archive identity includes uncommitted changes; no claim of a clean release.
    (cd "$work/src" && find . -type f -print0 | sort -z | xargs -0 sha256sum) > "$out/source-files.sha256"
    if [[ $local_target == deb ]]; then
        base=docker.io/library/debian:13
        image=localhost/quatrill-deb-builder:13
    elif [[ $local_target == appimage ]]; then
        base=docker.io/library/ubuntu:24.04
        image=localhost/quatrill-appimage-builder:24.04
    else
        base=docker.io/library/ubuntu:24.04
        image=localhost/quatrill-windows-builder:24.04
    fi
    if [[ $local_target == appimage && -n ${QUATRILL_APPIMAGE_BUILDER_ID:-} ]]; then
        image=$QUATRILL_APPIMAGE_BUILDER_ID
    else
        podman build --force-rm --pull=missing --iidfile "$work/image-id" --tag "$image" "${build_args[@]}" "$work/context" 2>&1 | tee "$out/image-build.log"
    fi
    if [[ $local_target == appimage && ${QUATRILL_PREPARE_ONLY:-} == 1 ]]; then
        test -s "$work/image-id"
        cp "$work/image-id" "$root/dist/appimage-builder-id"
        return
    fi
    podman image inspect "$base" "$image" > "$out/images.json"
    if [[ $local_target == deb ]]; then
        # A fresh target lives inside the disposable container. No host toolchain or
        # target directory is visible. Default rootless root maps to the invoking user.
        podman run --rm --userns=host --user 0:0 "${net_args[@]}" \
            -v "$work/src:/src:ro" -v "$out:/out:rw" \
            "$image" bash /src/packaging/deb/package.sh build "$maintainer" "$revision" \
            2>&1 | tee "$out/package-build.log"
        packages=("$out"/*.deb)
        [[ ${#packages[@]} == 1 && -f ${packages[0]} ]] || { echo 'Expected exactly one DEB.' >&2; exit 1; }
        # No builder image, source tree, Rust, or compiler in the installation test.
        podman run --rm --userns=host --user 0:0 "${net_args[@]}" \
            --env "QUATRILL_DEBIAN_MIRROR=${QUATRILL_DEBIAN_MIRROR:-}" \
            -v "$work/src/packaging/deb/apt-mirror.sh:/apt-mirror.sh:ro" \
            -v "${packages[0]}:/input/quatrill.deb:ro" \
            -v "$work/src/tests/fixtures/media:/input/media:ro" \
            -v "$work/src/packaging/deb/package.sh:/test.sh:ro" \
            -v "$work/src/crates/content/tests/fixtures/patterns-v1.sm:/input/chart.sm:ro" \
            "$base" bash /test.sh test 2>&1 | tee "$out/install-test.log"
        # Publish only after the clean installation gate passes. Logs are retained
        # separately, including failed candidates, for diagnosis.
        file=${packages[0]##*/}
        mv -f -- "${packages[0]}" "$root/dist/$file"
        printf 'PASS: %s\n' "$root/dist/$file"
    elif [[ $local_target == appimage ]]; then
        podman run --rm --userns=host --user 0:0 "${net_args[@]}" \
            -v "$work/src:/src:ro" -v "$out:/out:rw" \
            "$image" bash /src/packaging/appimage/package.sh build \
            2>&1 | tee "$out/package-build.log"
        packages=("$out"/*.AppImage)
        [[ ${#packages[@]} == 1 && -f ${packages[0]} ]] || { echo 'Expected exactly one AppImage.' >&2; exit 1; }
        # Fresh containers, only desktop runtime libraries; no system FFmpeg.
        for distro in ubuntu:24.04 debian:13; do
            tag=${distro/:/-}
            test_args=()
            if [[ $distro == ubuntu:24.04 ]]; then
                test_args+=(--env "QUATRILL_UBUNTU_MIRROR=${QUATRILL_UBUNTU_MIRROR:-}"
                    -v "$work/src/packaging/appimage/apt-mirror.sh:/apt-mirror.sh:ro")
            else
                test_args+=(--env "QUATRILL_DEBIAN_MIRROR=${QUATRILL_DEBIAN_MIRROR:-}"
                    -v "$work/src/packaging/deb/apt-mirror.sh:/apt-mirror.sh:ro")
            fi
            podman run --rm --pull=missing --userns=host --user 0:0 "${net_args[@]}" "${test_args[@]}" \
                -v "${packages[0]}:/input/Quatrill.AppImage:ro" \
                -v "$work/src/packaging/appimage/package.sh:/test.sh:ro" \
                -v "$work/src/crates/content/tests/fixtures/patterns-v1.sm:/input/chart.sm:ro" \
                -v "$work/src/tests/fixtures/media:/input/media:ro" \
                "docker.io/library/$distro" bash /test.sh test \
                2>&1 | tee "$out/install-test-$tag.log"
        done
        file=${packages[0]##*/}
        mv -f -- "${packages[0]}" "$root/dist/$file"
        printf 'PASS: %s\n' "$root/dist/$file"
    else
        podman run --rm --userns=host --user 0:0 "${net_args[@]}" \
            -v "$work/src:/src:ro" -v "$out:/out:rw" \
            "$image" bash /src/packaging/windows/package.sh build \
            2>&1 | tee "$out/package-build.log"
        packages=("$out"/*.zip)
        [[ ${#packages[@]} == 1 && -f ${packages[0]} ]] || { echo 'Expected exactly one Windows zip.' >&2; exit 1; }
        podman run --rm --userns=host --user 0:0 \
            -v "${packages[0]}:/input/Quatrill-windows.zip:ro" \
            -v "$out/zip-files.sha256:/input/zip-files.sha256:ro" \
            -v "$work/src/packaging/windows/package.sh:/test.sh:ro" \
            "$image" bash /test.sh test 2>&1 | tee "$out/archive-test.log"
        file=${packages[0]##*/}
        mv -f -- "${packages[0]}" "$root/dist/$file"
        printf 'PASS: %s\n' "$root/dist/$file"
    fi
)
case "$target" in
    deb|appimage|windows) build_target "$target" ;;
    all) build_target deb; build_target appimage; build_target windows ;;
esac
