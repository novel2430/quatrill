//! R01 developer/acceptance CLI. No SDL window or audio device needed.
use quatrill_content::library::{Library, ScanEvent, default_db_path, refresh_background};
use std::{path::PathBuf, time::Instant};
const USAGE: &str = "usage: librarycheck [--db FILE] scan [SONGS_ROOT ...] | list [RATE] | errors | roots\nscan with explicit roots replaces configured roots; without roots refreshes the saved set.";
fn safe(s: &str) -> String {
    s.replace('\t', "\\t")
        .replace('\r', "\\r")
        .replace('\n', "\\n")
}
fn run() -> Result<bool, String> {
    let mut args = std::env::args_os().skip(1);
    let mut cmd = args.next().ok_or(USAGE)?;
    let db = if cmd == "--db" {
        let p = PathBuf::from(args.next().ok_or(USAGE)?);
        cmd = args.next().ok_or(USAGE)?;
        p
    } else {
        default_db_path()?
    };
    match cmd.to_str() {
        Some("scan") => {
            let mut roots: Vec<PathBuf> = args.map(PathBuf::from).collect();
            if roots.is_empty() {
                roots = Library::open_reader(&db)?.roots()?;
            }
            if roots.is_empty() {
                return Err("no saved roots; specify one or more Songs directories".into());
            }
            let start = Instant::now();
            let rx = refresh_background(db, roots)?;
            while let Ok(event) = rx.recv() {
                match event {
                    ScanEvent::RootStarted(p) => eprintln!("Scanning {}", p.display()),
                    ScanEvent::RootFailed { path, message } => {
                        eprintln!("ROOT ERROR {}: {message}", path.display())
                    }
                    ScanEvent::File {
                        path: _,
                        done,
                        total,
                    } => {
                        if done == total || done % 128 == 0 {
                            eprintln!("{done}/{total} files");
                        }
                    }
                    ScanEvent::Finished(result) => {
                        let r = result?;
                        println!(
                            "roots_ok\troots_failed\tfiles_seen\tfiles_reused\tfiles_parsed\tfiles_removed\tcharts_compiled\tmsd_hits\tmsd_calculated\tdiagnostics_new\telapsed_ms"
                        );
                        println!(
                            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                            r.roots_ok,
                            r.roots_failed,
                            r.files_seen,
                            r.files_reused,
                            r.files_parsed,
                            r.files_removed,
                            r.charts_compiled,
                            r.msd_hits,
                            r.msd_calculated,
                            r.diagnostics_new,
                            start.elapsed().as_millis()
                        );
                        return Ok(r.roots_failed == 0);
                    }
                }
            }
            Err("scan worker exited without result".into())
        }
        Some("list") => {
            let rate = args
                .next()
                .map(|v| {
                    v.to_string_lossy()
                        .parse::<f32>()
                        .map_err(|_| "invalid rate")
                })
                .transpose()?
                .unwrap_or(1.0);
            if !rate.is_finite() || rate <= 0.0 || args.next().is_some() {
                return Err(USAGE.into());
            }
            let lib = Library::open_reader(&db)?;
            println!(
                "root\tpack\tsong\ttitle\tartist\tcredit\tdifficulty\tmeter\tchart_index\tchart_id\tmsd\tavailable\tsimfile"
            );
            for c in lib.charts()? {
                let msd = c
                    .msd
                    .map(|m| m.at_rate(rate))
                    .transpose()?
                    .map(|s| format!("{:.4}", s[0]))
                    .unwrap_or_default();
                println!(
                    "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    safe(&c.root.to_string_lossy()),
                    safe(&c.pack),
                    safe(&c.song),
                    safe(&c.title),
                    safe(&c.artist),
                    safe(&c.credit),
                    safe(&c.difficulty),
                    safe(&c.meter),
                    c.chart_index,
                    c.chart_id,
                    msd,
                    c.root_available,
                    safe(&c.simfile.to_string_lossy())
                );
            }
            Ok(true)
        }
        Some("errors") => {
            if args.next().is_some() {
                return Err(USAGE.into());
            }
            let lib = Library::open_reader(&db)?;
            println!("root\tsimfile\tchart_index\tstage\tmessage");
            for d in lib.diagnostics()? {
                println!(
                    "{}\t{}\t{}\t{}\t{}",
                    safe(&d.root.to_string_lossy()),
                    safe(
                        &d.simfile
                            .map(|p| p.to_string_lossy().into_owned())
                            .unwrap_or_default()
                    ),
                    d.chart_index.map(|i| i.to_string()).unwrap_or_default(),
                    d.stage,
                    safe(&d.message)
                );
            }
            Ok(true)
        }
        Some("roots") => {
            if args.next().is_some() {
                return Err(USAGE.into());
            }
            for r in Library::open_reader(&db)?.roots()? {
                println!("{}", r.display());
            }
            Ok(true)
        }
        _ => Err(USAGE.into()),
    }
}
fn main() {
    match run() {
        Ok(true) => {}
        Ok(false) => std::process::exit(2),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
