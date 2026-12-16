//! Ordered engine operations, independent of the playback frame rate.
use quatrill_core::{
    chart::CompiledChart,
    judgment::{Edge, Engine, Judged, Operation, Score},
};
use std::{fmt::Write, time::Instant};

const HEADER: &str = "quatrill-replay-v1";
const MAX_TIME: i64 = 1_000_000_000_000;
fn number<T: std::str::FromStr>(s: &str) -> Result<T, String> {
    s.parse().map_err(|_| "Invalid replay number".into())
}
fn time(s: &str) -> Result<i64, String> {
    let t: i64 = number(s)?;
    if !(-MAX_TIME..=MAX_TIME).contains(&t) {
        return Err("Replay timestamp out of range".into());
    }
    Ok(t)
}
fn edge(t: &str, l: &str, d: &str) -> Result<Edge, String> {
    let lane = number(l)?;
    if lane >= 4 {
        return Err("Invalid replay lane".into());
    }
    let down = match d {
        "0" => false,
        "1" => true,
        _ => return Err("Invalid replay edge".into()),
    };
    Ok(Edge {
        source_us: time(t)?,
        lane,
        down,
    })
}
pub fn encode(ops: &[Operation]) -> String {
    let mut out = format!("{HEADER}\n");
    for op in ops {
        match *op {
            Operation::Advance(t) => writeln!(out, "A\t{t}"),
            Operation::Clear(t) => writeln!(out, "C\t{t}"),
            Operation::Input(e) => {
                writeln!(out, "I\t{}\t{}\t{}", e.source_us, e.lane, u8::from(e.down))
            }
        }
        .expect("writing to String");
    }
    out
}
fn decode(text: &str) -> Result<Vec<Operation>, String> {
    let mut lines = text.lines();
    if lines.next() != Some(HEADER) {
        return Err("Unsupported replay format".into());
    }
    lines
        .map(|line| {
            let mut fields = line.split('\t');
            let op = match (fields.next(), fields.next(), fields.next(), fields.next()) {
                (Some("A"), Some(t), None, None) => Operation::Advance(time(t)?),
                (Some("C"), Some(t), None, None) => Operation::Clear(time(t)?),
                (Some("I"), Some(t), Some(l), Some(d)) => Operation::Input(edge(t, l, d)?),
                _ => return Err("Invalid replay operation".into()),
            };
            if fields.next().is_some() {
                return Err("Invalid replay operation".into());
            }
            Ok(op)
        })
        .collect()
}
pub fn judgments(chart: &CompiledChart, engine: &Engine) -> String {
    let mut out = String::from("note\trow\tlane\tjudgment\treal_us\toffset_real_us\n");
    for e in &engine.events {
        let n = &chart.notes()[e.note];
        writeln!(
            out,
            "{}\t{}\t{}\t{:?}\t{}\t{}",
            e.note,
            n.row,
            n.lane,
            e.kind,
            e.at_us,
            e.offset_us.map(|v| v.to_string()).unwrap_or_default()
        )
        .expect("writing to String");
    }
    out
}
pub fn inputs(engine: &Engine) -> String {
    let mut out = String::from("source_us\tlane\tdown\n");
    for e in &engine.edges {
        writeln!(out, "{}\t{}\t{}", e.source_us, e.lane, u8::from(e.down))
            .expect("writing to String");
    }
    out
}
pub fn clears(engine: &Engine) -> String {
    engine.clears.iter().map(|t| format!("{t}\n")).collect()
}
fn diagnostics() -> bool {
    std::env::var_os("QUATRILL_REPLAY_DIAGNOSTICS").as_deref() == Some(std::ffi::OsStr::new("1"))
}
/// Legacy rows lack the relative ordering of clears/inputs and frame advances.
/// Try stable timestamp ordering; never claim a match unless the original judgments and summary agree.
fn legacy(
    chart: &CompiledChart,
    rate: f64,
    inputs: &str,
    clears: &str,
) -> Result<Vec<Operation>, String> {
    let mut lines = inputs.lines();
    if lines.next() != Some("source_us\tlane\tdown") {
        return Err("Invalid legacy input header".into());
    }
    let mut ops = Vec::new();
    for line in lines {
        let p: Vec<_> = line.split('\t').collect();
        match p.as_slice() {
            [t, l, d] => ops.push(Operation::Input(edge(t, l, d)?)),
            _ => return Err("Invalid legacy input".into()),
        }
    }
    for line in clears.lines() {
        ops.push(Operation::Clear(time(line)?));
    }
    ops.sort_by_key(|op| op.source_us());
    let last = chart
        .notes()
        .iter()
        .map(|n| n.hit_us.max(n.end_us.unwrap_or(n.hit_us)))
        .max()
        .unwrap_or(0);
    let end = last
        .saturating_add((rate * 500_000.0).ceil() as i64)
        .max(ops.last().map(|o| o.source_us()).unwrap_or(0));
    ops.push(Operation::Advance(end));
    // Provide passive timeout/mine/hold feedback during legacy playback too.
    // Stay strictly before the next input in real microseconds (rate <= 2).
    let first = chart.notes().first().map(|n| n.hit_us).unwrap_or(0).min(0);
    let mut tick = first.saturating_sub(2_000_000).min(ops[0].source_us());
    let step = (rate * 16_000.0).round() as i64;
    let mut expanded = Vec::new();
    for op in ops {
        while tick < op.source_us().saturating_sub(2) {
            if expanded.len() >= 1_000_000 {
                return Err("Legacy replay too long".into());
            }
            expanded.push(Operation::Advance(tick));
            tick = tick.saturating_add(step);
        }
        tick = tick.max(op.source_us().saturating_add(1));
        expanded.push(op);
    }
    Ok(expanded)
}
#[derive(Debug)]
pub struct Record {
    pub id: i64,
    pub rate: f64,
    pub offset_ms: f64,
    pub engine_version: String,
    pub journal: Option<String>,
    pub inputs: String,
    pub clears: String,
    pub judgments: String,
    pub accuracy: f64,
    pub points: f64,
    pub combo: i64,
    pub late_edges: i64,
}
pub struct Playback {
    pub id: i64,
    pub legacy: bool,
    pub rate: f64,
    pub offset_ms: f64,
    ops: Vec<Operation>,
    cursor: usize,
    watermark: i64,
    expected: Vec<Judged>,
    score: Score,
    late_edges: u64,
}
impl Record {
    pub fn prepare(self, chart: &CompiledChart) -> Result<Playback, String> {
        if self.engine_version != crate::scores::ENGINE_VERSION {
            return Err("Replay uses a different judgment engine".into());
        }
        if !self.rate.is_finite()
            || !(0.5..=2.0).contains(&self.rate)
            || !crate::timing::valid_recorded_offset(self.offset_ms, self.rate)
        {
            return Err("Invalid replay rate or offset".into());
        }
        let started = Instant::now();
        let is_legacy = self.journal.is_none();
        let ops = if let Some(s) = &self.journal {
            decode(s)?
        } else {
            legacy(chart, self.rate, &self.inputs, &self.clears)?
        };
        let mut e = Engine::new(chart, self.rate);
        for &op in &ops {
            op.apply(&mut e);
        }
        if !e.finished()
            || judgments(chart, &e) != self.judgments
            || e.score.final_accuracy().to_bits() != self.accuracy.to_bits()
            || e.score.points.to_bits() != self.points.to_bits()
            || e.score.max_combo as i64 != self.combo
            || (!is_legacy && e.late_edges as i64 != self.late_edges)
        {
            return Err(if is_legacy {
                "Legacy replay cannot reproduce the original judgments; score preserved"
            } else {
                "Replay verification failed; score preserved"
            }
            .into());
        }
        // New journals must also reproduce accepted input/clear histories. Legacy
        // reconstruction cannot promise dispatch-order identity, so retain its old contract.
        if !is_legacy && (inputs(&e) != self.inputs || clears(&e) != self.clears) {
            return Err("Replay input/clear history mismatch; score preserved".into());
        }
        if diagnostics() {
            eprintln!(
                "Replay preflight: id={} legacy={} ops={} journal_bytes={} elapsed_ms={:.3}",
                self.id,
                is_legacy,
                ops.len(),
                self.journal.as_ref().map_or(0, String::len),
                started.elapsed().as_secs_f64() * 1000.0
            );
        }
        Ok(Playback {
            id: self.id,
            legacy: is_legacy,
            rate: self.rate,
            offset_ms: self.offset_ms,
            ops,
            cursor: 0,
            watermark: i64::MIN,
            expected: e.events,
            score: e.score,
            late_edges: e.late_edges,
        })
    }
}
impl Playback {
    pub fn reset(&mut self) {
        self.cursor = 0;
        self.watermark = i64::MIN;
    }
    pub fn advance(&mut self, e: &mut Engine, target: i64) {
        // Keep dispatch order, including late operations and equal-time clears.
        // Never insert extra frame-driven Engine::advance calls.
        while let Some(&op) = self.ops.get(self.cursor) {
            let due = self.watermark.max(op.source_us());
            if due > target {
                break;
            }
            op.apply(e);
            self.watermark = due;
            self.cursor += 1;
        }
    }
    pub fn done(&self) -> bool {
        self.cursor == self.ops.len()
    }
    pub fn report_completion(&self, e: &Engine) {
        if diagnostics() {
            eprintln!(
                "Replay completion: id={} legacy={} consumed={}/{} verified={} judgments={} late_edges={}",
                self.id,
                self.legacy,
                self.cursor,
                self.ops.len(),
                self.verified(e),
                e.events.len(),
                e.late_edges
            );
        }
    }
    pub fn verified(&self, e: &Engine) -> bool {
        self.done()
            && e.finished()
            && e.events == self.expected
            && e.score == self.score
            && e.late_edges == self.late_edges
    }
}

#[cfg(test)]
mod tests;
