//! Read-only local-calendar analytics. No replay payloads or schema changes.
use quatrill_content::library::ChartEntry;
use rusqlite::{Connection, params};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Range {
    Days7,
    #[default]
    Days30,
    Days90,
    All,
}
impl Range {
    pub const ALL: [Self; 4] = [Self::Days7, Self::Days30, Self::Days90, Self::All];
    pub fn label(self) -> &'static str {
        match self {
            Self::Days7 => "7D",
            Self::Days30 => "30D",
            Self::Days90 => "90D",
            Self::All => "All",
        }
    }
    pub fn first(self, today: i64) -> i64 {
        match self {
            Self::Days7 => today - 6,
            Self::Days30 => today - 29,
            Self::Days90 => today - 89,
            Self::All => i64::MIN,
        }
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Totals {
    pub recorded: u64,
    pub estimated: u64,
    pub unknown: u64,
    pub paused: u64,
    pub heads: u64,
    pub combo: u64,
    // Completed, Retried, Abandoned, Interrupted, In progress, Legacy completed
    pub outcomes: [u64; 6],
}
impl Totals {
    pub fn attempts(&self) -> u64 {
        self.outcomes.iter().copied().sum()
    }
    pub fn completed(&self) -> u64 {
        self.outcomes[0] + self.outcomes[5]
    }
    pub fn time(&self) -> u64 {
        self.recorded.saturating_add(self.estimated)
    }
    pub fn merge(&mut self, b: &Self) {
        self.recorded = self.recorded.saturating_add(b.recorded);
        self.estimated = self.estimated.saturating_add(b.estimated);
        self.unknown += b.unknown;
        self.paused = self.paused.saturating_add(b.paused);
        self.heads = self.heads.saturating_add(b.heads);
        self.combo = self.combo.max(b.combo);
        for (a, b) in self.outcomes.iter_mut().zip(b.outcomes) {
            *a += b;
        }
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Count {
    pub completed: u64,
    pub unfinished: u64,
}
impl Count {
    pub fn total(self) -> u64 {
        self.completed + self.unfinished
    }
    fn add(&mut self, done: bool) {
        if done {
            self.completed += 1;
        } else {
            self.unfinished += 1;
        }
    }
}
#[derive(Debug)]
pub struct Profile {
    pub today: i64,
    pub first: i64,
    pub total: Totals,
    pub days: BTreeMap<i64, Totals>,
    pub charts: usize,
    pub packs: Vec<(String, u64)>,
    pub difficulty: [Count; 10],
    pub rates: [Count; 7],
    pub longest_streak: usize,
    pub current_streak: usize,
}
pub const DIFFICULTY_LABELS: [&str; 10] = [
    "<4", "4–5", "5–6", "6–7", "7–8", "8–9", "9–10", "10–12", "12+", "Unknown",
];
pub const RATE_LABELS: [&str; 7] = ["≤0.8×", "0.9×", "1.0×", "1.1×", "1.2×", "≥1.3×", "Unknown"];
fn difficulty(v: Option<f64>) -> usize {
    match v.filter(|v| v.is_finite() && *v >= 0.0) {
        Some(v) if v < 4.0 => 0,
        Some(v) if v < 10.0 => v.floor() as usize - 3,
        Some(v) if v < 12.0 => 7,
        Some(_) => 8,
        None => 9,
    }
}
fn rate_bucket(v: f64) -> usize {
    if !v.is_finite() || v <= 0.0 {
        6
    } else {
        match (v * 10.0).round() as i64 {
            ..=8 => 0,
            9 => 1,
            10 => 2,
            11 => 3,
            12 => 4,
            _ => 5,
        }
    }
}
/// Both branches assign the same attempt to exactly one day, even when a
/// score is linked across midnight. Fallback scores use their completion date.
const QUERY: &str = r#"
WITH entries AS (
 SELECT p.chart_id,p.started_at_ms AS ts,p.rate,p.outcome,p.active_play_ms,p.paused_ms,p.judged_heads,p.max_combo,p.msd,p.pack
 FROM play_sessions p WHERE p.score_id IS NOT NULL OR NOT EXISTS(SELECT 1 FROM scores s WHERE s.attempt_key=p.attempt_key)
 UNION ALL
 SELECT s.chart_id,s.played_at*1000,s.rate,'legacy',NULL,NULL,s.judged_heads,s.max_combo,s.msd,NULL
 FROM scores s WHERE NOT EXISTS(SELECT 1 FROM play_sessions p WHERE p.score_id=s.id)
), dated AS (
 SELECT *,CAST(julianday(date(ts/1000.0,'unixepoch','localtime'))-2440587.5 AS INTEGER) AS day FROM entries
)
SELECT chart_id,day,rate,outcome,active_play_ms,paused_ms,judged_heads,max_combo,msd,pack FROM dated
 WHERE day BETWEEN ?1 AND ?2
"#;
fn metadata_index(charts: &[ChartEntry]) -> HashMap<&str, (i64, Option<&str>)> {
    let mut metadata = HashMap::new();
    for c in charts {
        metadata
            .entry(c.chart_id.as_str())
            .and_modify(|entry: &mut (i64, Option<&str>)| {
                if entry.1 != Some(c.pack.as_str()) {
                    entry.1 = None;
                }
                if entry.0 != c.duration_us {
                    entry.0 = 0;
                }
            })
            .or_insert((c.duration_us, Some(c.pack.as_str())));
    }
    metadata
}
pub(crate) fn query(
    conn: &Connection,
    charts: &[ChartEntry],
    range: Range,
) -> Result<Profile, String> {
    let today = conn
        .query_row(
            "SELECT CAST(julianday(date('now','localtime'))-2440587.5 AS INTEGER)",
            [],
            |r| r.get::<_, i64>(0),
        )
        .map_err(|e| e.to_string())?;
    // Modern attempts already store pack and play time. Only legacy rows in
    // the selected range need the fallback catalog index.
    let mut metadata = None;
    query_at(
        conn,
        |id| {
            metadata
                .get_or_insert_with(|| metadata_index(charts))
                .get(id)
                .copied()
        },
        range,
        today,
    )
}
fn query_at<'a>(
    conn: &Connection,
    mut metadata: impl FnMut(&str) -> Option<(i64, Option<&'a str>)>,
    range: Range,
    today: i64,
) -> Result<Profile, String> {
    let first = range.first(today);
    let mut out = Profile {
        today,
        first,
        total: Totals::default(),
        days: BTreeMap::new(),
        charts: 0,
        packs: vec![],
        difficulty: [Count::default(); 10],
        rates: [Count::default(); 7],
        longest_streak: 0,
        current_streak: 0,
    };
    let mut unique = HashSet::new();
    let mut packs = HashMap::<String, u64>::new();
    // Aggregation is order-independent; days are already ordered by BTreeMap.
    let mut stmt = conn.prepare(QUERY).map_err(|e| e.to_string())?;
    let mut rows = stmt
        .query(params![first, today])
        .map_err(|e| e.to_string())?;
    while let Some(r) = rows.next().map_err(|e| e.to_string())? {
        let err = |e: rusqlite::Error| e.to_string();
        let chart: String = r.get(0).map_err(err)?;
        let day: i64 = r.get(1).map_err(err)?;
        let rate: f64 = r.get(2).map_err(err)?;
        let outcome: String = r.get(3).map_err(err)?;
        let mut a = Totals {
            heads: r.get(6).map_err(err)?,
            combo: r.get(7).map_err(err)?,
            ..Default::default()
        };
        let index = match outcome.as_str() {
            "completed" => 0,
            "retried" => 1,
            "abandoned" => 2,
            "interrupted" => 3,
            "in_progress" => 4,
            "legacy" => 5,
            _ => return Err(format!("Unknown outcome: {outcome}")),
        };
        a.outcomes[index] = 1;
        let meta = if index == 5 {
            metadata(chart.as_str())
        } else {
            None
        };
        let pack: Option<String> = r.get(9).map_err(err)?;
        let pack = pack
            .or_else(|| {
                (index == 5)
                    .then(|| meta.and_then(|m| m.1).map(str::to_owned))
                    .flatten()
            })
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Unknown pack".into());
        if index == 5 {
            if let Some(ms) = meta.and_then(|m| super::activity::estimate(m.0, rate)) {
                a.estimated = ms;
            } else {
                a.unknown = 1;
            }
        } else {
            a.recorded = r.get::<_, Option<u64>>(4).map_err(err)?.unwrap_or(0);
            a.paused = r.get::<_, Option<u64>>(5).map_err(err)?.unwrap_or(0);
        }
        let done = index == 0 || index == 5;
        out.difficulty[difficulty(r.get(8).map_err(err)?)].add(done);
        out.rates[rate_bucket(rate)].add(done);
        *packs.entry(pack).or_default() += 1;
        unique.insert(chart);
        out.total.merge(&a);
        out.days.entry(day).or_default().merge(&a);
    }
    out.charts = unique.len();
    out.packs = packs.into_iter().collect();
    out.packs
        .sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut previous = None;
    let mut streak = 0;
    for &day in out.days.keys() {
        streak = if previous == Some(day - 1) {
            streak + 1
        } else {
            1
        };
        out.longest_streak = out.longest_streak.max(streak);
        previous = Some(day);
    }
    if previous == Some(today) || previous == Some(today - 1) {
        out.current_streak = streak;
    }
    if range == Range::All {
        out.first = out.days.keys().next().copied().unwrap_or(today);
    }
    Ok(out)
}
/// Proleptic Gregorian date from days since 1970-01-01 (civil_from_days).
pub fn date(day: i64) -> (i64, i64, i64) {
    let z = day + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + if m <= 2 { 1 } else { 0 }, m, d)
}
pub fn date_label(day: i64) -> String {
    let (y, m, d) = date(day);
    format!("{y:04}-{m:02}-{d:02}")
}
pub fn short_date(day: i64) -> String {
    let (_, m, d) = date(day);
    format!("{m:02}/{d:02}")
}
pub fn monday(day: i64) -> i64 {
    day - (day + 3).rem_euclid(7)
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Period {
    #[default]
    Daily,
    Weekly,
    Monthly,
}
impl Period {
    pub const ALL: [Self; 3] = [Self::Daily, Self::Weekly, Self::Monthly];
    pub fn label(self) -> &'static str {
        match self {
            Self::Daily => "Daily",
            Self::Weekly => "Weekly",
            Self::Monthly => "Monthly",
        }
    }
    pub(crate) fn start(self, d: i64) -> i64 {
        match self {
            Self::Daily => d,
            Self::Weekly => monday(d),
            Self::Monthly => d - date(d).2 + 1,
        }
    }
}
/// Bound chart geometry to 90 recent buckets. All selected-range totals remain
/// available in the metric cards. Empty days/buckets are explicit zeroes.
pub fn buckets(p: &Profile, period: Period) -> (Vec<(i64, Totals)>, bool) {
    let mut keys = Vec::new();
    let mut d = period.start(p.today);
    let first = period.start(p.first);
    while d >= first && keys.len() < 90 {
        keys.push(d);
        d = period.start(d - 1);
    }
    let truncated = d >= first;
    keys.reverse();
    let mut groups = keys
        .into_iter()
        .map(|d| (d, Totals::default()))
        .collect::<BTreeMap<_, _>>();
    for (&day, a) in &p.days {
        if let Some(b) = groups.get_mut(&period.start(day)) {
            b.merge(a);
        }
    }
    (groups.into_iter().collect(), truncated)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calendar() {
        assert_eq!(date(0), (1970, 1, 1));
        assert_eq!(date(-1), (1969, 12, 31));
        assert_eq!(date(19782), (2024, 2, 29));
        assert_eq!(monday(0), -3);
        assert_eq!(Range::Days7.first(100), 94);
    }
    #[test]
    fn bins() {
        assert_eq!(difficulty(Some(4.0)), 1);
        assert_eq!(difficulty(Some(9.99)), 6);
        assert_eq!(difficulty(Some(12.0)), 8);
        assert_eq!(difficulty(Some(f64::NAN)), 9);
        assert_eq!(rate_bucket(1.0), 2);
        assert_eq!(rate_bucket(1.29), 5);
    }
    #[test]
    fn bucket_boundaries_and_missing_days() {
        let mut p = Profile {
            today: 19782,
            first: 19752,
            total: Totals::default(),
            days: BTreeMap::new(),
            charts: 0,
            packs: vec![],
            difficulty: [Count::default(); 10],
            rates: [Count::default(); 7],
            longest_streak: 0,
            current_streak: 0,
        };
        p.days.insert(
            19782,
            Totals {
                recorded: 9000,
                ..Default::default()
            },
        );
        p.days.insert(
            19753,
            Totals {
                estimated: 60000,
                ..Default::default()
            },
        );
        let (d, cut) = buckets(&p, Period::Daily);
        assert!(!cut);
        assert_eq!(d.len(), 31);
        assert_eq!(d.iter().map(|v| v.1.time()).sum::<u64>(), 69000);
        assert_eq!(d[2].1.time(), 0);
        for period in [Period::Weekly, Period::Monthly] {
            let (b, cut) = buckets(&p, period);
            assert!(!cut);
            assert_eq!(b.iter().map(|v| v.1.time()).sum::<u64>(), 69000);
        }
    }
    #[test]
    fn query_deduplicates_and_preserves_missing_data() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE scores(id INTEGER PRIMARY KEY,chart_id TEXT,played_at INTEGER,rate REAL,judged_heads INTEGER,max_combo INTEGER,msd REAL,attempt_key TEXT);").unwrap();
        c.execute_batch(super::super::SCHEMA).unwrap();
        c.execute_batch("INSERT INTO scores VALUES(1,'a',1700000000,1.0,100,90,7.0,'k'),(2,'a',1700000010,1.5,100,80,8.0,NULL),(3,'missing',1700000020,1.0,50,40,NULL,NULL); INSERT INTO play_sessions(attempt_key,owner,chart_id,score_id,started_at_ms,updated_at_ms,ended_at_ms,active_play_ms,paused_ms,elapsed_ms,rate,outcome,title,artist,difficulty,pack,engine_version,msd,chart_duration_ms,judged_heads,total_heads,max_combo,w1,w2,w3,w4,w5,miss) VALUES('k','o','a',1,1699999990000,1700000000000,1700000000000,9000,1000,10000,1.0,'completed','','','','Pack','v',7.0,120000,100,100,90,100,0,0,0,0,0);").unwrap();
        let m = HashMap::from([("a", (120_000_000, Some("Pack")))]);
        let mut lookups = 0;
        let p = query_at(
            &c,
            |id| {
                lookups += 1;
                m.get(id).copied()
            },
            Range::All,
            20000,
        )
        .unwrap();
        assert_eq!(lookups, 2);
        assert_eq!(p.total.outcomes, [1, 0, 0, 0, 0, 2]);
        assert_eq!(
            (p.total.recorded, p.total.estimated, p.total.unknown),
            (9000, 80000, 1)
        );
        assert_eq!(p.charts, 2);
        assert_eq!(p.packs[0], ("Pack".into(), 2));
        assert_eq!(p.difficulty[9].total(), 1);
        assert_eq!(p.rates[5].total(), 1);
        let (b, cut) = buckets(&p, Period::Daily);
        assert!(cut);
        assert_eq!(b.len(), 90);
        // A range containing only modern attempts never needs catalog metadata,
        // even when legacy rows exist outside the range.
        c.execute_batch("UPDATE scores SET played_at=played_at-8640000 WHERE id IN (2,3);")
            .unwrap();
        let today=c.query_row("SELECT CAST(julianday(date(1699999990,'unixepoch','localtime'))-2440587.5 AS INTEGER)",[],|r|r.get::<_,i64>(0)).unwrap();
        let p = query_at(
            &c,
            |_| panic!("modern attempt must not read catalog metadata"),
            Range::Days7,
            today,
        )
        .unwrap();
        assert_eq!(p.total.outcomes, [1, 0, 0, 0, 0, 0]);
        assert_eq!(p.total.recorded, 9000);
        assert_eq!(p.packs, vec![(String::from("Pack"), 1)]);
    }
}
