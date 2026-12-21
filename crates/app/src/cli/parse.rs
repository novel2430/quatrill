use super::{AnalyticsCommand, Backfill, Command, Summary, Topic};
use crate::terminal::ColorMode;
use crate::{
    session::request::{PlayMode, Presentation, SessionRequest, SessionSource},
    ui::runtime::{LaunchRequest, LibraryRequest},
};
use std::{
    collections::{HashSet, VecDeque},
    ffi::OsString,
    path::PathBuf,
    str::FromStr,
};

struct Cursor {
    args: VecDeque<OsString>,
    seen: HashSet<String>,
}
impl Cursor {
    fn new(args: impl IntoIterator<Item = OsString>) -> Self {
        Self {
            args: args.into_iter().collect(),
            seen: HashSet::new(),
        }
    }
    fn peek(&self) -> Option<&str> {
        self.args.front().and_then(|s| s.to_str())
    }
    fn word(&mut self, name: &str) -> Result<String, String> {
        self.args
            .pop_front()
            .ok_or_else(|| format!("missing {name}"))?
            .into_string()
            .map_err(|_| format!("invalid {name}: expected UTF-8 command or option"))
    }
    fn value(&mut self, name: &str) -> Result<OsString, String> {
        if self
            .peek()
            .is_some_and(|s| s.starts_with("--") || s == "-h" || s == "-V")
        {
            return Err(format!("missing value for {name}"));
        }
        self.args
            .pop_front()
            .ok_or_else(|| format!("missing value for {name}"))
    }
    fn path(&mut self, name: &str) -> Result<PathBuf, String> {
        let v = self.value(name)?;
        if v.is_empty() {
            return Err(format!("empty path for {name}"));
        }
        Ok(v.into())
    }
    fn positional_path(&mut self) -> Result<PathBuf, String> {
        if self.peek() == Some("--") {
            self.args.pop_front();
            let v = self
                .args
                .pop_front()
                .ok_or("missing simfile path after --")?;
            if v.is_empty() {
                return Err("empty simfile path".into());
            }
            return Ok(v.into());
        }
        self.path("simfile")
    }
    fn number<T: FromStr>(&mut self, name: &str) -> Result<T, String> {
        let v = self.value(name)?;
        v.to_str()
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| format!("invalid value for {name}"))
    }
    fn option(&mut self) -> Result<Option<String>, String> {
        if self.args.is_empty() {
            return Ok(None);
        }
        let flag = self.word("option")?;
        if flag != "--songs" && !self.seen.insert(flag.clone()) {
            return Err(format!("duplicate option: {flag}"));
        }
        Ok(Some(flag))
    }
    fn help(&mut self, topic: Topic) -> Result<Option<Command>, String> {
        if matches!(self.peek(), Some("--help" | "-h")) {
            self.args.pop_front();
            self.end()?;
            return Ok(Some(Command::Help(topic)));
        }
        Ok(None)
    }
    fn end(&self) -> Result<(), String> {
        if self.args.is_empty() {
            Ok(())
        } else {
            Err(format!("unexpected argument: {:?}", self.args[0]))
        }
    }
}
fn unknown(flag: &str) -> String {
    match flag {
        "--simfile"
        | "--list-charts"
        | "--lab"
        | "--audio"
        | "--capture"
        | "--analytics-summary"
        | "--pattern-summary"
        | "--pattern-backfill"
        | "--timing-summary"
        | "--timing-backfill"
        | "--progression-summary" => format!(
            "legacy option {flag} is not supported here; see quatrill --help and docs/CLI.md"
        ),
        _ => format!("unknown or inapplicable argument: {flag}; see command --help"),
    }
}
fn presentation(flag: &str, c: &mut Cursor, p: &mut Presentation) -> Result<bool, String> {
    match flag {
        "--fps" => {
            let n: u32 = c.number(flag)?;
            if n > 1000 {
                return Err("fps must be 0 (unlimited) or 1..1000".into());
            }
            p.fps = Some(n);
        }
        "--vsync" | "--no-vsync" => {
            if p.vsync.is_some() {
                return Err("--vsync and --no-vsync are mutually exclusive".into());
            }
            p.vsync = Some(flag == "--vsync");
        }
        _ => return Ok(false),
    }
    Ok(true)
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Play,
    Lab,
    Renderer,
    Gameplay,
    Audio,
}
fn session(c: &mut Cursor, scope: Scope) -> Result<Command, String> {
    let chart = matches!(scope, Scope::Play | Scope::Gameplay);
    let mut r = if chart {
        SessionRequest::chart(c.positional_path()?, 0)
    } else {
        SessionRequest::synthetic()
    };
    let mut index = None;
    let mut lab_path = None;
    let mut idle = false;
    let mut audio = scope == Scope::Audio;
    while let Some(flag) = c.option()? {
        if presentation(&flag, c, &mut r.presentation)? {
            continue;
        }
        match flag.as_str() {
            "--chart" if chart || scope == Scope::Lab => index = Some(c.number(&flag)?),
            "--simfile" if scope == Scope::Lab => lab_path = Some(c.path(&flag)?),
            "--idle" if matches!(scope, Scope::Lab | Scope::Renderer) => idle = true,
            "--audio" if scope == Scope::Lab => audio = true,
            "--music" if chart || matches!(scope, Scope::Audio | Scope::Lab) => {
                r.music = Some(c.path(&flag)?);
                audio = true;
            }
            "--buffer" if chart || matches!(scope, Scope::Audio | Scope::Lab) => {
                let n: u32 = c.number(&flag)?;
                if !(32..=8192).contains(&n) {
                    return Err("buffer must be 32..8192".into());
                }
                r.buffer = Some(n);
            }
            "--rate" if chart || matches!(scope, Scope::Audio | Scope::Lab) => {
                let v: f64 = c.number(&flag)?;
                if !(0.5..=2.0).contains(&v) {
                    return Err("rate must be 0.5..2.0".into());
                }
                r.rate = v;
            }
            "--offset-ms" if chart || scope == Scope::Lab => {
                let v: f64 = c.number(&flag)?;
                if !(-500.0..=500.0).contains(&v) {
                    return Err("offset must be -500..500 ms".into());
                }
                r.offset_ms = v;
            }
            "--xmod" if chart || scope == Scope::Lab => {
                let v: f32 = c.number(&flag)?;
                if !(0.25..=10.0).contains(&v) {
                    return Err("X multiplier must be 0.25..10".into());
                }
                r.xmod = Some(v);
            }
            "--autoplay" if chart || scope == Scope::Lab => r.mode = PlayMode::Autoplay,
            "--exit-on-complete" if chart || scope == Scope::Lab => {
                r.capture.exit_on_complete = true
            }
            "--output" if scope != Scope::Play => r.capture.output = Some(c.path(&flag)?),
            "--seconds" if scope != Scope::Play => {
                let v: f64 = c.number(&flag)?;
                if !v.is_finite() || v <= 0.0 || v > 3600.0 {
                    return Err("seconds must be in (0, 3600]".into());
                }
                r.capture.seconds = Some(v);
            }
            "--unattended" if scope == Scope::Gameplay => r.capture.unattended = true,
            "--capture-options" if scope == Scope::Gameplay => {
                r.capture.options = Some(c.path(&flag)?)
            }
            _ => return Err(unknown(&flag)),
        }
    }
    if let Some(path) = lab_path {
        r.source = SessionSource::Chart {
            path,
            index: index.unwrap_or(0),
            diagnostic: true,
        };
    }
    match &mut r.source {
        SessionSource::Chart { index: target, .. } => {
            *target = index.unwrap_or(0);
            if idle {
                return Err("--idle requires a synthetic scene".into());
            }
        }
        SessionSource::Synthetic {
            idle: target,
            audio: enabled,
        } => {
            *target = idle;
            *enabled = audio;
            if index.is_some()
                || c.seen.contains("--offset-ms")
                || r.xmod.is_some()
                || matches!(&r.mode, PlayMode::Autoplay)
                || r.capture.exit_on_complete
            {
                return Err("chart options require dev lab --simfile FILE".into());
            }
            if !audio && (r.buffer.is_some() || c.seen.contains("--rate")) {
                return Err(
                    "synthetic audio options require dev lab --audio or --music FILE".into(),
                );
            }
        }
    }
    if matches!(scope, Scope::Renderer | Scope::Gameplay | Scope::Audio)
        && r.capture.output.is_none()
    {
        return Err("capture requires --output DIR".into());
    }
    if r.capture.options.is_some() && !matches!(&r.mode, PlayMode::Autoplay) {
        return Err("--capture-options requires --autoplay".into());
    }
    if r.capture.unattended
        && (!matches!(&r.mode, PlayMode::Autoplay) || r.capture.seconds.is_none())
    {
        return Err("--unattended requires --autoplay and --seconds".into());
    }
    Ok(Command::Launch(LaunchRequest::Direct(r)))
}
fn library(c: &mut Cursor) -> Result<Command, String> {
    let mut r = LibraryRequest::default();
    while let Some(flag) = c.option()? {
        if presentation(&flag, c, &mut r.presentation)? {
            continue;
        }
        match flag.as_str() {
            "--songs" => r.songs.push(c.path(&flag)?),
            "--library-db" => r.library_db = Some(c.path(&flag)?),
            _ => return Err(unknown(&flag)),
        }
    }
    Ok(Command::Launch(LaunchRequest::Library(r)))
}
fn analytics(c: &mut Cursor) -> Result<Command, String> {
    if let Some(h) = c.help(Topic::Analytics)? {
        return Ok(h);
    }
    let operation = c.word("analytics operation (summary or backfill)")?;
    let topic = match operation.as_str() {
        "summary" => Topic::Summary,
        "backfill" => Topic::Backfill,
        _ => return Err(unknown(&operation)),
    };
    if let Some(h) = c.help(topic)? {
        return Ok(h);
    }
    let kind = c.word("analytics target")?;
    let mut db = None;
    while let Some(flag) = c.option()? {
        if flag == "--library-db" {
            db = Some(c.path(&flag)?);
        } else {
            return Err(unknown(&flag));
        }
    }
    let command = if topic == Topic::Summary {
        let kind = match kind.as_str() {
            "activity" => Summary::Activity,
            "patterns" => Summary::Patterns,
            "timing" => Summary::Timing,
            "progression" => Summary::Progression,
            _ => return Err(unknown(&kind)),
        };
        if db.is_some() && kind != Summary::Activity {
            return Err("--library-db is only used by activity summary or backfill".into());
        }
        AnalyticsCommand::Summary(kind, db)
    } else {
        let kind = match kind.as_str() {
            "patterns" => Backfill::Patterns,
            "timing" => Backfill::Timing,
            "all" => Backfill::All,
            _ => return Err(unknown(&kind)),
        };
        AnalyticsCommand::Backfill(kind, db)
    };
    Ok(Command::Analytics(command))
}
fn dev(c: &mut Cursor) -> Result<Command, String> {
    if let Some(h) = c.help(Topic::Dev)? {
        return Ok(h);
    }
    match c.word("developer command")?.as_str() {
        "media-check" => {
            if let Some(h) = c.help(Topic::MediaCheck)? {
                return Ok(h);
            }
            let dir = c.path("fixture directory")?;
            let expected = if c.peek() == Some("--expect-ffmpeg") {
                c.word("option")?;
                Some(c.path("--expect-ffmpeg")?)
            } else {
                None
            };
            c.end()?;
            Ok(Command::MediaCheck(dir, expected))
        }
        "scenario" => {
            if let Some(h) = c.help(Topic::Scenario)? {
                return Ok(h);
            }
            let workspace = c.positional_path()?;
            let cycles: usize = c.number("cycles")?;
            let idle: u64 = c.number("idle seconds")?;
            c.end()?;
            if cycles > 50 || !(5..=60).contains(&idle) {
                return Err("scenario: cycles 0..50, idle 5..60 seconds".into());
            }
            let request = crate::ui::runtime::ScenarioRequest {
                workspace,
                cycles,
                idle,
            };
            Ok(Command::Launch(LaunchRequest::Library(LibraryRequest {
                scenario: Some(request),
                ..Default::default()
            })))
        }
        "scale" => {
            if let Some(h) = c.help(Topic::Scale)? {
                return Ok(h);
            }
            let count: usize = c.number("count")?;
            let db = c.positional_path()?;
            c.end()?;
            if !matches!(count, 1000 | 10000 | 50000) {
                return Err("scale count must be 1000, 10000 or 50000".into());
            }
            Ok(Command::Scale(count, db))
        }
        "lab" => {
            if let Some(h) = c.help(Topic::Lab)? {
                return Ok(h);
            }
            session(c, Scope::Lab)
        }
        "capture" => {
            if let Some(h) = c.help(Topic::Capture)? {
                return Ok(h);
            }
            let (scope, topic) = match c.word("capture kind")?.as_str() {
                "renderer" => (Scope::Renderer, Topic::Renderer),
                "gameplay" => (Scope::Gameplay, Topic::Gameplay),
                "audio" => (Scope::Audio, Topic::Audio),
                s => return Err(unknown(s)),
            };
            if let Some(h) = c.help(topic)? {
                return Ok(h);
            }
            session(c, scope)
        }
        s => Err(unknown(s)),
    }
}
pub(crate) fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Command, String> {
    let mut c = Cursor::new(args);
    if let Some(h) = c.help(Topic::Root)? {
        return Ok(h);
    }
    match c.peek() {
        Some("--version" | "-V") => {
            c.args.pop_front();
            c.end()?;
            Ok(Command::Version)
        }
        Some("play") => {
            c.args.pop_front();
            if let Some(h) = c.help(Topic::Play)? {
                return Ok(h);
            }
            session(&mut c, Scope::Play)
        }
        Some("charts") => {
            c.args.pop_front();
            if let Some(h) = c.help(Topic::Charts)? {
                return Ok(h);
            }
            let path = c.positional_path()?;
            c.end()?;
            Ok(Command::Charts(path))
        }
        Some("analytics") => {
            c.args.pop_front();
            analytics(&mut c)
        }
        Some("dev") => {
            c.args.pop_front();
            dev(&mut c)
        }
        _ => library(&mut c),
    }
}

// Consume only a leading global option, never scan command arguments or paths.
pub(crate) fn color_mode(
    args: &mut std::iter::Peekable<impl Iterator<Item = OsString>>,
) -> Result<ColorMode, String> {
    if args.peek().and_then(|a| a.to_str()) != Some("--color") {
        return Ok(ColorMode::Auto);
    }
    args.next();
    match args.next().as_deref().and_then(|a| a.to_str()) {
        Some("auto") => Ok(ColorMode::Auto),
        Some("always") => Ok(ColorMode::Always),
        Some("never") => Ok(ColorMode::Never),
        _ => Err("--color requires auto, always or never".into()),
    }
}
