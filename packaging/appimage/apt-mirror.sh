#!/usr/bin/env bash
# Container-only: change Ubuntu APT URIs without changing process proxy variables.
set -euo pipefail
mirror=${QUATRILL_UBUNTU_MIRROR:-}
[[ -n $mirror ]] || exit 0
# Restrict to ordinary HTTP(S) repository URLs (no credentials or shell/sed syntax).
url_re='^https?://([a-zA-Z0-9][a-zA-Z0-9.-]*)(:[0-9]+)?(/[a-zA-Z0-9._~/%+-]*)?$'
[[ $mirror =~ $url_re ]] || { echo 'Invalid QUATRILL_UBUNTU_MIRROR: expected an HTTP(S) repository URL.' >&2; exit 2; }
host=${BASH_REMATCH[1],,}
mirror=${mirror%/}/
sources=${1:-/etc/apt/sources.list.d/ubuntu.sources}
proxy_conf=${2:-/etc/apt/apt.conf.d/99quatrill-mirror}
# Only replace the two official URI fields; retain suites, components and signing keys.
for origin in archive security; do
    grep -Eq "^URIs:[[:space:]]+https?://$origin\\.ubuntu\\.com/ubuntu/?[[:space:]]*$" "$sources" || {
        echo "Expected Ubuntu $origin URI in $sources" >&2; exit 1;
    }
done
sed -i -E "/^URIs:/ s@https?://(archive|security)\\.ubuntu\\.com/ubuntu/?([[:space:]]|$)@${mirror}\\2@g" "$sources"
# APT alone bypasses the proxy for this mirror. Cargo, curl, rustup and
# other downloads continue to inherit the caller's existing proxy settings.
printf 'Acquire::http::Proxy::%s "DIRECT";\nAcquire::https::Proxy::%s "DIRECT";\n' "$host" "$host" > "$proxy_conf"
printf 'Ubuntu APT mirror (direct): %s\n' "$mirror"
