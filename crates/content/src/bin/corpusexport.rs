//! Offline read-only 4K StepMania corpus exporter (JSONL, one chart per line).
//! No SDL, audio device, or external JSON crate required.
use minacalc_rs::{Calc, CalcMode, Note as CalcNote, SkillsetScores};
use quatrill_content::{
    LoadedChart, Simfile,
    difficulty::{CALC_VERSION, MsdRow, serialize_chart},
};
use quatrill_core::{
    chart::NoteKind,
    patterns::{self, Pattern},
};
use rssp_core::timing::{self, Segment};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Instant;

const USAGE: &str = "usage: corpusexport ROOT --out FILE [--max-files N] [--threads N] [--window-measures N] [--no-local-msd]";
const SCHEMA_VERSION: u32 = 1;
const ROWS_PER_BEAT: i32 = 48;
const ROWS_PER_MEASURE: i32 = 192;
const DEFAULT_WINDOW_MEASURES: usize = 3;
const DEFAULT_MAX_THREADS: usize = 16;

#[derive(Debug, Clone)]
struct Config {
    root: PathBuf,
    out: PathBuf,
    max_files: usize,
    threads: usize,
    window_measures: usize,
    no_local_msd: bool,
}

fn default_threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .clamp(1, DEFAULT_MAX_THREADS)
}

fn parse_args<I>(args: I) -> Result<Config, String>
where
    I: IntoIterator<Item = std::ffi::OsString>,
{
    let mut iter = args.into_iter();
    let mut root: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut max_files: usize = usize::MAX;
    let mut threads: Option<usize> = None;
    let mut window_measures: usize = DEFAULT_WINDOW_MEASURES;
    let mut no_local_msd = false;

    while let Some(arg) = iter.next() {
        match arg.to_str() {
            Some("-h" | "--help") => return Err(USAGE.into()),
            Some("--out") => {
                if out.is_some() {
                    return Err("duplicate --out".into());
                }
                let val = iter.next().ok_or("missing value for --out")?;
                out = Some(PathBuf::from(val));
            }
            Some("--max-files") => {
                let val = iter.next().ok_or("missing value for --max-files")?;
                max_files = val
                    .to_string_lossy()
                    .parse::<usize>()
                    .map_err(|_| "invalid --max-files")?;
            }
            Some("--threads") => {
                let val = iter.next().ok_or("missing value for --threads")?;
                let n = val
                    .to_string_lossy()
                    .parse::<usize>()
                    .map_err(|_| "invalid --threads")?;
                if n == 0 {
                    return Err("--threads must be >= 1".into());
                }
                threads = Some(n);
            }
            Some("--window-measures") => {
                let val = iter.next().ok_or("missing value for --window-measures")?;
                let n = val
                    .to_string_lossy()
                    .parse::<usize>()
                    .map_err(|_| "invalid --window-measures")?;
                if n == 0 {
                    return Err("--window-measures must be >= 1".into());
                }
                window_measures = n;
            }
            Some("--no-local-msd") => {
                no_local_msd = true;
            }
            Some(flag) if flag.starts_with('-') => {
                return Err(format!("unknown option: {flag}\n{USAGE}"));
            }
            _ => {
                if root.is_some() {
                    return Err(format!("unexpected positional argument\n{USAGE}"));
                }
                root = Some(PathBuf::from(arg));
            }
        }
    }

    let root = root.ok_or_else(|| format!("missing ROOT\n{USAGE}"))?;
    let out = out.ok_or_else(|| format!("missing --out FILE\n{USAGE}"))?;
    Ok(Config {
        root,
        out,
        max_files,
        threads: threads.unwrap_or_else(default_threads),
        window_measures,
        no_local_msd,
    })
}

fn collect_simfiles_raw(
    dir: &Path,
    by_dir: &mut BTreeMap<PathBuf, Vec<PathBuf>>,
) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let ty = entry.file_type().map_err(|e| e.to_string())?;
        let path = entry.path();
        if ty.is_dir() {
            collect_simfiles_raw(&path, by_dir)?;
        } else if ty.is_file()
            && path
                .extension()
                .and_then(|v| v.to_str())
                .is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("sm") || ext.eq_ignore_ascii_case("ssc")
                })
        {
            let parent = path.parent().unwrap_or(dir).to_path_buf();
            by_dir.entry(parent).or_default().push(path);
        }
    }
    Ok(())
}

/// Recursively scan `root` for `.sm` / `.ssc` files, preferring `.ssc` over `.sm`
/// when both exist in the same song directory, and return deterministically sorted paths.
fn scan_dedup_simfiles(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut by_dir = BTreeMap::<PathBuf, Vec<PathBuf>>::new();
    collect_simfiles_raw(root, &mut by_dir)?;
    let mut out = Vec::new();
    for (_dir, files) in by_dir {
        let has_ssc = files.iter().any(|p| {
            p.extension()
                .and_then(|v| v.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("ssc"))
        });
        for p in files {
            let is_ssc = p
                .extension()
                .and_then(|v| v.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("ssc"));
            if !has_ssc || is_ssc {
                out.push(p);
            }
        }
    }
    out.sort();
    Ok(out)
}

fn pack_name(root: &Path, simfile: &Path) -> String {
    let Ok(rel) = simfile.strip_prefix(root) else {
        return String::new();
    };
    let mut comps = rel.components();
    let first = comps.next();
    // Only treat the first component as a pack directory if there is at least one
    // further component beneath it (not a simfile placed directly under ROOT).
    if comps.next().is_none() {
        return String::new();
    }
    match first {
        Some(Component::Normal(name)) => name.to_string_lossy().into_owned(),
        _ => String::new(),
    }
}

fn skillset_array(s: SkillsetScores) -> [f32; 8] {
    [
        s.overall,
        s.stream,
        s.jumpstream,
        s.handstream,
        s.stamina,
        s.jackspeed,
        s.chordjack,
        s.technical,
    ]
}

fn sanitize_f32(v: f32) -> f32 {
    if !v.is_finite() || v == 0.0 { 0.0 } else { v }
}

fn sanitize_f64(v: f64) -> f64 {
    if !v.is_finite() || v == 0.0 { 0.0 } else { v }
}

fn calc_msd_1x(calc: &Calc, rows: &[MsdRow]) -> Result<[f32; 8], String> {
    if rows.len() <= 1 {
        return Ok([0.0; 8]);
    }
    let origin = rows[0].seconds;
    let mut notes = Vec::with_capacity(rows.len());
    let mut prev_sec: Option<f32> = None;
    for r in rows {
        let sec = r.seconds - origin;
        if !sec.is_finite() || sec < 0.0 || prev_sec.is_some_and(|p| sec <= p) {
            return Ok([0.0; 8]);
        }
        prev_sec = Some(sec);
        notes.push(CalcNote {
            notes: r.mask,
            row_time: sec,
        });
    }
    let scores = calc
        .calc_at_rate(&notes, 1.0, 0.93, 4, CalcMode::Msd)
        .map_err(|e| e.to_string())?;
    Ok(skillset_array(scores).map(sanitize_f32))
}

#[derive(Debug, Clone)]
struct MeasureStats {
    m: i32,
    start_sec: f64,
    end_sec: f64,
    bpm_min: f64,
    bpm_max: f64,
    gimmicks: [usize; 4],
    chords: [usize; 4],
    press_heads: usize,
    hold_heads: usize,
    hold_beats: f64,
    off_grid_48: usize,
    off_grid_96: usize,
    patterns: [u16; 10],
    local_msd: Option<[f32; 8]>,
}

fn count_point_events(events: &[Segment], beat_start: f64, beat_end: f64) -> usize {
    events
        .iter()
        .filter(|s| s.beat >= beat_start && s.beat < beat_end)
        .count()
}

fn count_interval_events(events: &[Segment], beat_start: f64, beat_end: f64) -> usize {
    events
        .iter()
        .filter(|s| {
            let starts_inside = s.beat >= beat_start && s.beat < beat_end;
            let overlaps = s.value > 0.0 && s.beat < beat_end && (s.beat + s.value) > beat_start;
            starts_inside || overlaps
        })
        .count()
}

#[derive(Debug, Clone, Copy)]
struct ExportOptions {
    window_measures: usize,
    no_local_msd: bool,
}

fn compute_measures(
    c: &LoadedChart,
    bpms: &[(f64, f64)],
    analysis: &patterns::PatternAnalysis,
    msd_rows: &[MsdRow],
    calc: &Calc,
    opts: ExportOptions,
) -> Result<Vec<MeasureStats>, String> {
    let stops = timing::stops(&c.timing);
    let delays = timing::delays(&c.timing);
    let warps = timing::warps(&c.timing);
    let fakes = timing::fakes(&c.timing);
    let mut max_row: Option<i32> = None;
    for n in c.chart.notes() {
        if !n.judgable {
            continue;
        }
        max_row = Some(max_row.map_or(n.row, |cur| cur.max(n.row)));
        if matches!(n.kind, NoteKind::Hold | NoteKind::Roll)
            && let Some(tail) = n.tail_row
        {
            max_row = Some(max_row.map_or(tail, |cur| cur.max(tail)));
        }
    }
    let Some(max_row) = max_row else {
        return Ok(Vec::new());
    };
    if max_row < 0 {
        return Ok(Vec::new());
    }
    let end_measure = max_row.div_euclid(ROWS_PER_MEASURE);
    let num_measures = (end_measure + 1) as usize;

    let mut press_heads = vec![0usize; num_measures];
    let mut hold_heads = vec![0usize; num_measures];
    let mut hold_rows = vec![0i64; num_measures];
    let mut off_grid_48 = vec![0usize; num_measures];
    let mut off_grid_96 = vec![0usize; num_measures];
    let mut chords = vec![[0usize; 4]; num_measures];
    let mut pat_counts = vec![[0u16; 10]; num_measures];

    let mut row_masks = BTreeMap::<i32, u8>::new();
    for n in c.chart.notes() {
        if !n.judgable {
            continue;
        }
        if matches!(n.kind, NoteKind::Tap | NoteKind::Hold | NoteKind::Roll) {
            if n.row >= 0 {
                let m = (n.row / ROWS_PER_MEASURE) as usize;
                if m < num_measures {
                    press_heads[m] += 1;
                    if matches!(n.kind, NoteKind::Hold | NoteKind::Roll) {
                        hold_heads[m] += 1;
                    }
                }
                if n.lane < 4 {
                    *row_masks.entry(n.row).or_insert(0) |= 1u8 << n.lane;
                }
            }
            if matches!(n.kind, NoteKind::Hold | NoteKind::Roll)
                && let Some(tail) = n.tail_row
                && tail > n.row
            {
                let start_m = n.row.max(0).div_euclid(ROWS_PER_MEASURE);
                let stop_m = (tail - 1)
                    .max(0)
                    .div_euclid(ROWS_PER_MEASURE)
                    .min(end_measure);
                for m in start_m..=stop_m {
                    let m_start = m * ROWS_PER_MEASURE;
                    let m_end = (m + 1) * ROWS_PER_MEASURE;
                    let overlap = (tail.min(m_end) - n.row.max(m_start)).max(0);
                    hold_rows[m as usize] += i64::from(overlap);
                }
            }
        }
        if matches!(n.kind, NoteKind::Tap | NoteKind::Hold) {
            let mut check_point = |row: i32| {
                if row < 0 {
                    return;
                }
                let m = (row / ROWS_PER_MEASURE) as usize;
                if m >= num_measures {
                    return;
                }
                if row.rem_euclid(4) != 0 {
                    off_grid_48[m] += 1;
                }
                if row.rem_euclid(2) != 0 {
                    off_grid_96[m] += 1;
                }
            };
            check_point(n.row);
            if n.kind == NoteKind::Hold
                && let Some(tail) = n.tail_row
            {
                check_point(tail);
            }
        }
    }

    for (row, mask) in row_masks {
        let m = (row / ROWS_PER_MEASURE) as usize;
        let count = mask.count_ones() as usize;
        if m < num_measures && (1..=4).contains(&count) {
            chords[m][count - 1] += 1;
        }
    }

    for (pi, pat) in Pattern::ALL.into_iter().enumerate() {
        for (_idx, r) in analysis.matching_rows(pat) {
            if r.row >= 0 {
                let m = (r.row / ROWS_PER_MEASURE) as usize;
                if m < num_measures {
                    pat_counts[m][pi] = pat_counts[m][pi].saturating_add(r.note_count() as u16);
                }
            }
        }
    }

    let w = opts.window_measures as i32;
    let half_w = w / 2;
    let mut measures = Vec::with_capacity(num_measures);
    for m in 0..=end_measure {
        let mi = m as usize;
        let beat_start = f64::from(m) * 4.0;
        let beat_end = f64::from(m + 1) * 4.0;
        let start_sec = sanitize_f64(timing::get_time_for_beat(&c.timing, beat_start));
        let end_sec = sanitize_f64(timing::get_time_for_beat(&c.timing, beat_end));

        let start_bpm = sanitize_f64(timing::get_bpm_for_beat(&c.timing, beat_start));
        let mut m_bpm_min = start_bpm;
        let mut m_bpm_max = start_bpm;
        for &(beat, bpm) in bpms {
            if beat >= beat_start && beat < beat_end {
                let b = sanitize_f64(bpm);
                m_bpm_min = m_bpm_min.min(b);
                m_bpm_max = m_bpm_max.max(b);
            }
        }

        let gimmicks = [
            count_point_events(stops, beat_start, beat_end),
            count_point_events(delays, beat_start, beat_end),
            count_interval_events(warps, beat_start, beat_end),
            count_interval_events(fakes, beat_start, beat_end),
        ];

        let local_msd = if opts.no_local_msd {
            None
        } else {
            let win_start_m = (m - half_w).max(0);
            let win_end_m = (m - half_w + w).min(end_measure + 1);
            let win_start_row = win_start_m * ROWS_PER_MEASURE;
            let win_end_row = win_end_m * ROWS_PER_MEASURE;
            let lo = msd_rows.partition_point(|r| r.row < win_start_row);
            let hi = msd_rows.partition_point(|r| r.row < win_end_row);
            Some(calc_msd_1x(calc, &msd_rows[lo..hi])?)
        };

        measures.push(MeasureStats {
            m,
            start_sec,
            end_sec,
            bpm_min: m_bpm_min,
            bpm_max: m_bpm_max,
            gimmicks,
            chords: chords[mi],
            press_heads: press_heads[mi],
            hold_heads: hold_heads[mi],
            hold_beats: hold_rows[mi] as f64 / f64::from(ROWS_PER_BEAT),
            off_grid_48: off_grid_48[mi],
            off_grid_96: off_grid_96[mi],
            patterns: pat_counts[mi],
            local_msd,
        });
    }

    Ok(measures)
}

fn push_json_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn push_f64_fixed(out: &mut String, v: f64, decimals: usize) {
    let v = sanitize_f64(v);
    let _ = write!(out, "{v:.decimals$}");
}

fn push_f32_array(out: &mut String, vals: &[f32; 8]) {
    out.push('[');
    for (i, &v) in vals.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let v = sanitize_f32(v);
        let _ = write!(out, "{v:.4}");
    }
    out.push(']');
}

fn push_pairs(out: &mut String, pairs: &[(f64, f64)]) {
    out.push('[');
    for (i, &(a, b)) in pairs.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('[');
        push_f64_fixed(out, a, 6);
        out.push(',');
        push_f64_fixed(out, b, 6);
        out.push(']');
    }
    out.push(']');
}

fn push_segments(out: &mut String, segs: &[Segment]) {
    out.push('[');
    for (i, s) in segs.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('[');
        push_f64_fixed(out, s.beat, 6);
        out.push(',');
        push_f64_fixed(out, s.value, 6);
        out.push(']');
    }
    out.push(']');
}

fn kind_id(kind: NoteKind) -> u8 {
    match kind {
        NoteKind::Tap => 0,
        NoteKind::Hold => 1,
        NoteKind::Roll => 2,
        NoteKind::Mine => 3,
        NoteKind::Lift => 4,
        NoteKind::Fake => 5,
    }
}

fn export_chart_jsonl(
    root: &Path,
    simfile_path: &Path,
    chart_index: usize,
    c: &LoadedChart,
    calc: &Calc,
    opts: ExportOptions,
) -> Result<String, String> {
    let msd_rows = serialize_chart(c)?;
    let full_msd = calc_msd_1x(calc, &msd_rows)?;
    let analysis = patterns::analyze(&c.chart)?;
    let special = analysis.special();
    let press_heads: usize = analysis
        .rows()
        .iter()
        .map(|r| r.note_count() as usize)
        .sum();

    let bpms = timing::bpm_segments(&c.timing);
    let stops = timing::stops(&c.timing);
    let delays = timing::delays(&c.timing);
    let warps = timing::warps(&c.timing);
    let fakes = timing::fakes(&c.timing);

    let (bpm_min, bpm_max) = if bpms.is_empty() {
        (0.0, 0.0)
    } else {
        bpms.iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &(_, b)| {
                let b = sanitize_f64(b);
                (lo.min(b), hi.max(b))
            })
    };
    let constant_bpm = !bpms.is_empty() && (bpm_max - bpm_min).abs() < 1e-3;

    let measures = compute_measures(c, &bpms, &analysis, &msd_rows, calc, opts)?;

    let path_str = simfile_path.to_string_lossy();
    let song_dir_str = simfile_path
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let pack = pack_name(root, simfile_path);

    let mut out = String::with_capacity(4096);
    out.push('{');
    let _ = write!(out, "\"schema_version\":{SCHEMA_VERSION},\"path\":");
    push_json_str(&mut out, &path_str);
    out.push_str(",\"song_dir\":");
    push_json_str(&mut out, &song_dir_str);
    out.push_str(",\"pack\":");
    push_json_str(&mut out, &pack);
    out.push_str(",\"music\":");
    match &c.music {
        Some(m) => push_json_str(&mut out, &m.to_string_lossy()),
        None => out.push_str("null"),
    }
    let _ = write!(out, ",\"chart_index\":{chart_index},\"title\":");
    push_json_str(&mut out, &c.title);
    out.push_str(",\"artist\":");
    push_json_str(&mut out, &c.artist);
    out.push_str(",\"difficulty\":");
    push_json_str(&mut out, &c.info.difficulty);
    out.push_str(",\"meter\":");
    push_json_str(&mut out, &c.info.meter);
    out.push_str(",\"description\":");
    push_json_str(&mut out, &c.info.description);

    out.push_str(",\"bpms\":");
    push_pairs(&mut out, &bpms);
    out.push_str(",\"stops\":");
    push_segments(&mut out, stops);
    out.push_str(",\"delays\":");
    push_segments(&mut out, delays);
    out.push_str(",\"warps\":");
    push_segments(&mut out, warps);
    out.push_str(",\"fakes\":");
    push_segments(&mut out, fakes);
    let _ = write!(out, ",\"constant_bpm\":{constant_bpm},\"bpm_min\":");
    push_f64_fixed(&mut out, bpm_min, 4);
    out.push_str(",\"bpm_max\":");
    push_f64_fixed(&mut out, bpm_max, 4);
    out.push_str(",\"msd\":");
    push_f32_array(&mut out, &full_msd);
    let _ = write!(
        out,
        ",\"press_heads\":{press_heads},\"special_counts\":{{\"holds\":{},\"rolls\":{},\"mines\":{},\"lifts\":{}}}",
        special.holds.len(),
        special.rolls.len(),
        special.mines.len(),
        special.lifts.len()
    );

    out.push_str(",\"notes\":[");
    for (i, n) in c.chart.notes().iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(out, "[{},{},{},", n.row, n.lane, kind_id(n.kind));
        match n.tail_row {
            Some(tail) => {
                let _ = write!(out, "{tail}");
            }
            None => out.push_str("null"),
        }
        let judgable = u8::from(n.judgable);
        let _ = write!(out, ",{judgable}]");
    }
    out.push(']');

    out.push_str(",\"measures\":[");
    for (i, m) in measures.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(out, "{{\"m\":{},\"start_sec\":", m.m);
        push_f64_fixed(&mut out, m.start_sec, 6);
        out.push_str(",\"end_sec\":");
        push_f64_fixed(&mut out, m.end_sec, 6);
        out.push_str(",\"bpm_min\":");
        push_f64_fixed(&mut out, m.bpm_min, 4);
        out.push_str(",\"bpm_max\":");
        push_f64_fixed(&mut out, m.bpm_max, 4);
        let _ = write!(
            out,
            ",\"gimmicks\":[{},{},{},{}],\"chords\":[{},{},{},{}],\"press_heads\":{},\"hold_heads\":{},\"hold_beats\":",
            m.gimmicks[0],
            m.gimmicks[1],
            m.gimmicks[2],
            m.gimmicks[3],
            m.chords[0],
            m.chords[1],
            m.chords[2],
            m.chords[3],
            m.press_heads,
            m.hold_heads
        );
        push_f64_fixed(&mut out, m.hold_beats, 4);
        let _ = write!(
            out,
            ",\"off_grid_48\":{},\"off_grid_96\":{},\"patterns\":[",
            m.off_grid_48, m.off_grid_96
        );
        for (pi, &cnt) in m.patterns.iter().enumerate() {
            if pi > 0 {
                out.push(',');
            }
            let _ = write!(out, "{cnt}");
        }
        out.push_str("],\"local_msd\":");
        match &m.local_msd {
            Some(vals) => push_f32_array(&mut out, vals),
            None => out.push_str("null"),
        }
        out.push('}');
    }
    out.push_str("]}");
    Ok(out)
}

struct FileResult {
    file_index: usize,
    lines: Vec<String>,
    fail_logs: Vec<String>,
    charts: usize,
    ok: usize,
    errors: usize,
    skipped_non4k: usize,
}

fn process_file(
    file_index: usize,
    root: &Path,
    path: &Path,
    calc: &Calc,
    opts: ExportOptions,
) -> FileResult {
    let mut res = FileResult {
        file_index,
        lines: Vec::new(),
        fail_logs: Vec::new(),
        charts: 0,
        ok: 0,
        errors: 0,
        skipped_non4k: 0,
    };

    let simfile = match Simfile::open(path) {
        Ok(f) => f,
        Err(e) => {
            res.errors += 1;
            res.fail_logs.push(format!("FAIL\t{}\t{e}", path.display()));
            return res;
        }
    };
    let infos = match simfile.charts() {
        Ok(infos) => infos,
        Err(e) => {
            res.errors += 1;
            res.fail_logs.push(format!("FAIL\t{}\t{e}", path.display()));
            return res;
        }
    };
    if infos.is_empty() {
        res.skipped_non4k += 1;
        return res;
    }

    for info in infos {
        res.charts += 1;
        let exported = simfile
            .compile(info.index)
            .and_then(|c| export_chart_jsonl(root, path, info.index, &c, calc, opts));
        match exported {
            Ok(line) => {
                res.ok += 1;
                res.lines.push(line);
            }
            Err(e) => {
                res.errors += 1;
                res.fail_logs
                    .push(format!("FAIL\t{}\t{}\t{e}", path.display(), info.index));
            }
        }
    }
    res
}

fn new_calc() -> Result<Calc, String> {
    let actual = Calc::version();
    if actual != CALC_VERSION {
        return Err(format!(
            "MinaCalc version {actual}, expected {CALC_VERSION}"
        ));
    }
    Calc::new().map_err(|e| e.to_string())
}

fn run() -> Result<(), String> {
    let cfg = parse_args(std::env::args_os().skip(1))?;
    // Verify MinaCalc version up front before creating output files or threads.
    let _ = new_calc()?;

    let mut paths = scan_dedup_simfiles(&cfg.root)?;
    if paths.len() > cfg.max_files {
        paths.truncate(cfg.max_files);
    }
    let total_files = paths.len();
    let worker_count = cfg.threads.min(total_files.max(1));

    if let Some(parent) = cfg.out.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("create output dir {}: {e}", parent.display()))?;
    }
    let out_file =
        File::create(&cfg.out).map_err(|e| format!("create {}: {e}", cfg.out.display()))?;
    let mut writer = BufWriter::with_capacity(256 * 1024, out_file);

    let start = Instant::now();
    let paths = Arc::new(paths);
    let root = Arc::new(cfg.root.clone());
    let next_idx = Arc::new(AtomicUsize::new(0));
    let (tx, rx) = mpsc::channel::<Result<FileResult, String>>();

    let opts = ExportOptions {
        window_measures: cfg.window_measures,
        no_local_msd: cfg.no_local_msd,
    };
    let mut handles = Vec::with_capacity(worker_count);
    for _ in 0..worker_count {
        let paths = Arc::clone(&paths);
        let root = Arc::clone(&root);
        let next_idx = Arc::clone(&next_idx);
        let tx = tx.clone();
        handles.push(std::thread::spawn(move || {
            let calc = match new_calc() {
                Ok(c) => c,
                Err(e) => {
                    let _ = tx.send(Err(e));
                    return;
                }
            };
            loop {
                let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                if idx >= paths.len() {
                    break;
                }
                let result = process_file(idx, &root, &paths[idx], &calc, opts);
                if tx.send(Ok(result)).is_err() {
                    break;
                }
            }
        }));
    }
    drop(tx);

    let mut pending = BTreeMap::<usize, FileResult>::new();
    let mut next_write = 0usize;
    let (mut files, mut charts, mut ok, mut errors, mut skipped_non4k) = (0, 0, 0, 0, 0);
    let mut fatal_err: Option<String> = None;

    for msg in rx {
        match msg {
            Ok(res) => {
                pending.insert(res.file_index, res);
                while let Some(ready) = pending.remove(&next_write) {
                    next_write += 1;
                    files += 1;
                    charts += ready.charts;
                    ok += ready.ok;
                    errors += ready.errors;
                    skipped_non4k += ready.skipped_non4k;
                    for log in &ready.fail_logs {
                        eprintln!("{log}");
                    }
                    for line in &ready.lines {
                        if let Err(e) = writeln!(writer, "{line}") {
                            fatal_err = Some(format!("write {}: {e}", cfg.out.display()));
                            break;
                        }
                    }
                    if fatal_err.is_some() {
                        break;
                    }
                    if files % 500 == 0 || files == total_files {
                        eprintln!(
                            "progress {files}/{total_files} files charts={charts} ok={ok} errors={errors} elapsed_s={:.2}",
                            start.elapsed().as_secs_f64()
                        );
                    }
                }
                if fatal_err.is_some() {
                    break;
                }
            }
            Err(e) => {
                fatal_err = Some(e);
                break;
            }
        }
    }

    for handle in handles {
        let _ = handle.join();
    }

    if let Some(e) = fatal_err {
        return Err(e);
    }

    writer
        .flush()
        .map_err(|e| format!("flush {}: {e}", cfg.out.display()))?;

    eprintln!(
        "files={files} charts={charts} ok={ok} errors={errors} skipped_non4k={skipped_non4k} elapsed_s={:.3}",
        start.elapsed().as_secs_f64()
    );
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("corpusexport: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use quatrill_content::difficulty::Calculator;

    fn make_temp_dir(label: &str) -> PathBuf {
        static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "quatrill-corpusexport-{label}-{}-{id}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn compile_temp_simfile(ext: &str, content: &str) -> (PathBuf, LoadedChart) {
        let dir = make_temp_dir("chart");
        let path = dir.join(format!("song.{ext}"));
        std::fs::write(&path, content).expect("write temp simfile");
        let compiled = Simfile::open(&path)
            .and_then(|s| s.compile(0))
            .expect("compile temp simfile");
        (dir, compiled)
    }

    #[test]
    fn json_string_escaping() {
        let mut out = String::new();
        push_json_str(&mut out, "a\"b\\c\nd\re\tf\u{0001}日本語");
        assert_eq!(out, "\"a\\\"b\\\\c\\nd\\re\\tf\\u0001日本語\"");
    }

    #[test]
    fn dedup_prefers_ssc_over_sm_in_same_dir() {
        let root = make_temp_dir("dedup");
        let both = root.join("PackA").join("SongBoth");
        let only_sm = root.join("PackA").join("SongSmOnly");
        let only_ssc = root.join("PackB").join("SongSscOnly");
        std::fs::create_dir_all(&both).unwrap();
        std::fs::create_dir_all(&only_sm).unwrap();
        std::fs::create_dir_all(&only_ssc).unwrap();

        let p_both_sm = both.join("chart.sm");
        let p_both_ssc = both.join("chart.ssc");
        let p_sm = only_sm.join("only.sm");
        let p_ssc = only_ssc.join("only.ssc");
        for p in [&p_both_sm, &p_both_ssc, &p_sm, &p_ssc] {
            std::fs::write(p, "").unwrap();
        }

        let got = scan_dedup_simfiles(&root).unwrap();
        let mut expected = vec![p_both_ssc.clone(), p_sm, p_ssc];
        expected.sort();
        assert_eq!(got, expected);
        assert_eq!(pack_name(&root, &p_both_ssc), "PackA");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn calc_at_rate_msd_matches_calculate_rows_1x() {
        let rows: Vec<MsdRow> = (0..256)
            .map(|i| MsdRow {
                row: i * 12,
                mask: [1, 2, 4, 8, 3, 4, 1, 10][i as usize % 8],
                seconds: i as f32 * 0.125,
            })
            .collect();
        let calc = new_calc().unwrap();
        let single = calc_msd_1x(&calc, &rows).unwrap();
        let all_1x = Calculator::new()
            .unwrap()
            .calculate_rows(&rows)
            .unwrap()
            .rates[3];
        for (k, (a, b)) in single.iter().zip(all_1x.iter()).enumerate() {
            assert!(
                (a - b).abs() < 1e-3,
                "skillset {k} mismatch: single={a} vs all_1x={b}"
            );
        }
    }

    #[test]
    fn measure_stats_hold_split_bpm_chords_and_local_msd() {
        // 3 measures:
        //   m=0 (beats 0..4):
        //     BPM 120 at beat 0, BPM 180 at beat 2 -> bpm_min=120, bpm_max=180
        //     beat 0 (row 0): single tap (lane 0)
        //     beat 1 (row 48): jump (lanes 0,1)
        //     beat 2 (row 96): hold start on lane 2 -> ends at beat 6 (row 288)
        //       overlap in m=0: rows 96..192 = 96 rows = 2.0 beats
        //       overlap in m=1: rows 192..288 = 96 rows = 2.0 beats
        //   m=1 (beats 4..8):
        //     BPM 180 throughout -> bpm_min=180, bpm_max=180
        //     beat 4 (row 192): hand (lanes 0,1,3)
        //     beat 6 (row 288): hold tail on lane 2
        //   m=2 (beats 8..12):
        //     beat 8 (row 384): quad (lanes 0,1,2,3)
        let sm = "\
#TITLE:MeasureTest;
#ARTIST:Tester;
#OFFSET:0.0;
#BPMS:0.000=120.000,2.000=180.000;
#NOTES:
     dance-single:
     :
     Challenge:
     10:
     0,0,0,0,0:
1000
1100
0020
0000
,
1101
0000
0030
0000
,
1111
0000
0000
0000
;
";
        let (dir, chart) = compile_temp_simfile("sm", sm);
        let simfile_path = dir.join("song.sm");
        let calc = new_calc().unwrap();
        let msd_rows = serialize_chart(&chart).unwrap();
        let analysis = patterns::analyze(&chart.chart).unwrap();
        let bpms = timing::bpm_segments(&chart.timing);

        let measures = compute_measures(
            &chart,
            &bpms,
            &analysis,
            &msd_rows,
            &calc,
            ExportOptions {
                window_measures: 1,
                no_local_msd: false,
            },
        )
        .unwrap();

        assert_eq!(measures.len(), 3);

        // m=0
        assert_eq!(measures[0].m, 0);
        assert!((measures[0].bpm_min - 120.0).abs() < 1e-6);
        assert!((measures[0].bpm_max - 180.0).abs() < 1e-6);
        assert_eq!(measures[0].chords, [2, 1, 0, 0]);
        assert_eq!(measures[0].press_heads, 4);
        assert_eq!(measures[0].hold_heads, 1);
        assert!((measures[0].hold_beats - 2.0).abs() < 1e-6);
        assert!(measures[0].local_msd.is_some());

        // m=1
        assert_eq!(measures[1].m, 1);
        assert!((measures[1].bpm_min - 180.0).abs() < 1e-6);
        assert!((measures[1].bpm_max - 180.0).abs() < 1e-6);
        assert_eq!(measures[1].chords, [0, 0, 1, 0]);
        assert_eq!(measures[1].press_heads, 3);
        assert_eq!(measures[1].hold_heads, 0);
        assert!((measures[1].hold_beats - 2.0).abs() < 1e-6);
        // Window of size 1 on m=1 has only 1 press row (row 192), so local_msd == [0.0; 8].
        assert_eq!(measures[1].local_msd, Some([0.0; 8]));

        // m=2
        assert_eq!(measures[2].m, 2);
        assert_eq!(measures[2].chords, [0, 0, 0, 1]);
        assert_eq!(measures[2].press_heads, 4);
        assert!((measures[2].hold_beats - 0.0).abs() < 1e-6);
        // Window of size 1 on m=2 has only 1 press row (row 384), so local_msd == [0.0; 8].
        assert_eq!(measures[2].local_msd, Some([0.0; 8]));

        // Verify JSONL output compiles cleanly and has expected top-level markers.
        let line = export_chart_jsonl(
            &dir,
            &simfile_path,
            0,
            &chart,
            &calc,
            ExportOptions {
                window_measures: 3,
                no_local_msd: false,
            },
        )
        .unwrap();
        assert!(line.starts_with("{\"schema_version\":1,"));
        assert!(line.contains("\"constant_bpm\":false"));
        assert!(line.contains("\"measures\":["));

        let line_no_local = export_chart_jsonl(
            &dir,
            &simfile_path,
            0,
            &chart,
            &calc,
            ExportOptions {
                window_measures: 3,
                no_local_msd: true,
            },
        )
        .unwrap();
        assert!(line_no_local.contains("\"local_msd\":null"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
