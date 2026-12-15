"""Linux process-group sampling and bounded subprocess execution."""
import csv
import os
import signal
import subprocess
import time
from pathlib import Path

# Pss_Anon/File/Shmem may be missing on older kernels. Private clean/dirty
# overlap the PSS classes; they are not additional memory.
ROLLUP_FIELDS = {
    'Pss': 'pss_kib', 'Pss_Anon': 'pss_anon_kib', 'Pss_File': 'pss_file_kib',
    'Pss_Shmem': 'pss_shmem_kib', 'Private_Clean': 'private_clean_kib',
    'Private_Dirty': 'private_dirty_kib', 'SwapPss': 'swap_pss_kib',
}
MEMORY_FIELDS = tuple(ROLLUP_FIELDS.values())[1:]
FIELDS = ("elapsed_s", "processes", "rss_kib", "pss_kib", "threads", "fds", "cpu_percent_one_core", *MEMORY_FIELDS)


def parse_rollup(text):
    values = {}
    for line in text.splitlines():
        key, sep, value = line.partition(':')
        if sep and key in ROLLUP_FIELDS:
            parts = value.split()
            if len(parts) == 2 and parts[1] == 'kB' and parts[0].isdecimal():
                values[ROLLUP_FIELDS[key]] = int(parts[0])
    return tuple(values.get(key) for key in ROLLUP_FIELDS.values())


def snapshot(group):
    processes = {}
    for path in Path('/proc').iterdir():
        if not path.name.isdecimal():
            continue
        try:
            # comm can contain spaces and parentheses; the suffix starts at field 3.
            stat = (path / 'stat').read_text().rsplit(')', 1)[1].split()
            if int(stat[2]) != group or stat[0] == 'Z':
                continue
            status = dict(line.split(':', 1) for line in (path / 'status').read_text().splitlines() if ':' in line)
            rss = int(status['VmRSS'].split()[0])
            threads = int(status['Threads'])
            try:
                fds = sum(1 for _ in (path / 'fd').iterdir())
            except OSError:
                fds = None
            try:
                pss, *detail = parse_rollup((path / 'smaps_rollup').read_text())
            except OSError:
                pss, detail = None, [None]*len(MEMORY_FIELDS)
            processes[(int(path.name), int(stat[19]))] = (int(stat[11])+int(stat[12]), rss, pss, threads, fds, *detail)
        except (OSError, KeyError, ValueError, IndexError):
            continue
    return processes


def stop_group(pid):
    # Also clean up descendants when the leader has already exited.
    try:
        os.killpg(pid, signal.SIGTERM)
    except ProcessLookupError:
        return
    time.sleep(.2)
    try:
        os.killpg(pid, signal.SIGKILL)
    except ProcessLookupError:
        pass


def run(command, directory, env, timeout, sample=False):
    directory.mkdir(parents=True, exist_ok=True)
    rows = []
    started = time.monotonic()
    previous, last = {}, None
    timed_out = False
    with (directory / 'stdout.log').open('w') as stdout, (directory / 'stderr.log').open('w') as stderr:
        proc = subprocess.Popen([str(x) for x in command], env=env, stdout=stdout, stderr=stderr,
                                stdin=subprocess.DEVNULL, start_new_session=True)
        try:
            next_sample = started
            while proc.poll() is None:
                now = time.monotonic()
                if now - started >= timeout:
                    timed_out = True
                    break
                if sample and now >= next_sample:
                    current = snapshot(proc.pid)
                    if current:
                        # CPU is an observed-PID interval estimate, excludes vanished children.
                        common = current.keys() & previous.keys()
                        cpu = (100 * sum(current[k][0] - previous[k][0] for k in common) /
                               os.sysconf('SC_CLK_TCK') / (now-last)) if last is not None and common else None
                        values = list(current.values())
                        def total(index):
                            return sum(v[index] for v in values) if all(v[index] is not None for v in values) else None
                        rows.append(dict(zip(FIELDS, (round(now-started, 6), len(values), total(1), total(2),
                                                     total(3), total(4), cpu,
                                                     *(total(i) for i in range(5,5+len(MEMORY_FIELDS)))))))
                        previous, last = current, now
                    next_sample = now + 1
                time.sleep(min(.1, max(0, timeout-(now-started))))
        finally:
            stop_group(proc.pid)
            proc.wait()
            if sample:
                with (directory / 'resources.tsv').open('w', newline='') as f:
                    writer = csv.DictWriter(f, fieldnames=FIELDS, delimiter='\t')
                    writer.writeheader()
                    writer.writerows(rows)
    return dict(exit_code=proc.returncode, timed_out=timed_out,
                wall_s=round(time.monotonic()-started, 3), command=[str(x) for x in command]), rows
