//! Headless chart inspection and corpus validation. No SDL or audio device required.
use quatrill_content::{
    LoadedChart, Simfile,
    difficulty::{
        CALC_VERSION, Calculator, RATES, SERIALIZATION_VERSION, SKILLSETS, serialize_chart,
    },
};
use quatrill_core::{
    autoplay,
    chart::NoteKind,
    patterns::{self, Pattern},
};
use rssp_core::timing;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
fn scan(dir: &Path, paths: &mut Vec<PathBuf>) -> Result<(), String> {
    for e in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let e = e.map_err(|e| e.to_string())?;
        let ty = e.file_type().map_err(|e| e.to_string())?;
        let p = e.path();
        if ty.is_dir() {
            scan(&p, paths)?;
        } else if ty.is_file()
            && p.extension()
                .and_then(|v| v.to_str())
                .is_some_and(|s| s.eq_ignore_ascii_case("sm") || s.eq_ignore_ascii_case("ssc"))
        {
            paths.push(p);
        }
    }
    Ok(())
}
const USAGE: &str = "usage: chartcheck list FILE | dump FILE INDEX | scan ROOT [MAX_FILES] | msd FILE INDEX [RATE|all] | msd-rows FILE INDEX | scan-msd ROOT [MAX_FILES] | auto FILE INDEX [RATE] | auto-trace FILE INDEX [RATE] [--legacy] | scan-auto ROOT [MAX_FILES] [RATE] | patterns FILE INDEX [RATE] | scan-patterns ROOT [MAX_FILES] | scan-grid ROOT [MAX_FILES]";
const GRID_HEADER: &str = "path\tchart\tbpm_segments\tbpm_min\tbpm_max\tconstant_bpm\tdominant_bpm_ratio\tstops\tdelays\twarps\tfakes\tfirst_row\tlast_row\tchecked_points\toff_grid_16\toff_grid_48\toff_grid_96";

#[derive(Debug, Clone, PartialEq)]
struct GridAudit {
    bpm_segments: usize,
    bpm_min: f64,
    bpm_max: f64,
    constant_bpm: bool,
    dominant_bpm_ratio: f64,
    stops: usize,
    delays: usize,
    warps: usize,
    fakes: usize,
    first_row: i32,
    last_row: i32,
    checked_points: usize,
    off_grid_16: usize,
    off_grid_48: usize,
    off_grid_96: usize,
}

fn dominant_bpm_ratio(segments: &[(f64, f64)], first_beat: f64, last_beat: f64) -> f64 {
    let span = last_beat - first_beat;
    if span <= 0.0 {
        return 1.0;
    }
    if segments.is_empty() {
        return 0.0;
    }
    let mut buckets = BTreeMap::<i64, f64>::new();
    for (i, &(beat, bpm)) in segments.iter().enumerate() {
        let seg_start = if i == 0 { f64::NEG_INFINITY } else { beat };
        let seg_end = segments
            .get(i + 1)
            .map(|&(b, _)| b)
            .unwrap_or(f64::INFINITY);
        let overlap = (seg_end.min(last_beat) - seg_start.max(first_beat)).max(0.0);
        if overlap > 0.0 {
            let key = (bpm * 1000.0).round() as i64;
            *buckets.entry(key).or_insert(0.0) += overlap;
        }
    }
    let max_beats = buckets.values().copied().fold(0.0_f64, f64::max);
    (max_beats / span).clamp(0.0, 1.0)
}

fn audit_grid(c: &LoadedChart) -> GridAudit {
    let mut first_row: Option<i32> = None;
    let mut last_row: Option<i32> = None;
    let mut checked_points = 0usize;
    let mut off_grid_16 = 0usize;
    let mut off_grid_48 = 0usize;
    let mut off_grid_96 = 0usize;

    let mut record = |row: i32| {
        checked_points += 1;
        first_row = Some(first_row.map_or(row, |v| v.min(row)));
        last_row = Some(last_row.map_or(row, |v| v.max(row)));
        if row.rem_euclid(12) != 0 {
            off_grid_16 += 1;
        }
        if row.rem_euclid(4) != 0 {
            off_grid_48 += 1;
        }
        if row.rem_euclid(2) != 0 {
            off_grid_96 += 1;
        }
    };

    for n in c.chart.notes() {
        if n.judgable && matches!(n.kind, NoteKind::Tap | NoteKind::Hold) {
            record(n.row);
            if n.kind == NoteKind::Hold
                && let Some(tail) = n.tail_row
            {
                record(tail);
            }
        }
    }

    let first_row = first_row.unwrap_or(0);
    let last_row = last_row.unwrap_or(0);

    let bpms = timing::bpm_segments(&c.timing);
    let bpm_segments = bpms.len();
    let (bpm_min, bpm_max) = if bpms.is_empty() {
        (0.0, 0.0)
    } else {
        bpms.iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &(_, b)| {
                (lo.min(b), hi.max(b))
            })
    };
    let constant_bpm = bpm_segments > 0 && (bpm_max - bpm_min).abs() < 1e-3;
    let dominant_bpm_ratio = if checked_points == 0 {
        1.0
    } else {
        dominant_bpm_ratio(
            &bpms,
            timing::note_row_to_beat(first_row),
            timing::note_row_to_beat(last_row),
        )
    };

    GridAudit {
        bpm_segments,
        bpm_min,
        bpm_max,
        constant_bpm,
        dominant_bpm_ratio,
        stops: timing::stops(&c.timing).len(),
        delays: timing::delays(&c.timing).len(),
        warps: timing::warps(&c.timing).len(),
        fakes: timing::fakes(&c.timing).len(),
        first_row,
        last_row,
        checked_points,
        off_grid_16,
        off_grid_48,
        off_grid_96,
    }
}

fn grid_line(path: &Path, chart_index: usize, g: &GridAudit) -> String {
    format!(
        "{}\t{chart_index}\t{}\t{:.4}\t{:.4}\t{}\t{:.4}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
        path.display(),
        g.bpm_segments,
        g.bpm_min,
        g.bpm_max,
        g.constant_bpm,
        g.dominant_bpm_ratio,
        g.stops,
        g.delays,
        g.warps,
        g.fakes,
        g.first_row,
        g.last_row,
        g.checked_points,
        g.off_grid_16,
        g.off_grid_48,
        g.off_grid_96
    )
}
fn msd_line(rate: f32, scores: [f32; 8]) -> String {
    format!(
        "{rate:.3}\t{}",
        scores
            .iter()
            .map(|v| format!("{v:.8}"))
            .collect::<Vec<_>>()
            .join("\t")
    )
}
fn auto_rate(arg: Option<std::ffi::OsString>) -> Result<f64, String> {
    let rate = arg
        .map(|x| {
            x.to_string_lossy()
                .parse::<f64>()
                .map_err(|_| "invalid rate")
        })
        .transpose()?
        .unwrap_or(1.0);
    if !rate.is_finite() || !(0.5..=2.0).contains(&rate) {
        return Err("rate must be 0.5..2.0".into());
    }
    Ok(rate)
}
fn auto_line(c: &quatrill_content::LoadedChart, rate: f64) -> Result<(String, bool), String> {
    let e = autoplay::check(&c.chart, rate)?;
    let s = &e.score;
    let perfect = s.total_heads > 0
        && s.counts[0] == s.total_heads
        && s.dropped == 0
        && s.mines_hit == 0
        && (s.final_accuracy() - 100.0).abs() < 1e-7;
    let row = format!(
        "{rate:.3}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.6}\t{}",
        s.total_heads,
        s.counts[0],
        s.counts[1],
        s.counts[2],
        s.counts[3],
        s.counts[4],
        s.counts[5],
        s.held,
        s.dropped,
        s.mines_hit,
        s.mines_avoided,
        e.late_edges,
        s.final_accuracy(),
        perfect
    );
    Ok((row, perfect))
}
const AUTO_HEADER: &str = "rate\theads\tw1\tw2\tw3\tw4\tw5\tmiss\theld\tdropped\tmines_hit\tmines_avoided\tlate_edges\twife3\tperfect";
// A trace is a chronological stream of submitted physical edges and the
// judgments emitted by each call. Passive deadlines may also emit judgments.
// Source times and rate-adjusted judgment times are explicitly separate.
fn trace_events(
    c: &quatrill_content::LoadedChart,
    e: &quatrill_core::judgment::Engine,
    from: usize,
    seq: usize,
    source: i64,
) {
    for event in &e.events[from..] {
        let n = &c.chart.notes()[event.note];
        println!(
            "judgment\t{seq}\t{source}\t{}\t{}\t\t\t{}\t{}\t{:?}\t{}\t{}\t{:?}\t{}",
            event.at_us,
            n.lane,
            event.note,
            n.row,
            n.kind,
            n.hit_us,
            n.end_us.map(|v| v.to_string()).unwrap_or_default(),
            event.kind,
            event.offset_us.map(|v| v.to_string()).unwrap_or_default()
        );
    }
}
fn auto_trace(c: &quatrill_content::LoadedChart, rate: f64, legacy: bool) -> Result<(), String> {
    use quatrill_core::judgment::Engine;
    let edges = if legacy {
        autoplay::AutoPlayer::legacy_edges_for_diagnostics(&c.chart, rate)
    } else {
        autoplay::AutoPlayer::new(&c.chart, rate).edges().to_vec()
    };
    let mut e = Engine::new(&c.chart, rate);
    println!(
        "record\tcall\tsource_us\treal_us\tlane\tdown\taccepted\tnote\trow\tnote_kind\thit_source_us\ttail_source_us\tjudgment\toffset_real_us"
    );
    for (seq, edge) in edges.iter().copied().enumerate() {
        let from = e.events.len();
        let before = e.edges.len();
        e.input(edge);
        println!(
            "edge\t{seq}\t{}\t{}\t{}\t{}\t{}\t\t\t\t\t\t\t",
            edge.source_us,
            (edge.source_us as f64 / rate).round() as i64,
            edge.lane,
            edge.down,
            e.edges.len() != before
        );
        trace_events(c, &e, from, seq, edge.source_us);
    }
    let last = c
        .chart
        .notes()
        .iter()
        .map(|n| n.end_us.unwrap_or(n.hit_us).max(n.hit_us))
        .max()
        .unwrap_or(0);
    let end = last.saturating_add((rate * 1_000_000.0).ceil() as i64);
    let from = e.events.len();
    e.advance(end);
    println!(
        "advance\t{}\t{end}\t{}\t\t\t\t\t\t\t\t\t\t",
        edges.len(),
        (end as f64 / rate).round() as i64
    );
    trace_events(c, &e, from, edges.len(), end);
    eprintln!(
        "trace legacy={legacy} rate={rate} edges={} accepted={} judgments={} heads={} judged={} drops={} mines_hit={} late_edges={} wife3={:.6}",
        edges.len(),
        e.edges.len(),
        e.events.len(),
        e.score.total_heads,
        e.score.judged_heads,
        e.score.dropped,
        e.score.mines_hit,
        e.late_edges,
        e.score.final_accuracy()
    );
    if e.late_edges != 0 || !e.finished() || e.score.judged_heads != e.score.total_heads {
        return Err("trace settlement incomplete".into());
    }
    Ok(())
}
fn run() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let cmd = args.next().ok_or(USAGE)?;
    let path = PathBuf::from(args.next().ok_or("missing file/root")?);
    match cmd.to_str() {
        Some("list") => {
            for c in Simfile::open(&path)?.charts()? {
                println!(
                    "{}\t{}\t{}\t{}",
                    c.index, c.difficulty, c.meter, c.description
                );
            }
        }
        Some("dump") => {
            let index = args
                .next()
                .ok_or("missing index")?
                .to_string_lossy()
                .parse::<usize>()
                .map_err(|_| "invalid index")?;
            let c = Simfile::open(&path)?.compile(index)?;
            println!("row\tlane\tkind\thit_us\ttail_row\tend_us\tjudgable\tkeysound_index");
            for n in c.chart.notes() {
                println!(
                    "{}\t{}\t{:?}\t{}\t{}\t{}\t{}\t{}",
                    n.row,
                    n.lane,
                    n.kind,
                    n.hit_us,
                    n.tail_row.map(|v| v.to_string()).unwrap_or_default(),
                    n.end_us.map(|v| v.to_string()).unwrap_or_default(),
                    n.judgable,
                    n.keysound_index.map(|v| v.to_string()).unwrap_or_default()
                );
            }
        }
        Some("msd") | Some("msd-rows") => {
            let index = args
                .next()
                .ok_or("missing index")?
                .to_string_lossy()
                .parse::<usize>()
                .map_err(|_| "invalid index")?;
            let c = Simfile::open(&path)?.compile(index)?;
            let rows = serialize_chart(&c)?;
            if cmd.to_str() == Some("msd-rows") {
                if args.next().is_some() {
                    return Err(USAGE.into());
                }
                println!("row\tmask\tseconds");
                for row in rows {
                    println!("{}\t{}\t{}", row.row, row.mask, row.seconds);
                }
            } else {
                let rate = args
                    .next()
                    .map(|v| v.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "1.0".into());
                if args.next().is_some() {
                    return Err(USAGE.into());
                }
                let start = std::time::Instant::now();
                let table = Calculator::new()?.calculate_rows(&rows)?;
                eprintln!(
                    "MinaCalc v{CALC_VERSION} serialization={SERIALIZATION_VERSION} rows={} elapsed_ms={:.3}",
                    rows.len(),
                    start.elapsed().as_secs_f64() * 1000.0
                );
                println!("rate\t{}", SKILLSETS.join("\t"));
                if rate == "all" {
                    for (r, scores) in RATES.into_iter().zip(table.rates) {
                        println!("{}", msd_line(r, scores));
                    }
                } else {
                    let r = rate.parse::<f32>().map_err(|_| "invalid rate")?;
                    println!("{}", msd_line(r, table.at_rate(r)?));
                }
            }
        }
        Some("patterns") => {
            let index = args
                .next()
                .ok_or("missing index")?
                .to_string_lossy()
                .parse::<usize>()
                .map_err(|_| "invalid index")?;
            let rate = auto_rate(args.next())?;
            if args.next().is_some() {
                return Err(USAGE.into());
            }
            let c = Simfile::open(&path)?.compile(index)?;
            let start = std::time::Instant::now();
            let a = patterns::analyze(&c.chart)?;
            eprintln!(
                "Pattern detector v{} rows={} elapsed_ms={:.3} rate={rate}",
                patterns::DETECTOR_VERSION,
                a.rows().len(),
                start.elapsed().as_secs_f64() * 1000.0
            );
            eprintln!("pattern\trows\tnotes");
            println!("pattern\trow\thit_us\tmask\tnote_indices\trps\tnps");
            for p in Pattern::ALL {
                eprintln!(
                    "{}\t{}\t{}",
                    p.name(),
                    a.matching_rows(p).count(),
                    a.matching_notes(p).count()
                );
                for (i, r) in a.matching_rows(p) {
                    let speed = a.speed_at(i, p, rate).ok_or("matched row has no speed")?;
                    let ids = r
                        .note_indices()
                        .map(|i| i.to_string())
                        .collect::<Vec<_>>()
                        .join(",");
                    println!(
                        "{}\t{}\t{}\t{}\t{}\t{:.6}\t{:.6}",
                        p.name(),
                        r.row,
                        r.hit_us,
                        r.mask,
                        ids,
                        speed.rps,
                        speed.nps
                    );
                }
            }
            let s = a.special();
            eprintln!(
                "holds={} rolls={} mines={} lifts={}",
                s.holds.len(),
                s.rolls.len(),
                s.mines.len(),
                s.lifts.len()
            );
        }
        Some("scan-patterns") => {
            let limit = args
                .next()
                .map(|v| {
                    v.to_string_lossy()
                        .parse::<usize>()
                        .map_err(|_| "invalid max files")
                })
                .transpose()?
                .unwrap_or(50);
            if args.next().is_some() {
                return Err(USAGE.into());
            }
            let mut paths = Vec::new();
            scan(&path, &mut paths)?;
            paths.sort();
            let start = std::time::Instant::now();
            let (mut files, mut charts, mut ok, mut errors) = (0, 0, 0, 0);
            let mut detector_ms = 0.0;
            println!(
                "path\tchart\tpress_heads\t{}\tholds\trolls\tmines\tlifts",
                Pattern::ALL.map(Pattern::name).join("\t")
            );
            for p in paths.into_iter().take(limit) {
                files += 1;
                let f = match Simfile::open(&p) {
                    Ok(f) => f,
                    Err(e) => {
                        errors += 1;
                        eprintln!("FAIL\t{}\t{e}", p.display());
                        continue;
                    }
                };
                let infos = match f.charts() {
                    Ok(c) => c,
                    Err(e) => {
                        errors += 1;
                        eprintln!("FAIL\t{}\t{e}", p.display());
                        continue;
                    }
                };
                for i in infos {
                    charts += 1;
                    let result = f.compile(i.index).and_then(|c| {
                        let t = std::time::Instant::now();
                        let a = patterns::analyze(&c.chart)?;
                        detector_ms += t.elapsed().as_secs_f64() * 1000.0;
                        Ok(a)
                    });
                    match result {
                        Ok(a) => {
                            ok += 1;
                            let heads = a
                                .rows()
                                .iter()
                                .map(|r| r.note_count() as usize)
                                .sum::<usize>();
                            let counts = Pattern::ALL
                                .map(|p| a.matching_notes(p).count().to_string())
                                .join("\t");
                            let s = a.special();
                            println!(
                                "{}\t{}\t{heads}\t{counts}\t{}\t{}\t{}\t{}",
                                p.display(),
                                i.index,
                                s.holds.len(),
                                s.rolls.len(),
                                s.mines.len(),
                                s.lifts.len()
                            );
                        }
                        Err(e) => {
                            errors += 1;
                            eprintln!("FAIL\t{}\t{}\t{e}", p.display(), i.index);
                        }
                    }
                }
            }
            eprintln!(
                "Pattern detector v{} files={files} charts={charts} ok={ok} errors={errors} detector_ms={detector_ms:.3} elapsed_s={:.3}",
                patterns::DETECTOR_VERSION,
                start.elapsed().as_secs_f64()
            );
            if errors > 0 {
                return Err("corpus had pattern detector or compile errors".into());
            }
        }
        Some("auto") => {
            let index = args
                .next()
                .ok_or("missing index")?
                .to_string_lossy()
                .parse::<usize>()
                .map_err(|_| "invalid index")?;
            let rate = auto_rate(args.next())?;
            if args.next().is_some() {
                return Err(USAGE.into());
            }
            let c = Simfile::open(&path)?.compile(index)?;
            let (row, _) = auto_line(&c, rate)?;
            println!("{AUTO_HEADER}\n{row}");
            eprintln!(
                "Autoplay settlement and dispatch-cadence comparison passed (unranked; not Etterna parity)"
            );
        }
        Some("auto-trace") => {
            let index = args
                .next()
                .ok_or("missing index")?
                .to_string_lossy()
                .parse::<usize>()
                .map_err(|_| "invalid index")?;
            let rate = auto_rate(args.next())?;
            let legacy = match args.next() {
                None => false,
                Some(v) if v == "--legacy" => true,
                _ => return Err(USAGE.into()),
            };
            if args.next().is_some() {
                return Err(USAGE.into());
            }
            let c = Simfile::open(&path)?.compile(index)?;
            auto_trace(&c, rate, legacy)?;
        }
        Some("scan-auto") => {
            let limit = args
                .next()
                .map(|v| {
                    v.to_string_lossy()
                        .parse::<usize>()
                        .map_err(|_| "invalid max files")
                })
                .transpose()?
                .unwrap_or(50);
            let rate = auto_rate(args.next())?;
            if args.next().is_some() {
                return Err(USAGE.into());
            }
            let mut paths = Vec::new();
            scan(&path, &mut paths)?;
            paths.sort();
            let start = std::time::Instant::now();
            let (mut files, mut charts, mut ok, mut imperfect, mut errors) = (0, 0, 0, 0, 0);
            println!("path\tchart\t{AUTO_HEADER}");
            for p in paths.into_iter().take(limit) {
                files += 1;
                let f = match Simfile::open(&p) {
                    Ok(f) => f,
                    Err(e) => {
                        errors += 1;
                        eprintln!("FAIL\t{}\t{e}", p.display());
                        continue;
                    }
                };
                let infos = match f.charts() {
                    Ok(c) => c,
                    Err(e) => {
                        errors += 1;
                        eprintln!("FAIL\t{}\t{e}", p.display());
                        continue;
                    }
                };
                for i in infos {
                    charts += 1;
                    match f.compile(i.index).and_then(|c| auto_line(&c, rate)) {
                        Ok((row, perfect)) => {
                            ok += 1;
                            if !perfect {
                                imperfect += 1;
                            }
                            println!("{}\t{}\t{row}", p.display(), i.index);
                        }
                        Err(e) => {
                            errors += 1;
                            eprintln!("FAIL\t{}\t{}\t{e}", p.display(), i.index);
                        }
                    }
                }
            }
            eprintln!(
                "Autoplay rate={rate} files={files} charts={charts} ok={ok} imperfect={imperfect} errors={errors} elapsed_s={:.3}",
                start.elapsed().as_secs_f64()
            );
            if errors > 0 {
                return Err("autoplay settlement or determinism errors".into());
            }
        }
        Some("scan-msd") => {
            let limit = args
                .next()
                .map(|v| {
                    v.to_string_lossy()
                        .parse::<usize>()
                        .map_err(|_| "invalid max files")
                })
                .transpose()?
                .unwrap_or(50);
            if args.next().is_some() {
                return Err(USAGE.into());
            }
            let mut paths = Vec::new();
            scan(&path, &mut paths)?;
            paths.sort();
            let calc = Calculator::new()?;
            let start = std::time::Instant::now();
            let (mut files, mut charts, mut ok, mut errors, mut zero, mut skipped) =
                (0, 0, 0, 0, 0, 0);
            println!("path\tchart\trate\t{}", SKILLSETS.join("\t"));
            for p in paths.into_iter().take(limit) {
                files += 1;
                let f = match Simfile::open(&p) {
                    Ok(f) => f,
                    Err(e) => {
                        errors += 1;
                        eprintln!("FAIL\t{}\t{e}", p.display());
                        continue;
                    }
                };
                let infos = match f.charts() {
                    Ok(c) => c,
                    Err(e) => {
                        errors += 1;
                        eprintln!("FAIL\t{}\t{e}", p.display());
                        continue;
                    }
                };
                if infos.is_empty() {
                    skipped += 1;
                    continue;
                }
                for i in infos {
                    charts += 1;
                    match f.compile(i.index).and_then(|c| calc.calculate(&c)) {
                        Ok(t) => {
                            ok += 1;
                            let scores = t.rates[3];
                            if scores.iter().all(|v| *v == 0.0) {
                                zero += 1;
                            }
                            println!("{}\t{}\t{}", p.display(), i.index, msd_line(1.0, scores));
                        }
                        Err(e) => {
                            errors += 1;
                            eprintln!("FAIL\t{}\t{}\t{e}", p.display(), i.index);
                        }
                    }
                }
            }
            eprintln!(
                "MinaCalc v{CALC_VERSION} files={files} charts={charts} ok={ok} errors={errors} zero_at_1x={zero} skipped_non4k={skipped} elapsed_s={:.3}",
                start.elapsed().as_secs_f64()
            );
            if errors > 0 {
                return Err("corpus had MSD errors".into());
            }
        }
        Some("scan-grid") => {
            let limit = args
                .next()
                .map(|v| {
                    v.to_string_lossy()
                        .parse::<usize>()
                        .map_err(|_| "invalid max files")
                })
                .transpose()?
                .unwrap_or(usize::MAX);
            if args.next().is_some() {
                return Err(USAGE.into());
            }
            let mut paths = Vec::new();
            scan(&path, &mut paths)?;
            paths.sort();
            let start = std::time::Instant::now();
            let (mut files, mut charts, mut ok, mut errors, mut skipped) = (0, 0, 0, 0, 0);
            println!("{GRID_HEADER}");
            for p in paths.into_iter().take(limit) {
                files += 1;
                let f = match Simfile::open(&p) {
                    Ok(f) => f,
                    Err(e) => {
                        errors += 1;
                        eprintln!("FAIL\t{}\t{e}", p.display());
                        continue;
                    }
                };
                let infos = match f.charts() {
                    Ok(c) => c,
                    Err(e) => {
                        errors += 1;
                        eprintln!("FAIL\t{}\t{e}", p.display());
                        continue;
                    }
                };
                if infos.is_empty() {
                    skipped += 1;
                    continue;
                }
                for i in infos {
                    charts += 1;
                    match f.compile(i.index) {
                        Ok(c) => {
                            ok += 1;
                            let audit = audit_grid(&c);
                            println!("{}", grid_line(&p, i.index, &audit));
                        }
                        Err(e) => {
                            errors += 1;
                            eprintln!("FAIL\t{}\t{}\t{e}", p.display(), i.index);
                        }
                    }
                }
            }
            eprintln!(
                "files={files} charts={charts} ok={ok} errors={errors} skipped_non4k={skipped} elapsed_s={:.3}",
                start.elapsed().as_secs_f64()
            );
            if errors > 0 {
                return Err("corpus had grid audit errors".into());
            }
        }
        Some("scan") => {
            let limit = args
                .next()
                .map(|v| {
                    v.to_string_lossy()
                        .parse::<usize>()
                        .map_err(|_| "invalid max files")
                })
                .transpose()?
                .unwrap_or(usize::MAX);
            let mut paths = Vec::new();
            scan(&path, &mut paths)?;
            paths.sort();
            let mut files = 0;
            let mut charts = 0;
            let mut ok = 0;
            let mut errors = 0;
            let mut skipped = 0;
            let start = std::time::Instant::now();
            for p in paths.into_iter().take(limit) {
                files += 1;
                let f = match Simfile::open(&p) {
                    Ok(f) => f,
                    Err(e) => {
                        errors += 1;
                        eprintln!("FAIL\t{}\t{e}", p.display());
                        continue;
                    }
                };
                let infos = match f.charts() {
                    Ok(c) => c,
                    Err(e) => {
                        errors += 1;
                        eprintln!("FAIL\t{}\t{e}", p.display());
                        continue;
                    }
                };
                if infos.is_empty() {
                    skipped += 1;
                    continue;
                }
                for i in infos {
                    charts += 1;
                    match f.compile(i.index) {
                        Ok(c) => {
                            ok += 1;
                            println!(
                                "OK\t{}\t{}\t{}\t{}",
                                p.display(),
                                i.index,
                                c.chart.notes().len(),
                                c.chart
                                    .notes()
                                    .last()
                                    .map(|n| n.end_us.unwrap_or(n.hit_us))
                                    .unwrap_or(0)
                            );
                        }
                        Err(e) => {
                            errors += 1;
                            eprintln!("FAIL\t{}\t{}\t{e}", p.display(), i.index);
                        }
                    }
                }
            }
            eprintln!(
                "files={files} charts={charts} ok={ok} errors={errors} skipped_non4k={skipped} elapsed_s={:.3}",
                start.elapsed().as_secs_f64()
            );
            if errors > 0 {
                return Err("corpus had compile errors".into());
            }
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("chartcheck: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn compile_temp_simfile(ext: &str, content: &str) -> LoadedChart {
        static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "quatrill-chartcheck-grid-{}-{id}.{ext}",
            std::process::id()
        ));
        std::fs::write(&path, content).expect("write temp simfile");
        let compiled = Simfile::open(&path)
            .and_then(|s| s.compile(0))
            .expect("compile temp simfile");
        let _ = std::fs::remove_file(&path);
        compiled
    }

    #[test]
    fn grid_audit_constant_bpm() {
        let sm = "\
#TITLE:ConstBPM;
#OFFSET:0.0;
#BPMS:0.000=160.000;
#NOTES:
     dance-single:
     :
     Challenge:
     10:
     0,0,0,0,0:
1000
0000
0000
0000
0100
0000
0000
0000
0010
0000
0000
0000
0001
0000
0000
0000
,
1000
0000
0000
0000
;
";
        let chart = compile_temp_simfile("sm", sm);
        let audit = audit_grid(&chart);
        assert_eq!(audit.bpm_segments, 1);
        assert!((audit.bpm_min - 160.0).abs() < 1e-6);
        assert!((audit.bpm_max - 160.0).abs() < 1e-6);
        assert!(audit.constant_bpm);
        assert!((audit.dominant_bpm_ratio - 1.0).abs() < 1e-6);
        assert_eq!(
            (audit.stops, audit.delays, audit.warps, audit.fakes),
            (0, 0, 0, 0)
        );
        assert_eq!(audit.first_row, 0);
        assert_eq!(audit.last_row, 192);
        assert_eq!(audit.checked_points, 5);
        assert_eq!(
            (audit.off_grid_16, audit.off_grid_48, audit.off_grid_96),
            (0, 0, 0)
        );
    }

    #[test]
    fn grid_audit_ending_slowdown_dominant_bpm_ratio() {
        // 5 measures = beats 0..20. Beat 0..16 is 180 BPM (16 beats),
        // beat 16..20 is 90 BPM (4 beats) -> dominant ratio = 16 / 20 = 0.8.
        let sm = "\
#TITLE:EndingSlowdown;
#OFFSET:0.0;
#BPMS:0.000=180.000,16.000=90.000;
#NOTES:
     dance-single:
     :
     Challenge:
     10:
     0,0,0,0,0:
1000
0000
0000
0000
,
0000
0000
0000
0000
,
0000
0000
0000
0000
,
0000
0000
0000
0000
,
0100
0000
0000
0000
,
0010
0000
0000
0000
;
";
        let chart = compile_temp_simfile("sm", sm);
        let audit = audit_grid(&chart);
        assert_eq!(audit.bpm_segments, 2);
        assert!((audit.bpm_min - 90.0).abs() < 1e-6);
        assert!((audit.bpm_max - 180.0).abs() < 1e-6);
        assert!(!audit.constant_bpm);
        assert_eq!(audit.first_row, 0);
        assert_eq!(audit.last_row, 960);
        assert!((audit.dominant_bpm_ratio - 0.8).abs() < 1e-6);
    }

    #[test]
    fn grid_audit_timing_event_counts() {
        let ssc = "\
#VERSION:0.83;
#TITLE:TimingEvents;
#OFFSET:0.0;
#BPMS:0.000=150.000;
#STOPS:1.000=0.250,3.000=0.500;
#DELAYS:2.000=0.100;
#WARPS:4.000=1.000;
#FAKES:6.000=1.000;
#NOTEDATA:;
#STEPSTYPE:dance-single;
#DIFFICULTY:Challenge;
#METER:10;
#NOTES:
1000
0100
0010
0001
,
1000
0000
0000
0000
;
";
        let chart = compile_temp_simfile("ssc", ssc);
        let audit = audit_grid(&chart);
        assert_eq!(audit.stops, 2);
        assert_eq!(audit.delays, 1);
        assert_eq!(audit.warps, 1);
        assert_eq!(audit.fakes, 1);
    }

    #[test]
    fn grid_audit_off_grid_16_48_96_and_hold_tail() {
        // Measure 0 (192 rows, 64 subdivisions -> 3 rows per line):
        //   line 0  -> row 0  (aligned 16/48/96)
        //   line 4  -> row 12 (1/16, aligned 16/48/96)
        //   line 2  -> row 6  (1/32, off 16 & 48, on 96)
        //   line 1  -> row 3  (1/64, off 16, 48, 96)
        //   line 16 -> row 48 (Hold head, aligned 16/48/96)
        //   line 17 -> row 51 (Hold tail, off 16, 48, 96)
        // Measure 1 (12 subdivisions -> 16 rows per line):
        //   line 1  -> row 208 (192 + 16, 1/12 triplet: off 16, on 48 & 96)
        let mut m0 = vec!["0000"; 64];
        m0[0] = "1000";
        m0[1] = "0100";
        m0[2] = "0010";
        m0[4] = "0001";
        m0[16] = "2000";
        m0[17] = "3000";
        let mut m1 = vec!["0000"; 12];
        m1[1] = "1000";
        let sm = format!(
            "#TITLE:GridCheck;\n#OFFSET:0.0;\n#BPMS:0.000=120.000;\n#NOTES:\n     dance-single:\n     :\n     Challenge:\n     10:\n     0,0,0,0,0:\n{}\n,\n{}\n;\n",
            m0.join("\n"),
            m1.join("\n")
        );
        let chart = compile_temp_simfile("sm", &sm);
        let audit = audit_grid(&chart);
        assert_eq!(audit.first_row, 0);
        assert_eq!(audit.last_row, 208);
        assert_eq!(audit.checked_points, 7);
        // off_grid_16: rows 3, 6, 51, 208 -> 4
        // off_grid_48: rows 3, 6, 51 -> 3
        // off_grid_96: rows 3, 51 -> 2
        assert_eq!(audit.off_grid_16, 4);
        assert_eq!(audit.off_grid_48, 3);
        assert_eq!(audit.off_grid_96, 2);
        assert_eq!(
            GRID_HEADER.split('\t').count(),
            grid_line(Path::new("x.sm"), 0, &audit).split('\t').count()
        );
    }
}
