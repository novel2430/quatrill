#!/usr/bin/env bash
# Container-only: change Debian APT URIs without changing process proxy variables.
set -euo pipefail
mirror=${QUATRILL_DEBIAN_MIRROR:-}
[[ -n $mirror ]] || exit 0
# Debian security is a sibling repository, not a suite on the archive URI.
url_re='^https?://([a-zA-Z0-9][a-zA-Z0-9.-]*)(:[0-9]+)?(/[a-zA-Z0-9._~/%+-]*)?/debian/?$'
[[ $mirror =~ $url_re ]] || { echo 'Invalid QUATRILL_DEBIAN_MIRROR: expected an HTTP(S) URL ending in /debian.' >&2; exit 2; }
host=${BASH_REMATCH[1],,}
mirror=${mirror%/}
security=$mirror-security
sources=${1:-/etc/apt/sources.list.d/debian.sources}
proxy_conf=${2:-/etc/apt/apt.conf.d/99quatrill-mirror}
archive_re='https?://deb\.debian\.org/debian/?'
security_re='https?://(deb|security)\.debian\.org/debian-security/?'
for uri in "$archive_re" "$security_re"; do
    grep -Eq "^URIs:[[:space:]]+${uri}[[:space:]]*$" "$sources" || {
        echo "Expected Debian archive and security URIs in $sources" >&2; exit 1;
    }
done
# Match whole URI fields; leave suites, components and signing keys intact.
sed -i -E "/^URIs:/ { s@^URIs:[[:space:]]+${archive_re}[[:space:]]*\$@URIs: $mirror@; s@^URIs:[[:space:]]+${security_re}[[:space:]]*\$@URIs: $security@; }" "$sources"
# Only APT requests to the selected host bypass the inherited proxy.
printf 'Acquire::http::Proxy::%s "DIRECT";\nAcquire::https::Proxy::%s "DIRECT";\n' "$host" "$host" > "$proxy_conf"
printf 'Debian APT mirror (direct): %s/ (security: %s/)\n' "$mirror" "$security"
