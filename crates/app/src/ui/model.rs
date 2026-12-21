//! Library state and pure query model; no rendering or audio dependency.
pub(super) mod persistence;
use super::search::FuzzyQuery;
use quatrill_content::library::ChartEntry;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub theme: String,
    pub pack: String,
    pub root: Option<PathBuf>,
    pub scope: String,
    pub favorites: BTreeSet<String>,
    pub recent: Vec<String>,
    pub selected: Option<String>,
    pub preview: bool,
    pub songs_dirs: Option<Vec<PathBuf>>,
    pub pack_panel_width: Option<f32>,
    pub detail_panel_width: Option<f32>,
    pub gameplay: super::gameplay::Options,
    pub song_offsets: BTreeMap<String, f64>,
    pub navigation: super::navigation::preferences::Preferences,
    pub avatar: Option<PathBuf>,
}
impl Preferences {
    pub fn song_correction(&self, key: &str) -> f64 {
        crate::timing::normalize_ms(self.song_offsets.get(key).copied().unwrap_or(0.0))
    }
    pub fn set_song_correction(&mut self, key: String, value: f64) {
        let value = crate::timing::normalize_ms(value);
        if value == 0.0 {
            self.song_offsets.remove(&key);
        } else {
            self.song_offsets.insert(key, value);
        }
    }
}
/// Widths are egui logical points, including panel margins.
/// Scale down minimums on narrow windows instead of starving the song list.
#[derive(Clone, Copy, Debug)]
pub struct PanelWidths {
    pub pack: f32,
    pub detail: f32,
    pub pack_min: f32,
    pub pack_max: f32,
    pub detail_min: f32,
    pub center_min: f32,
}
pub fn panel_widths(width: f32, pack: Option<f32>, detail: Option<f32>) -> PanelWidths {
    let w = width.max(0.0);
    let pack_min = (w * 0.20).min(180.0);
    let detail_min = (w * 0.28).min(260.0);
    let center_min = (w * 0.40).min(360.0);
    let detail_max = (w - pack_min - center_min).max(detail_min);
    let detail = detail
        .filter(|v| v.is_finite())
        .unwrap_or((w * 0.35).min(560.0))
        .clamp(detail_min, detail_max);
    let pack_max = (w - detail - center_min).max(pack_min);
    let pack = pack
        .filter(|v| v.is_finite())
        .unwrap_or((w * 0.23).min(360.0))
        .clamp(pack_min, pack_max);
    PanelWidths {
        pack,
        detail,
        pack_min,
        pack_max,
        detail_min,
        center_min,
    }
}

pub fn config_dir() -> Result<PathBuf, String> {
    if let Some(base) = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        return Ok(base.join("quatrill"));
    }
    #[cfg(windows)]
    {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| {
                std::env::var_os("USERPROFILE")
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute())
                    .map(|p| p.join("AppData").join("Roaming"))
            })
            .ok_or("Absolute APPDATA, USERPROFILE, or XDG_CONFIG_HOME required")?;
        return Ok(base.join("quatrill"));
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .map(|p| p.join(".config/quatrill"))
            .ok_or("Absolute HOME or XDG_CONFIG_HOME required".into())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SongKey(pub PathBuf, pub String, pub String);
impl SongKey {
    pub fn of(c: &ChartEntry) -> Self {
        Self(c.root.clone(), c.pack.clone(), c.song.clone())
    }
}
#[derive(Clone, Debug)]
pub struct SongRow {
    pub key: SongKey,
    pub charts: Vec<usize>,
    pub score: u32,
}
/// Both counts describe the same filtered view, not the entire database.
pub fn visible_counts(rows: &[SongRow]) -> (usize, usize) {
    (rows.len(), rows.iter().map(|r| r.charts.len()).sum())
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sort {
    Relevance,
    Title,
    Msd,
    Recent,
}
#[derive(Clone, PartialEq)]
pub struct Filter {
    pub text: String,
    pub min: f32,
    pub max: f32,
    pub limit: bool,
    pub rate: f32,
    pub sort: Sort,
}
impl Default for Filter {
    fn default() -> Self {
        Self {
            text: String::new(),
            min: 0.0,
            max: 40.0,
            limit: false,
            rate: 1.0,
            sort: Sort::Relevance,
        }
    }
}
impl Filter {
    pub fn searching(&self) -> bool {
        !self.text.trim().is_empty()
    }
}
/// Search is a temporary view, independent of the persisted Pack/root selection.
/// Collections remain restricted to their chart membership even during search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchScope {
    AllPacks,
    Favorites,
    Recent,
}
impl SearchScope {
    pub fn of(f: &Filter, p: &Preferences) -> Option<Self> {
        f.searching().then_some(match p.scope.as_str() {
            "favorites" => Self::Favorites,
            "recent" => Self::Recent,
            _ => Self::AllPacks,
        })
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::AllPacks => "All packs",
            Self::Favorites => "Favorites",
            Self::Recent => "Recently played",
        }
    }
}
pub fn browse_label(p: &Preferences) -> &str {
    match p.scope.as_str() {
        "favorites" => "Favorites",
        "recent" => "Recently played",
        _ if !p.pack.is_empty() => &p.pack,
        _ => "Your music",
    }
}

pub fn rating(c: &ChartEntry, rate: f32) -> Option<f32> {
    c.msd.as_ref()?.at_rate(rate).ok().map(|v| v[0])
}
pub fn title(c: &ChartEntry) -> &str {
    if c.title.is_empty() {
        &c.song
    } else {
        &c.title
    }
}
/// Display chart extent at the selected playback rate, rounded to whole seconds.
pub fn duration_label(duration_us: i64, rate: f32) -> String {
    if !rate.is_finite() || rate <= 0.0 {
        return "—".into();
    }
    let seconds = (duration_us.max(0) as f64 / 1_000_000.0 / f64::from(rate)).round() as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
/// Number of equal-width cells fitting a row, including gaps.
pub fn detail_columns(width: f32, gap: f32, min_cell: f32, max_columns: usize) -> usize {
    (((width.max(0.0) + gap) / (min_cell + gap)).floor() as usize).clamp(1, max_columns)
}
/// Statistics use balanced rows: four, two, or one column.
pub fn stat_columns(width: f32, gap: f32) -> usize {
    match detail_columns(width, gap, 132.0, 4) {
        4 => 4,
        2 | 3 => 2,
        _ => 1,
    }
}

pub fn haystacks(charts: &[ChartEntry]) -> Vec<String> {
    charts
        .iter()
        .map(|c| {
            format!(
                "{} {} {} {} {} {} {} {}",
                c.title,
                c.subtitle,
                c.artist,
                c.pack,
                c.song,
                c.credit,
                c.description,
                c.difficulty
            )
        })
        .collect()
}
pub fn query(charts: &[ChartEntry], hay: &[String], f: &Filter, p: &Preferences) -> Vec<SongRow> {
    let search = SearchScope::of(f, p);
    let mut query = search.as_ref().map(|_| FuzzyQuery::new(&f.text));
    // Borrow the grouping key; clone path/title components only for a new song.
    let mut groups = BTreeMap::<(&Path, &str, &str), SongRow>::new();
    for (i, c) in charts.iter().enumerate() {
        if search.is_none()
            && !p.pack.is_empty()
            && (c.pack != p.pack || p.root.as_ref().is_some_and(|r| r != &c.root))
        {
            continue;
        }
        if p.scope == "favorites" && !p.favorites.contains(&c.chart_id) {
            continue;
        }
        if p.scope == "recent" && !p.recent.contains(&c.chart_id) {
            continue;
        }
        if f.limit && !rating(c, f.rate).is_some_and(|n| n >= f.min && n <= f.max) {
            continue;
        }
        let score = if let Some(query) = query.as_mut() {
            let Some(s) = query.score(&hay[i]) else {
                continue;
            };
            s
        } else {
            0
        };
        let key = (c.root.as_path(), c.pack.as_str(), c.song.as_str());
        let row = groups.entry(key).or_insert_with(|| SongRow {
            key: SongKey::of(c),
            charts: vec![],
            score: 0,
        });
        row.charts.push(i);
        row.score = row.score.max(score);
    }
    let msd = |i: usize| rating(&charts[i], f.rate).unwrap_or(f32::INFINITY);
    // Cache the comparison inputs once per song, not once per comparison.
    // The representative chart must be chosen after the existing MSD ordering.
    let mut rows = groups
        .into_values()
        .map(|mut row| {
            row.charts
                .sort_by(|a, b| msd(*a).total_cmp(&msd(*b)).then_with(|| a.cmp(b)));
            let title = title(&charts[row.charts[0]]).to_lowercase();
            let rating = if f.sort == Sort::Msd {
                msd(row.charts[0])
            } else {
                0.0
            };
            let recent = if f.sort == Sort::Recent {
                row.charts
                    .iter()
                    .filter_map(|i| p.recent.iter().position(|id| id == &charts[*i].chart_id))
                    .min()
                    .unwrap_or(usize::MAX)
            } else {
                usize::MAX
            };
            (row, title, rating, recent)
        })
        .collect::<Vec<_>>();
    // SongKey is unique across groups, so the final comparison is a total order.
    rows.sort_unstable_by(|a, b| {
        let by = match f.sort {
            Sort::Relevance => b.0.score.cmp(&a.0.score),
            Sort::Title => std::cmp::Ordering::Equal,
            Sort::Msd => a.2.total_cmp(&b.2),
            Sort::Recent => a.3.cmp(&b.3),
        };
        by.then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.0.key.cmp(&b.0.key))
    });
    rows.into_iter().map(|(row, _, _, _)| row).collect()
}

#[cfg(test)]
mod query_tests;

#[cfg(test)]
mod panel_tests;

#[cfg(test)]
mod detail_tests;

#[cfg(test)]
mod r07_preferences_tests;

/// Headless production-query benchmark with deterministic, in-memory catalog
/// metadata. File scanning and rendering have independent integration cases.
pub(crate) fn benchmark_scale(count: usize, db: &Path) -> Result<(), String> {
    use std::time::Instant;
    let start = Instant::now();
    let charts = (0..count)
        .map(|i| {
            let pack = format!("Pack {:03}", i / 100);
            let title = format!(
                "{} {:05}",
                if i % 10 == 0 {
                    "Morning Light"
                } else {
                    "Night Drive"
                },
                i
            );
            ChartEntry {
                root: "/benchmark-only".into(),
                pack: pack.clone(),
                song: title.clone(),
                simfile: PathBuf::from("/benchmark-only")
                    .join(&pack)
                    .join(&title)
                    .join("chart.sm"),
                chart_index: 0,
                chart_id: format!("qbench-{i:05}"),
                title,
                subtitle: String::new(),
                artist: "Synthetic Artist".into(),
                description: String::new(),
                credit: "Quatrill".into(),
                difficulty: "Hard".into(),
                meter: "8".into(),
                music: None,
                banner: None,
                background: None,
                preview_start: None,
                preview_length: None,
                bpm_min: Some(120.0),
                bpm_max: Some(120.0),
                note_count: 100,
                duration_us: 60_000_000,
                msd: Some(quatrill_content::difficulty::MsdTable {
                    rates: [[8.0; 8]; 14],
                }),
                root_available: true,
            }
        })
        .collect::<Vec<_>>();
    let hay = haystacks(&charts);
    let prefs = Preferences::default();
    println!(
        "BENCH\tcatalog_build_ms\t{:.6}",
        start.elapsed().as_secs_f64() * 1000.0
    );
    println!("BENCH\tchart_count\t{}", charts.len());
    for (name, text, expected) in [
        ("broad", "", count),
        ("fuzzy", "mornng lght", count / 10),
        ("miss", "zzzzzzzz", 0),
    ] {
        let f = Filter {
            text: text.into(),
            ..Default::default()
        };
        for rep in 0..7 {
            let t = Instant::now();
            let rows = query(&charts, &hay, &f, &prefs);
            let elapsed = t.elapsed().as_secs_f64() * 1000.0;
            if visible_counts(&rows) != (expected, expected) {
                return Err(format!(
                    "scale search {name}: expected {expected}, got {}",
                    rows.len()
                ));
            }
            println!("BENCH\tsearch_{name}_{rep}_ms\t{elapsed:.6}");
        }
        println!("BENCH\tsearch_{name}_matches\t{expected}");
    }
    crate::scores::benchmark_scale(db, &charts)
}
