#!/usr/bin/env bash
# Called by validate.py after the release build. All cases must be headless.
set -euo pipefail
[[ $# == 2 ]] || { echo 'Usage: check-cli.sh RELEASE_BINARY CHECK_OUTPUT' >&2; exit 2; }
if command -v cygpath >/dev/null 2>&1; then
    set -- "$(cygpath -u "$1")" "$(cygpath -u "$2")"
fi
bin=$(realpath -- "$1"); out=$(realpath -- "$2")/cli
mkdir -- "$out"
native_path() {
    if command -v cygpath >/dev/null 2>&1; then
        cygpath -w "$1"
    else
        printf '%s\n' "$1"
    fi
}
mkdir -p "$out/config" "$out/data" "$out/cache"
XDG_CONFIG_HOME=$(native_path "$out/config")
XDG_DATA_HOME=$(native_path "$out/data")
XDG_CACHE_HOME=$(native_path "$out/cache")
export XDG_CONFIG_HOME XDG_DATA_HOME XDG_CACHE_HOME
chart_path=$(native_path "$out/test chart.sm")
absent_path=$(native_path "$out/absent.sm")
missing_out_path=$(native_path "$out/no")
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
run media-help 0 dev media-check --help
run media-missing-dir 2 dev media-check
for kind in renderer gameplay audio; do run "$kind-help" 0 dev capture "$kind" --help; done
run charts 0 charts "$chart_path"
grep -Eq '^0 \| Easy \| 3 \|' "$out/charts.stdout"
run missing-chart 1 charts "$absent_path"
run unknown 2 nonsense
run missing-value 2 --songs
run invalid-fps 2 --fps 1001
run conflicting-vsync 2 --vsync --no-vsync
run legacy 2 --simfile "$chart_path"
run capture-missing-output 2 dev capture renderer
run capture-wrong-scope 2 dev capture renderer --output "$missing_out_path" --autoplay
run bad-rate 2 play "$chart_path" --rate NaN
# Neither help nor chart listing/invalid commands should create personal storage.
[[ ! -e "$out/data/quatrill/scores.db" ]]
run patterns 0 analytics summary patterns
run timing 0 analytics summary timing
run combined 0 analytics backfill all
printf 'stage\tstatus\tnewly_analyzed\npatterns\tok\t0\ntiming\tok\t0\n' > "$out/combined.expected"
cmp "$out/combined.expected" "$out/combined.stdout"
# Compare presentation with and without SGR, and protect machine-readable stdout.
run color-help 0 --color always --help
run plain-help 0 --color never --help
run color-version 0 --color always --version
run color-error 2 --color always --fps 1001
run bad-color 2 --color blue
run missing-color 2 --color
run duplicate-color 2 --color always --color never
run color-charts 0 --color always charts "$chart_path"
run color-combined 0 --color always analytics backfill all
run color-patterns 0 --color always analytics summary patterns
run color-timing 0 --color always analytics summary timing
if command -v cygpath >/dev/null 2>&1; then
    py=$(command -v python || command -v python3)
else
    py=$(command -v python3 || command -v python)
fi
"$py" - "$(native_path "$bin")" "$(native_path "$out")" <<'PYTEST'
import errno, os, pathlib, re, subprocess, sys
binary, root = sys.argv[1], pathlib.Path(sys.argv[2])
esc = b"\x1b["
sgr = re.compile(rb"\x1b\[[0-9;]+m")
def read(case, stream="stdout"):
    return (root / f"{case}.{stream}").read_bytes()
for colored, plain, stream in [("color-help", "help", "stdout"), ("color-version", "version", "stdout"), ("color-error", "invalid-fps", "stderr")]:
    assert esc in read(colored, stream), colored
    assert esc not in read(plain, stream), plain
    assert sgr.sub(b"", read(colored, stream)) == read(plain, stream), colored
assert read("plain-help") == read("help")
# A grouped flag must be styled too, not merely some part of the help.
assert b"\x1b[33m--vsync | --no-vsync\x1b[0m" in read("color-help")
for name in ("charts", "combined", "patterns", "timing"):
    assert esc not in read("color-" + name), name
    assert read("color-" + name) == read(name), name

# Real PTY for the selected stream, pipe for the other; POSIX only (no pty on Windows).
if os.name != "nt":
    import pty

    def terminal(args, stream="stdout", no_color=None, term="xterm-256color", code=0):
        env = dict(os.environ, TERM=term)
        env.pop("NO_COLOR", None)
        if no_color is not None:
            env["NO_COLOR"] = no_color
        master, slave = pty.openpty()
        try:
            proc = subprocess.Popen(
                [binary, *args],
                stdout=slave if stream == "stdout" else subprocess.PIPE,
                stderr=slave if stream == "stderr" else subprocess.PIPE,
                env=env,
            )
            os.close(slave)
            output = bytearray()
            while True:
                try:
                    chunk = os.read(master, 4096)
                except OSError as e:
                    if e.errno == errno.EIO:
                        break
                    raise
                if not chunk:
                    break
                output.extend(chunk)
            stdout_pipe, stderr_pipe = proc.communicate(timeout=10)
            result = subprocess.CompletedProcess(
                [binary, *args], proc.returncode, stdout_pipe, stderr_pipe
            )
            assert result.returncode == code, (args, result.returncode)
            return bytes(output), result
        finally:
            os.close(master)

    assert esc in terminal(["--help"])[0]
    assert esc in terminal(["--help"], no_color="")[0]
    assert esc not in terminal(["--help"], no_color="1")[0]
    assert esc not in terminal(["--help"], term="dumb")[0]
    assert esc not in terminal(["--color", "never", "--help"])[0]
    assert esc in terminal(["--color", "always", "--help"], no_color="1", term="dumb")[0]
    assert esc in terminal(["--fps", "1001"], "stderr", code=2)[0]
    # stdout is a TTY but stderr is a pipe: the error must remain plain.
    _, result = terminal(["--fps", "1001"], code=2)
    assert esc not in result.stderr
    # stderr is a TTY but stdout is a pipe: help must remain plain.
    _, result = terminal(["--help"], "stderr")
    assert esc not in result.stdout
PYTEST
printf 'PASS: headless CLI dispatch, error codes, isolated analytics and terminal colors\n'
