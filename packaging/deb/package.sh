#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
fail() { echo "FAIL: $*" >&2; exit 1; }
check_platform() {
    . /etc/os-release
    [[ $ID == debian && $VERSION_ID == 13 ]] || fail 'Expected Debian 13.'
    [[ $(dpkg --print-architecture) == amd64 ]] || fail 'Expected amd64.'
}
check_linkage() {
    local binary=$1 output
    output=$(ldd -r "$binary" 2>&1) || fail "$output"
    printf '%s\n' "$output"
    if grep -Ei 'not found|undefined symbol|libSDL3[^ ]*\.so' <<< "$output"; then
        fail 'Unexpected dynamic SDL3 or missing library/symbol.'
    fi
}
build() {
    local maintainer=$1 revision=$2 version tmp stage doc binary deps native
    check_platform
    cd /src
    export CARGO_TARGET_DIR=/tmp/quatrill-target
    # Do not inherit CPU-specific or other host release overrides.
    unset RUSTFLAGS CARGO_ENCODED_RUSTFLAGS CARGO_PROFILE_RELEASE_LTO CARGO_PROFILE_RELEASE_STRIP
    version=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["workspace"]["package"]["version"])')
    # Stable numeric Cargo versions only until a prerelease mapping is needed.
    [[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "Unsupported Cargo version: $version"
    version="$version-$revision"
    {
        cat /etc/os-release
        getconf GNU_LIBC_VERSION
        rustc -Vv; cargo -V; cc --version; cmake --version
        dpkg-query -W -f='${Package}\t${Version}\n'
    } > /out/build-environment.txt
    python3 packaging/verify-ffmpeg.py --system
    cargo build --release --locked -p quatrill-app --bin quatrill
    bash tools/lib/check-cli.sh "$CARGO_TARGET_DIR/release/quatrill" /tmp
    # Preserve native configuration evidence for later backend verification.
    find "$CARGO_TARGET_DIR" -name CMakeCache.txt -type f -print -exec cat {} \; > /out/cmake-cache.txt
    tmp=$(mktemp -d)
    stage=$tmp/debian/quatrill
    doc=$stage/usr/share/doc/quatrill
    binary=$stage/usr/bin/quatrill
    install -Dm755 "$CARGO_TARGET_DIR/release/quatrill" "$binary"
    strip --strip-all "$binary"
    readelf -h -l -d -V "$binary" > /out/elf.txt
    if grep -E '\((RPATH|RUNPATH)\)|\(NEEDED\).*libSDL3' /out/elf.txt; then
        fail 'Unexpected RPATH/RUNPATH or dynamic SDL3.'
    fi
    check_linkage "$binary" | tee /out/ldd.txt
    "$binary" --version
    install -Dm644 packaging/linux/quatrill.desktop "$stage/usr/share/applications/quatrill.desktop"
    desktop-file-validate "$stage/usr/share/applications/quatrill.desktop"
    for size in 48 128 256 512; do
        install -Dm644 "packaging/linux/icons/${size}x${size}/quatrill.png" \
            "$stage/usr/share/icons/hicolor/${size}x${size}/apps/quatrill.png"
    done
    install -Dm644 LICENSE "$doc/copyright"
    # Keep the existing source-tree notice inventory, including vendor notices.
    # Final binary attribution and corresponding-source review remain separate.
    install -m644 THIRD_PARTY_NOTICES "$doc/THIRD_PARTY_NOTICES"
    cp -R licenses "$doc/licenses"
    install -Dm644 vendor/rssp-core/LICENSE "$doc/licenses/rssp-core-MIT.txt"
    install -Dm644 assets/config.example.toml "$doc/examples/config.example.toml"
    install -Dm644 assets/themes/example.toml "$doc/examples/themes/example.toml"
    mkdir -p "$stage/DEBIAN" "$tmp/debian"
    # dpkg-shlibdeps expects a source control file even for a local binary package.
    printf 'Source: quatrill\nSection: games\nPriority: optional\nMaintainer: %s\n\nPackage: quatrill\nArchitecture: any\nDescription: Quatrill\n' "$maintainer" > "$tmp/debian/control"
    (cd "$tmp" && dpkg-shlibdeps -O -l"/usr/lib/$(dpkg-architecture -qDEB_HOST_MULTIARCH)" -e"$binary") > /out/shlibdeps.txt
    deps=$(sed -n 's/^shlibs:Depends=//p' /out/shlibdeps.txt)
    [[ -n $deps ]] || fail 'No generated ELF dependencies.'
    # SDL3 dlopen dependencies are not necessarily visible to dpkg-shlibdeps.
    # Keep drivers/compositor/audio services supplied by the user's system.
    native='ffmpeg, libwayland-client0, libwayland-cursor0, libwayland-egl1, libxkbcommon0, xkb-data, libdecor-0-0, libx11-6, libxext6, libxcursor1, libxi6, libxfixes3, libxrandr2, libxss1, libxtst6, libxinerama1, libgl1, libegl1, libgles2, libvulkan1, libdrm2, libgbm1, libudev1, libdbus-1-3, libpulse0'
    # Preserve versioned dpkg-shlibdeps results if a package is also dlopened.
    python3 - packaging/deb/control.in "$stage/DEBIAN/control" "$version" "$maintainer" "$(du -sk "$stage/usr" | cut -f1)" "$deps" "$native" <<'PY'
import re
import sys
from pathlib import Path
src, dst, version, maintainer, size, generated, explicit = sys.argv[1:]
parts = [p.strip() for p in generated.split(',')]
seen = {re.split(r'[ (]', p, maxsplit=1)[0] for p in parts}
parts += [p.strip() for p in explicit.split(',') if p.strip() not in seen]
values = {'VERSION': version, 'MAINTAINER': maintainer, 'SIZE': size, 'DEPENDS': ', '.join(parts)}
Path(dst).write_text(re.sub(r'@([A-Z]+)@', lambda m: values[m[1]], Path(src).read_text()))
PY
    (cd "$stage" && find usr -type f -print0 | sort -z | xargs -0 md5sum > DEBIAN/md5sums)
    dpkg-deb --root-owner-group --build "$stage" "/out/quatrill_${version}_amd64.deb"
    dpkg-deb --info "/out/quatrill_${version}_amd64.deb" | tee /out/deb-info.txt
    dpkg-deb --contents "/out/quatrill_${version}_amd64.deb" > /out/deb-contents.txt
    (cd /out && sha256sum "quatrill_${version}_amd64.deb" > SHA256SUMS)
    echo 'PASS: build, ELF and package structure'
}
test_install() {
    check_platform
    export DEBIAN_FRONTEND=noninteractive
    cd /tmp
    local current=/input/quatrill.deb version older tmp home status
    version=$(dpkg-deb -f "$current" Version)
    older="${version}~test"
    tmp=$(mktemp -d)
    # A synthetic older Debian revision exercises the real APT upgrade path
    # without another build; it does not simulate older application schemas.
    dpkg-deb -R "$current" "$tmp/old"
    sed -i "s/^Version:.*/Version: $older/" "$tmp/old/DEBIAN/control"
    dpkg-deb --root-owner-group --build "$tmp/old" "$tmp/older.deb"
    chmod 755 "$tmp"
    if [[ -n ${QUATRILL_DEBIAN_MIRROR:-} ]]; then
        bash /apt-mirror.sh
    fi
    apt-get -o APT::Update::Error-Mode=any update
    apt-get install -y --no-install-recommends "$tmp/older.deb"
    [[ $(dpkg-query -W -f='${Version}' quatrill) == "$older" ]] || fail 'Older revision install.'
    home=$tmp/home
    mkdir -p "$home/.config/quatrill" "$home/.local/share/quatrill" "$home/.cache/quatrill"
    for path in .config .local/share .cache; do printf 'preserve\n' > "$home/$path/quatrill/sentinel"; done
    chown -R nobody:nogroup "$home"
    apt-get install -y --no-install-recommends "$current"
    [[ $(dpkg-query -W -f='${Version}' quatrill) == "$version" ]] || fail 'Upgrade.'
    for tool in cargo rustc cc c++ cmake; do
        if command -v "$tool" >/dev/null; then fail "Unexpected build tool: $tool"; fi
    done
    for tool in /usr/bin/quatrill /usr/share/applications/quatrill.desktop /usr/share/icons/hicolor/256x256/apps/quatrill.png /usr/share/doc/quatrill/copyright; do
        [[ -f $tool ]] || fail "Missing installed file: $tool"
    done
    [[ ! -e /usr/libexec/quatrill/ffmpeg ]] || fail 'DEB must use system FFmpeg.'
    check_linkage /usr/bin/quatrill
    local integrity
    integrity=$(dpkg -V quatrill) || fail 'Package integrity check failed.'
    [[ -z $integrity ]] || fail "$integrity"
    runuser -u nobody -- env HOME="$home" XDG_CONFIG_HOME="$home/.config" \
        XDG_DATA_HOME="$home/.local/share" XDG_CACHE_HOME="$home/.cache" \
        /usr/bin/quatrill --version | grep -Fx "quatrill ${version%-*}"
    runuser -u nobody -- env HOME="$home" /usr/bin/quatrill --help >/dev/null
    runuser -u nobody -- env HOME="$home" /usr/bin/quatrill charts /input/chart.sm | tee "$tmp/charts.txt"
    [[ -s $tmp/charts.txt ]] || fail 'Chart CLI returned no results.'
    ffmpeg -version
    runuser -u nobody -- env -u QUATRILL_FFMPEG HOME="$home" /usr/bin/quatrill dev media-check /input/media
    check_data() {
        for path in .config .local/share .cache; do
            [[ $(cat "$home/$path/quatrill/sentinel") == preserve ]] || fail "User data changed: $path"
        done
    }
    check_data
    apt-get remove -y quatrill
    check_removed() {
        for path in /usr/bin/quatrill /usr/share/applications/quatrill.desktop /usr/share/icons/hicolor/256x256/apps/quatrill.png /usr/share/doc/quatrill/copyright; do
            [[ ! -e $path ]] || fail "Uninstall left file: $path"
        done
        local status
        status=$(dpkg-query -W -f='${db:Status-Status}' quatrill 2>/dev/null || true)
        [[ $status != installed ]] || fail 'Package is still installed.'
        check_data
    }
    check_removed
    echo 'PASS: remove and user-data preservation'
    # No conffiles or maintainer scripts: remove may erase the dpkg entry
    # entirely. Test purge independently from an installed package instead.
    apt-get install -y --no-install-recommends "$current"
    [[ $(dpkg-query -W -f='${Status} ${Version}' quatrill) == "install ok installed $version" ]] || fail 'Reinstall before purge.'
    check_data
    apt-get purge -y quatrill
    check_removed
    status=$(dpkg-query -W -f='${db:Status-Status}' quatrill 2>/dev/null || true)
    [[ -z $status || $status == not-installed ]] || fail "Purge left package state: $status"
    echo 'PASS: clean install, upgrade, CLI, FFmpeg, remove, purge and user-data preservation'
    echo 'UNVERIFIED: graphical/audio device runtime, real older database migration'
}
case "${1:-}" in
    build) [[ $# == 3 ]] || fail 'build requires maintainer and revision'; build "$2" "$3" ;;
    test) [[ $# == 1 ]] || fail 'test takes no arguments'; test_install ;;
    *) fail 'Expected build or test.' ;;
esac
