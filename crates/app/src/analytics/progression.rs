//! R5-B: reconstruct historical ratings from current-version derived caches.
//! Read once on refresh, not during gameplay or per frame. No new persistent data.
use super::{
    patterns,
    profile::{Period, Range, date_label},
    rating::{self, Rated},
};
use crate::scores::ENGINE_VERSION;
use quatrill_content::difficulty::{CALC_VERSION, SERIALIZATION_VERSION};
use quatrill_core::patterns::{DETECTOR_VERSION, Pattern};
use rusqlite::{Connection, params};
use std::collections::{BTreeMap, VecDeque};

pub const WINDOWS: [usize; 3] = [10, 20, 50];
const DAY: &str = "CAST(julianday(date(s.played_at,'unixepoch','localtime'))-2440587.5 AS INTEGER)";
// Full saved score Accuracy (including special penalties) is intentional here.
// A nonpositive score still contributes to play/accuracy history, but not SSR.
const COMPLETED: &str = "s.engine_version=?4 AND s.rate>0 AND s.total_heads>0 AND s.judged_heads=s.total_heads AND s.grade!='N/A'";
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Clone, Debug)]
struct Input {
    day: i64,
    played_at: i64,
    id: i64,
    title: String,
    rate: f64,
    accuracy: f64,
    msd: Option<f64>,
    rated: Option<Rated>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Average {
    pub value: Option<f64>,
    pub samples: usize,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rolling {
    pub ssr: Average,
    pub accuracy: Average,
    pub msd: Average,
}
#[derive(Clone, Debug)]
pub struct AttemptPoint {
    pub day: i64,
    pub played_at: i64,
    pub id: i64,
    pub ordinal: usize,
    pub title: String,
    pub rate: f64,
    pub ssr: Option<f32>,
    pub accuracy: f64,
    pub msd: Option<f64>,
    pub peak_ssr: Option<f32>,
    // 10/20/50, calculated across the full history before range filtering.
    pub rolling: [Rolling; 3],
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RatingPoint {
    pub day: i64,
    pub values: Option<[f32; 8]>,
    pub peak_ssr: Option<f32>,
}
#[derive(Clone, Debug, Default)]
pub struct Coverage {
    pub completed: usize,
    pub eligible: usize,
    pub rated: usize,
    pub pattern_eligible: usize,
    pub pattern_analyzed: usize,
    pub pattern_rejected: usize,
}
impl Coverage {
    pub fn pattern_pending(&self) -> usize {
        self.pattern_eligible - self.pattern_analyzed - self.pattern_rejected
    }
}
#[derive(Debug)]
pub struct History {
    pub today: i64,
    pub first: i64,
    pub attempts: Vec<AttemptPoint>,
    pub rating: Vec<RatingPoint>,
    pub coverage: Coverage,
    pattern_days: BTreeMap<i64, patterns::Stats>,
}
#[derive(Clone, Debug)]
pub struct PatternPoint {
    pub day: i64,
    pub metrics: patterns::Metrics,
}

// Maintain one PB per rate; only rebuild the affected chart's top two.
// BTreeMap chart order and the shared tie-breaker reproduce rating::select.
#[derive(Default)]
struct ChartPbs<'a> {
    rates: BTreeMap<i64, &'a Rated>,
    top: Vec<&'a Rated>,
}
#[derive(Default)]
struct Pbs<'a> {
    charts: BTreeMap<&'a str, ChartPbs<'a>>,
}
impl<'a> Pbs<'a> {
    fn insert(&mut self, r: &'a Rated) -> bool {
        let chart = self.charts.entry(r.chart_id.as_str()).or_default();
        if chart
            .rates
            .get(&r.rate_key)
            .is_some_and(|b| !rating::better_pb(r, b))
        {
            return false;
        }
        chart.rates.insert(r.rate_key, r);
        let mut top: Vec<_> = chart.rates.values().copied().collect();
        top.sort_by(|a, b| rating::order_by_chart_ssr(a, b));
        top.truncate(2);
        let changed = !chart.top.iter().map(|r| r.id).eq(top.iter().map(|r| r.id));
        chart.top = top;
        changed
    }
    fn rating(&self) -> Option<[f32; 8]> {
        let selected: Vec<_> = self
            .charts
            .values()
            .flat_map(|c| c.top.iter().copied())
            .collect();
        rating::player_selected(&selected)
    }
}
#[derive(Default)]
struct Window {
    queue: VecDeque<Option<f64>>,
    sum: f64,
    count: usize,
}
impl Window {
    fn push(&mut self, v: Option<f64>, size: usize) {
        self.queue.push_back(v);
        if let Some(v) = v {
            self.sum += v;
            self.count += 1;
        }
        if self.queue.len() > size {
            if let Some(Some(v)) = self.queue.pop_front() {
                self.sum -= v;
                self.count -= 1;
            }
        }
    }
    fn average(&self) -> Average {
        Average {
            value: (self.count > 0).then(|| self.sum / self.count as f64),
            samples: self.count,
        }
    }
}
#[derive(Default)]
struct Windows {
    ssr: Window,
    accuracy: Window,
    msd: Window,
}
impl Windows {
    fn push(&mut self, r: &Input, n: usize) -> Rolling {
        // SSR is last N rated scores. Accuracy/MSD are last N completed
        // scores; absent MSD consumes a slot but does not become a zero.
        if let Some(v) = &r.rated {
            self.ssr.push(Some(f64::from(v.values[0])), n);
        }
        self.accuracy.push(Some(r.accuracy), n);
        self.msd.push(r.msd, n);
        Rolling {
            ssr: self.ssr.average(),
            accuracy: self.accuracy.average(),
            msd: self.msd.average(),
        }
    }
}
fn build(rows: &[Input], today: i64) -> History {
    let mut out = History {
        today,
        first: rows.first().map_or(today, |r| r.day),
        attempts: Vec::with_capacity(rows.len()),
        rating: vec![],
        coverage: Coverage::default(),
        pattern_days: BTreeMap::new(),
    };
    let mut pbs = Pbs::default();
    let mut windows: [Windows; 3] = std::array::from_fn(|_| Windows::default());
    let mut peak = None::<f32>;
    let mut values = None;
    let mut dirty = false;
    for (i, r) in rows.iter().enumerate() {
        if let Some(v) = &r.rated {
            dirty |= pbs.insert(v);
            peak = Some(peak.map_or(v.values[0], |p| p.max(v.values[0])));
            out.coverage.rated += 1;
        }
        out.coverage.completed += 1;
        if r.accuracy > 0.0 && r.accuracy <= 100.0 {
            out.coverage.eligible += 1;
        }
        let rolling = std::array::from_fn(|k| windows[k].push(r, WINDOWS[k]));
        out.attempts.push(AttemptPoint {
            day: r.day,
            played_at: r.played_at,
            id: r.id,
            ordinal: i + 1,
            title: r.title.clone(),
            rate: r.rate,
            ssr: r.rated.as_ref().map(|v| v.values[0]),
            accuracy: r.accuracy,
            msd: r.msd,
            peak_ssr: peak,
            rolling,
        });
        // End-of-local-day snapshot. Non-PB attempts do not redo the solve.
        if rows.get(i + 1).is_none_or(|next| next.day != r.day) {
            if dirty {
                values = pbs.rating();
                dirty = false;
            }
            out.rating.push(RatingPoint {
                day: r.day,
                values,
                peak_ssr: peak,
            });
        }
    }
    out
}
impl History {
    pub fn first_day(&self, range: Range) -> i64 {
        if range == Range::All {
            self.first
        } else {
            range.first(self.today)
        }
    }
    pub fn as_of(&self, day: i64) -> Option<RatingPoint> {
        let i = self.rating.partition_point(|p| p.day <= day);
        i.checked_sub(1).map(|i| self.rating[i])
    }
    pub fn attempts_in(&self, range: Range) -> &[AttemptPoint] {
        let first = self.first_day(range);
        let i = self.attempts.partition_point(|p| p.day < first);
        &self.attempts[i..]
    }
    /// Sparse end-of-day points, with carried-forward start/end boundaries.
    /// No fabricated zero before the first valid score. Draw as step lines.
    pub fn rating_in(&self, range: Range) -> Vec<RatingPoint> {
        let first = self.first_day(range);
        let mut points = vec![];
        if let Some(p) = self.as_of(first - 1) {
            points.push(RatingPoint { day: first, ..p });
        }
        for p in self
            .rating
            .iter()
            .filter(|p| p.day >= first && p.day <= self.today)
        {
            if points.last().is_some_and(|v| v.day == p.day) {
                points.pop();
            }
            points.push(*p);
        }
        if let Some(p) = points.last().copied() {
            if p.day < self.today {
                points.push(RatingPoint {
                    day: self.today,
                    ..p
                });
            }
        }
        points
    }
    /// Previous snapshot is inclusive through the end of today-N local days.
    pub fn change(&self, days: i64) -> Option<[f32; 8]> {
        if days <= 0 {
            return None;
        }
        let a = self.as_of(self.today)?.values?;
        let b = self.as_of(self.today.checked_sub(days)?)?.values?;
        Some(std::array::from_fn(|i| a[i] - b[i]))
    }
    pub fn peak_rating(&self) -> Option<f32> {
        self.rating
            .iter()
            .filter_map(|p| p.values.map(|v| v[0]))
            .reduce(f32::max)
    }
    /// Fixed speed bucket or all speeds. Return only sampled periods; UI
    /// must break lines across absent periods. Partial periods are clipped
    /// to the selected date range. Aggregate sufficient statistics, not ratios.
    pub fn pattern_series(
        &self,
        range: Range,
        period: Period,
        pattern: Pattern,
        bucket: Option<u32>,
    ) -> Vec<PatternPoint> {
        if bucket.is_some_and(|b| b > patterns::MAX_BUCKET) {
            return vec![];
        }
        let index = Pattern::ALL
            .iter()
            .position(|p| *p == pattern)
            .expect("known Pattern");
        let mut grouped = BTreeMap::<i64, patterns::Metrics>::new();
        for (&day, stats) in self.pattern_days.range(self.first_day(range)..=self.today) {
            let p = &stats.patterns[index];
            let m = match bucket {
                None => Some(&p.total),
                Some(k) => p
                    .buckets
                    .iter()
                    .find(|b| b.lower_rps == k)
                    .map(|b| &b.metrics),
            };
            if let Some(m) = m.filter(|m| m.heads.notes() > 0) {
                grouped.entry(period.start(day)).or_default().merge(m);
            }
        }
        grouped
            .into_iter()
            .map(|(day, metrics)| PatternPoint { day, metrics })
            .collect()
    }
}

pub(crate) fn query(conn: &Connection) -> Result<History, String> {
    // A single read transaction pins both cache views while the serial
    // analytics worker may be committing other scores in WAL mode.
    let tx = conn.unchecked_transaction().map_err(err)?;
    let today: i64 = tx
        .query_row(
            "SELECT CAST(julianday(date('now','localtime'))-2440587.5 AS INTEGER)",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    let rows = {
        let sql = format!(
            "SELECT s.id,s.chart_id,s.rate_key,s.rate,s.accuracy,s.max_combo,s.title,s.artist,s.msd,s.played_at,{DAY},r.overall,r.stream,r.jumpstream,r.handstream,r.stamina,r.jackspeed,r.chordjack,r.technical FROM scores s LEFT JOIN score_ratings r ON {} AND ({}) WHERE {COMPLETED} AND {DAY}<=?5 ORDER BY {DAY},s.played_at,s.id",
            rating::MATCH,
            rating::ELIGIBLE
        );
        let mut q = tx.prepare(&sql).map_err(err)?;
        let mut cursor = q
            .query(params![
                CALC_VERSION,
                SERIALIZATION_VERSION,
                rating::RATING_VERSION,
                ENGINE_VERSION,
                today
            ])
            .map_err(err)?;
        let mut rows = vec![];
        while let Some(r) = cursor.next().map_err(err)? {
            let id = r.get(0).map_err(err)?;
            let accuracy: f64 = r.get(4).map_err(err)?;
            if !accuracy.is_finite() {
                return Err(format!("Non-finite accuracy for score {id}"));
            }
            let msd = r
                .get::<_, Option<f64>>(8)
                .map_err(err)?
                .filter(|v| v.is_finite() && *v >= 0.0);
            let rated = if r.get::<_, Option<f64>>(11).map_err(err)?.is_some() {
                let mut values = [0.0; 8];
                for (k, v) in values.iter_mut().enumerate() {
                    *v = r.get::<_, f64>(11 + k).map_err(err)? as f32;
                }
                if rating::valid(&values) {
                    Some(Rated {
                        id,
                        chart_id: r.get(1).map_err(err)?,
                        rate_key: r.get(2).map_err(err)?,
                        rate: r.get(3).map_err(err)?,
                        accuracy,
                        combo: r.get(5).map_err(err)?,
                        title: r.get(6).map_err(err)?,
                        artist: r.get(7).map_err(err)?,
                        msd,
                        values,
                    })
                } else {
                    None
                }
            } else {
                None
            };
            rows.push(Input {
                day: r.get(10).map_err(err)?,
                played_at: r.get(9).map_err(err)?,
                id,
                title: r.get(6).map_err(err)?,
                rate: r.get(3).map_err(err)?,
                accuracy,
                msd,
                rated,
            });
        }
        rows
    };
    let mut out = build(&rows, today);
    {
        let sql = format!(
            "SELECT {DAY},p.payload,p.rejection FROM scores s LEFT JOIN score_patterns p ON {} WHERE {} AND {DAY}<=?4 ORDER BY {DAY},s.played_at,s.id",
            patterns::MATCH,
            super::attempt::ELIGIBLE
        );
        let mut q = tx.prepare(&sql).map_err(err)?;
        let mut cursor = q
            .query(params![
                DETECTOR_VERSION,
                patterns::METRICS_VERSION,
                ENGINE_VERSION,
                today
            ])
            .map_err(err)?;
        while let Some(r) = cursor.next().map_err(err)? {
            let day = r.get(0).map_err(err)?;
            out.first = out.first.min(day);
            out.coverage.pattern_eligible += 1;
            let payload: Option<String> = r.get(1).map_err(err)?;
            let rejection: Option<String> = r.get(2).map_err(err)?;
            if let Some(raw) = payload {
                let stats: patterns::Stats = toml::from_str(&raw).map_err(err)?;
                out.pattern_days.entry(day).or_default().merge(&stats);
                out.coverage.pattern_analyzed += 1;
            } else if rejection.is_some() {
                out.coverage.pattern_rejected += 1;
            }
        }
    }
    tx.commit().map_err(err)?;
    Ok(out)
}

fn fmt(v: Option<f64>) -> String {
    super::optional_decimal(v, 6)
}
fn rating_fields(v: Option<[f32; 8]>) -> String {
    (0..8)
        .map(|i| fmt(v.map(|v| f64::from(v[i]))))
        .collect::<Vec<_>>()
        .join("\t")
}
/// Headless diagnostics, no backfill and no UI/SDL startup.
pub fn cli() -> Result<(), String> {
    let store = crate::scores::Store::open(&crate::scores::path()?)?;
    let h = store.progression()?;
    let c = &h.coverage;
    println!(
        "completed\tssr_eligible\trated\tpattern_eligible\tpattern_analyzed\tpattern_rejected\tpattern_pending\n{}\t{}\t{}\t{}\t{}\t{}\t{}",
        c.completed,
        c.eligible,
        c.rated,
        c.pattern_eligible,
        c.pattern_analyzed,
        c.pattern_rejected,
        c.pattern_pending()
    );
    println!(
        "date\tplayer\tstream\tjumpstream\thandstream\tstamina\tjackspeed\tchordjack\ttechnical\tpeak_ssr"
    );
    for p in h.rating_in(Range::All) {
        println!(
            "{}\t{}\t{}",
            date_label(p.day),
            rating_fields(p.values),
            fmt(p.peak_ssr.map(f64::from))
        );
    }
    println!(
        "snapshot\tplayer\tstream\tjumpstream\thandstream\tstamina\tjackspeed\tchordjack\ttechnical"
    );
    println!(
        "current\t{}",
        rating_fields(h.as_of(h.today).and_then(|p| p.values))
    );
    println!(
        "skills_reference\t{}",
        rating_fields(store.ratings(Range::All)?.player)
    );
    for days in [7, 30, 90] {
        println!(
            "previous_{days}d\t{}",
            rating_fields(h.as_of(h.today - days).and_then(|p| p.values))
        );
        println!("change_{days}d\t{}", rating_fields(h.change(days)));
    }
    println!("range\tcompleted\trated");
    for range in Range::ALL {
        let a = h.attempts_in(range);
        println!(
            "{}\t{}\t{}",
            range.label(),
            a.len(),
            a.iter().filter(|a| a.ssr.is_some()).count()
        );
    }
    println!("peak_rating\n{}", fmt(h.peak_rating().map(f64::from)));
    println!(
        "date\tplayed_at\tscore_id\tordinal\tssr\taccuracy\tmsd\tpeak_ssr\twindow\trolling_ssr\tssr_samples\trolling_accuracy\taccuracy_samples\trolling_msd\tmsd_samples"
    );
    for a in &h.attempts {
        for (i, w) in a.rolling.iter().enumerate() {
            println!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                date_label(a.day),
                a.played_at,
                a.id,
                a.ordinal,
                fmt(a.ssr.map(f64::from)),
                fmt(Some(a.accuracy)),
                fmt(a.msd),
                fmt(a.peak_ssr.map(f64::from)),
                WINDOWS[i],
                fmt(w.ssr.value),
                w.ssr.samples,
                fmt(w.accuracy.value),
                w.accuracy.samples,
                fmt(w.msd.value),
                w.msd.samples
            );
        }
    }
    println!("date\tpattern\tbucket_rps\tnotes\taccuracy\tmiss_pct\tdeviation_ms");
    for pattern in Pattern::ALL {
        for bucket in std::iter::once(None).chain((0..=patterns::MAX_BUCKET).map(Some)) {
            for p in h.pattern_series(Range::All, Period::Daily, pattern, bucket) {
                let m = p.metrics;
                println!(
                    "{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    date_label(p.day),
                    pattern.name(),
                    bucket
                        .map(|k| k.to_string())
                        .unwrap_or_else(|| "All".into()),
                    m.heads.notes(),
                    fmt(m.heads.accuracy()),
                    fmt(m.heads.miss_pct()),
                    fmt(m.heads.deviation_ms())
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn input(
        id: i64,
        day: i64,
        chart: &str,
        rate_key: i64,
        accuracy: f64,
        combo: i64,
        ssr: Option<f32>,
        msd: Option<f64>,
    ) -> Input {
        Input {
            day,
            played_at: day * 86400 + id,
            id,
            title: chart.into(),
            rate: rate_key as f64 / 1000.0,
            accuracy,
            msd,
            rated: ssr.map(|v| Rated {
                id,
                chart_id: chart.into(),
                rate_key,
                rate: rate_key as f64 / 1000.0,
                accuracy,
                combo,
                title: chart.into(),
                artist: String::new(),
                msd,
                values: std::array::from_fn(|i| v + i as f32 / 10.0),
            }),
        }
    }
    #[test]
    fn historical_pb_matches_full_reference_on_every_day() {
        // Includes a high-SSR score replaced by a higher-accuracy lower-SSR PB,
        // three rates per chart, ties resolved by combo then ID, and no rating.
        let rows = vec![
            input(1, 1, "a", 1000, 90., 20, Some(9.), Some(8.)),
            input(2, 1, "a", 1100, 95., 20, Some(10.), Some(9.)),
            input(3, 2, "a", 1200, 95., 20, Some(11.), None),
            input(4, 3, "a", 1200, 96., 20, Some(8.), None),
            input(5, 4, "b", 1000, 98., 20, Some(7.), None),
            input(6, 5, "a", 1000, 90., 20, Some(15.), None),
            input(7, 6, "a", 1000, 90., 30, Some(12.), None),
            input(8, 8, "b", 1000, 97., 20, None, None),
        ];
        let h = build(&rows, 12);
        for p in &h.rating {
            let prefix: Vec<_> = rows
                .iter()
                .filter(|r| r.day <= p.day)
                .filter_map(|r| r.rated.clone())
                .collect();
            assert_eq!(p.values, rating::player(&prefix));
        }
        assert_eq!(h.as_of(0), None);
        assert_eq!(h.as_of(12), h.as_of(8));
        assert_eq!(h.attempts.last().unwrap().peak_ssr, Some(15.));
        assert_eq!(h.rating_in(Range::Days7).first().unwrap().day, 6);
        assert_eq!(h.rating_in(Range::Days7).last().unwrap().day, 12);
        assert_eq!(
            h.change(7).unwrap()[0],
            h.as_of(12).unwrap().values.unwrap()[0] - h.as_of(5).unwrap().values.unwrap()[0]
        );
        assert!(h.change(30).is_none());
    }
    #[test]
    fn rolling_windows_keep_pre_range_and_skip_missing_values() {
        let rows: Vec<_> = (1..=60)
            .map(|i| {
                input(
                    i,
                    i,
                    "a",
                    1000,
                    i as f64,
                    10,
                    (i % 2 == 0).then_some(i as f32),
                    (i % 3 == 0).then_some(i as f64),
                )
            })
            .collect();
        let h = build(&rows, 60);
        let a = h.attempts_in(Range::Days7);
        assert_eq!(a.len(), 7);
        for (i, w) in a.last().unwrap().rolling.iter().enumerate() {
            let n = WINDOWS[i];
            let last = &rows[60 - n..];
            let ssr: Vec<_> = rows
                .iter()
                .rev()
                .filter_map(|r| r.rated.as_ref().map(|v| f64::from(v.values[0])))
                .take(n)
                .collect();
            let msd: Vec<_> = last.iter().filter_map(|r| r.msd).collect();
            assert_eq!(w.ssr.samples, ssr.len());
            assert_eq!(
                w.ssr.value,
                Some(ssr.iter().sum::<f64>() / ssr.len() as f64)
            );
            assert_eq!(w.accuracy.samples, n);
            assert_eq!(
                w.accuracy.value,
                Some(last.iter().map(|r| r.accuracy).sum::<f64>() / n as f64)
            );
            assert_eq!(w.msd.samples, msd.len());
            assert_eq!(
                w.msd.value,
                Some(msd.iter().sum::<f64>() / msd.len() as f64)
            );
        }
        assert_eq!(h.attempts[0].rolling[0].ssr.value, None);
        assert_eq!(h.attempts[0].rolling[0].msd.value, None);
    }
    #[test]
    fn empty_history_and_range_carry() {
        let h = build(&[], 100);
        assert!(h.rating_in(Range::All).is_empty());
        assert!(h.peak_rating().is_none());
        assert!(h.change(7).is_none());
        let rows = [input(1, 1, "a", 1000, 95., 100, Some(6.), None)];
        let h = build(&rows, 100);
        let week = h.rating_in(Range::Days7);
        assert_eq!(week.len(), 2);
        assert_eq!(week[0].day, 94);
        assert_eq!(week[1].day, 100);
        assert_eq!(week[0].values, week[1].values);
        assert!(h.attempts_in(Range::Days7).is_empty());
        assert_eq!(h.change(7), Some([0.; 8]));
    }
    #[test]
    fn versioned_sql_and_pattern_weighted_periods() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE scores(id INTEGER PRIMARY KEY,chart_id TEXT,rate_key INTEGER,rate REAL,accuracy REAL,max_combo INTEGER,title TEXT,artist TEXT,msd REAL,played_at INTEGER,engine_version TEXT,total_heads INTEGER,judged_heads INTEGER,grade TEXT);").unwrap();
        c.execute_batch(rating::SCHEMA).unwrap();
        c.execute_batch(patterns::SCHEMA).unwrap();
        let today: i64 = c
            .query_row(
                "SELECT CAST(julianday(date('now','localtime'))-2440587.5 AS INTEGER)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        // Use local noon to avoid a UTC date crossing at the test's timezone.
        for (id, day, acc, engine, heads) in [
            (1, -8, 95., ENGINE_VERSION, 10),
            (2, -1, 96., ENGINE_VERSION, 10),
            (3, 0, 97., ENGINE_VERSION, 10),
            (4, 0, -5., ENGINE_VERSION, 10),
            (5, 0, 99., "old", 10),
            (6, 0, 99., ENGINE_VERSION, 9),
            (7, 3, 99., ENGINE_VERSION, 10),
        ] {
            c.execute("INSERT INTO scores VALUES(?1,'a',1000,1.0,?2,10,'Title','Artist',8.0,CAST(strftime('%s',date('now','localtime',printf('%+d days',?3))||' 12:00:00','utc') AS INTEGER),?4,10,?5,'A')",params![id,acc,day,engine,heads]).unwrap();
        }
        for (id, version) in [
            (1, rating::RATING_VERSION),
            (2, rating::RATING_VERSION),
            (3, 0),
            (4, rating::RATING_VERSION),
        ] {
            c.execute("INSERT INTO score_ratings SELECT id,chart_id,rate,accuracy,engine_version,?1,?2,?3,played_at,8,7,7,7,7,7,7,7 FROM scores WHERE id=?4",params![CALC_VERSION,SERIALIZATION_VERSION,version,id]).unwrap();
        }
        // Real serialized cache shape, with different sample counts and a stale version.
        for (id, notes, points, version) in [
            (1, 4, 8., patterns::METRICS_VERSION),
            (2, 10, 10., patterns::METRICS_VERSION),
            (3, 20, 40., 0),
        ] {
            let mut s = patterns::Stats::default();
            let p = &mut s.patterns[0];
            p.total.heads.counts[0] = notes;
            p.total.heads.points = points;
            // Deserialize an actual Bucket without importing its private module.
            let bucket=toml::from_str(&format!("lower_rps = 5\n[metrics]\ncounts = [{notes},0,0,0,0,0]\npoints = {points:.1}\noffset_sum_ms = 0.0\noffset_sq_ms = 0.0\nrps_sum = 0.0\nnps_sum = 0.0\n")).unwrap();
            p.buckets.push(bucket);
            let payload = toml::to_string(&s).unwrap();
            c.execute("INSERT INTO score_patterns SELECT id,chart_id,rate,played_at,engine_version,accuracy,total_heads,?1,?2,?3,NULL FROM scores WHERE id=?4",params![DETECTOR_VERSION,version,payload,id]).unwrap();
        }
        let h = query(&c).unwrap();
        assert_eq!(h.today, today);
        assert_eq!(
            (h.coverage.completed, h.coverage.eligible, h.coverage.rated),
            (4, 3, 2)
        );
        assert_eq!(
            (
                h.coverage.pattern_eligible,
                h.coverage.pattern_analyzed,
                h.coverage.pattern_pending()
            ),
            (4, 2, 2)
        );
        assert_eq!(
            h.as_of(today).unwrap().values,
            rating::query(&c, Range::All).unwrap().player
        );
        let all = h.pattern_series(Range::All, Period::Daily, Pattern::ALL[0], Some(5));
        assert_eq!(all.len(), 2);
        let week = h.pattern_series(Range::Days7, Period::Weekly, Pattern::ALL[0], Some(5));
        assert_eq!(week.len(), 1);
        assert_eq!(week[0].metrics.heads.notes(), 10);
        assert_eq!(week[0].metrics.heads.accuracy(), Some(50.));
        let mut total = patterns::Metrics::default();
        for p in all {
            total.merge(&p.metrics);
        }
        assert_eq!(total.heads.notes(), 14);
        assert_eq!(total.heads.accuracy(), Some(100. * 18. / 28.));
        assert!(
            h.pattern_series(Range::All, Period::Daily, Pattern::ALL[0], Some(6))
                .is_empty()
        );
    }
}
