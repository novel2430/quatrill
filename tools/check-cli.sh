#!/usr/bin/env bash
# Called by check.sh after the release build. All cases must be headless.
set -euo pipefail
[[ $# == 2 ]] || { echo 'Usage: check-cli.sh RELEASE_BINARY CHECK_OUTPUT' >&2; exit 2; }
bin=$(realpath -- "$1"); out=$(realpath -- "$2")/cli
mkdir -- "$out"
export XDG_CONFIG_HOME="$out/config" XDG_DATA_HOME="$out/data" XDG_CACHE_HOME="$out/cache"
mkdir -p "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_CACHE_HOME"
# Headless dispatch must not depend on a working window or audio device.
export SDL_VIDEO_DRIVER=quatrill-invalid SDL_VIDEODRIVER=quatrill-invalid SDL_AUDIO_DRIVER=quatrill-invalid
cat > "$out/test chart.sm" <<'SM'
#TITLE:CLI fixture;
#ARTIST:Quatrill;
#BPMS:0=120;
#OFFSET:0;
#NOTES:
 dance-single:
 test:
 Easy:
 3:
 0,0,0,0,0:
1000
0100
0010
0001
;
SM
printf 'case\texpected\tactual\n' > "$out/status.tsv"
run() {
    local name=$1 expected=$2 actual=0; shift 2
    "$bin" "$@" > "$out/$name.stdout" 2> "$out/$name.stderr" || actual=$?
    printf '%s\t%s\t%s\n' "$name" "$expected" "$actual" >> "$out/status.tsv"
    if [[ $actual != "$expected" ]]; then
        printf 'CLI %s: expected exit %s, got %s\n' "$name" "$expected" "$actual" >&2
        cat "$out/$name.stderr" >&2
        return 1
    fi
}
run help 0 --help
grep -q 'analytics' "$out/help.stdout"
run version 0 --version
grep -Eq '^quatrill [0-9]+\.[0-9]+\.[0-9]+' "$out/version.stdout"
run play-help 0 play --help
run charts-help 0 charts --help
run analytics-help 0 analytics --help
run backfill-help 0 analytics backfill --help
run lab-help 0 dev lab --help
for kind in renderer gameplay audio; do run "$kind-help" 0 dev capture "$kind" --help; done
run charts 0 charts "$out/test chart.sm"
grep -Eq '^0 \| Easy \| 3 \|' "$out/charts.stdout"
run missing-chart 1 charts "$out/absent.sm"
run unknown 2 nonsense
run missing-value 2 --songs
run invalid-fps 2 --fps 1001
run conflicting-vsync 2 --vsync --no-vsync
run legacy 2 --simfile "$out/test chart.sm"
run capture-missing-output 2 dev capture renderer
run capture-wrong-scope 2 dev capture renderer --output "$out/no" --autoplay
run bad-rate 2 play "$out/test chart.sm" --rate NaN
# Neither help nor chart listing/invalid commands should create personal storage.
[[ ! -e "$XDG_DATA_HOME/quatrill/scores.db" ]]
run patterns 0 analytics summary patterns
run timing 0 analytics summary timing
run combined 0 analytics backfill all
printf 'stage\tstatus\tnewly_analyzed\npatterns\tok\t0\ntiming\tok\t0\n' > "$out/combined.expected"
cmp "$out/combined.expected" "$out/combined.stdout"
printf 'PASS: headless CLI dispatch, error codes and isolated analytics\n'
