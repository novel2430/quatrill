//! Adapter from RSSP's parser/timing/event APIs to the game's native chart.
mod assets;
pub mod background;
pub mod difficulty;
pub mod library;
#[cfg(test)]
#[path = "../../../tests/support/temp_dir.rs"]
mod test_temp_dir;
use quatrill_core::chart::{CompiledChart, Note, NoteKind};
use rssp_core::{
    parse::{self, ParsedChartEntry, ParsedSimfileData},
    stats::{self, ChartNoteType},
    timing::{self, TimingData},
};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct ChartInfo {
    pub index: usize,
    pub description: String,
    pub difficulty: String,
    pub meter: String,
}
#[derive(Debug, Clone)]
pub struct LoadedChart {
    pub title: String,
    pub artist: String,
    pub info: ChartInfo,
    pub music: Option<PathBuf>,
    pub chart: CompiledChart,
    pub timing: TimingData,
}
impl LoadedChart {
    pub fn beat_at(&self, seconds: f64) -> f64 {
        timing::get_beat_for_time(&self.timing, seconds)
    }
    pub fn bpm_at(&self, seconds: f64) -> f64 {
        timing::get_bpm_for_beat(&self.timing, self.beat_at(seconds))
    }
    pub fn displayed_beat(&self, beat: f64) -> f64 {
        timing::get_displayed_beat(&self.timing, beat)
    }
    pub fn scroll_speed(&self, beat: f64, seconds: f64) -> f64 {
        timing::get_speed_multiplier(&self.timing, beat, seconds)
    }
}
/// A transient, constant-tempo chart for the shared native renderer. Caller
/// provides matching beat rows and source timestamps; no file or library ID.
pub fn transient_constant_bpm_chart(bpm: f32, notes: Vec<Note>) -> LoadedChart {
    let segments = timing::TimingSegments {
        bpms: vec![(0.0, bpm)],
        ..Default::default()
    };
    LoadedChart {
        title: "Calibration".into(),
        artist: String::new(),
        info: ChartInfo {
            index: 0,
            description: String::new(),
            difficulty: String::new(),
            meter: String::new(),
        },
        music: None,
        chart: CompiledChart::new(notes),
        timing: timing::timing_data_from_segments(0.0, 0.0, &segments),
    }
}
pub struct Simfile {
    path: PathBuf,
    data: Vec<u8>,
    ext: String,
}
fn tag(v: Option<&[u8]>) -> String {
    v.map(parse::decode_unescape_trim)
        .unwrap_or_default()
        .into_owned()
}
fn timing_tag(v: Option<&[u8]>) -> Option<String> {
    v.map(|x| parse::decode_bytes(x).into_owned())
}
fn is_4k(e: &ParsedChartEntry<'_>) -> bool {
    e.fields[0]
        .trim_ascii()
        .eq_ignore_ascii_case(b"dance-single")
}
fn info(index: usize, e: &ParsedChartEntry<'_>) -> ChartInfo {
    ChartInfo {
        index,
        description: tag(e
            .chart_name
            .filter(|x| !x.trim_ascii().is_empty())
            .or(Some(e.fields[1]))),
        difficulty: tag(Some(e.fields[2])),
        meter: tag(Some(e.fields[3])),
    }
}
impl Simfile {
    pub fn open(path: &Path) -> Result<Self, String> {
        let ext = path
            .extension()
            .and_then(|v| v.to_str())
            .ok_or("missing simfile extension")?
            .to_ascii_lowercase();
        parse::extension_is_ssc(&ext).map_err(|e| e.to_string())?;
        let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Self {
            path: path.to_owned(),
            data,
            ext,
        })
    }
    fn parsed(&self) -> Result<ParsedSimfileData<'_>, String> {
        parse::extract_sections(&self.data, &self.ext).map_err(|e| e.to_string())
    }
    /// Indices are zero-based among dance-single charts only.
    pub fn charts(&self) -> Result<Vec<ChartInfo>, String> {
        Ok(self
            .parsed()?
            .notes_list
            .iter()
            .filter(|e| is_4k(e))
            .enumerate()
            .map(|(i, e)| info(i, e))
            .collect())
    }
    pub fn compile(&self, index: usize) -> Result<LoadedChart, String> {
        let p = self.parsed()?;
        self.compile_parsed(&p, index)
    }
    fn timing_parts(
        &self,
        p: &ParsedSimfileData<'_>,
        e: &ParsedChartEntry<'_>,
    ) -> (f64, timing::TimingSegments) {
        let fmt = timing::timing_format_from_ext(&self.ext);
        let allow = timing::steps_timing_allowed(parse::parse_version(p.version, fmt), fmt);
        let global = [
            p.bpms, p.stops, p.delays, p.warps, p.speeds, p.scrolls, p.fakes,
        ]
        .map(|v| timing_tag(v).unwrap_or_default());
        let raw = [
            e.chart_bpms.as_deref(),
            e.chart_stops.as_deref(),
            e.chart_delays.as_deref(),
            e.chart_warps.as_deref(),
            e.chart_speeds.as_deref(),
            e.chart_scrolls.as_deref(),
            e.chart_fakes.as_deref(),
        ];
        let t = timing::resolve_chart_timing(
            allow,
            parse::parse_offset_seconds(p.offset),
            e.chart_offset.as_deref(),
            raw[0],
            raw[1],
            raw[2],
            raw[3],
            raw[4],
            raw[5],
            raw[6],
            e.chart_time_signatures.as_deref(),
            e.chart_labels.as_deref(),
            e.chart_tickcounts.as_deref(),
            e.chart_combos.as_deref(),
            &global[0],
            &global[1],
            &global[2],
            &global[3],
            &global[4],
            &global[5],
            &global[6],
        );
        let local = raw.map(|x| if allow { timing_tag(x) } else { None });
        let segments = timing::compute_timing_segments(
            local[0].as_deref(),
            t.global_bpms,
            local[1].as_deref(),
            t.global_stops,
            local[2].as_deref(),
            t.global_delays,
            local[3].as_deref(),
            t.global_warps,
            local[4].as_deref(),
            t.global_speeds,
            local[5].as_deref(),
            t.global_scrolls,
            local[6].as_deref(),
            t.global_fakes,
            fmt,
            false,
        );
        (t.chart_offset_seconds, segments)
    }
    fn music_path(&self, p: &ParsedSimfileData<'_>, e: &ParsedChartEntry<'_>) -> Option<PathBuf> {
        let music = tag(e
            .chart_music
            .as_deref()
            .filter(|v| !v.trim_ascii().is_empty())
            .or(p.music));
        let music = if music.is_empty() {
            None
        } else {
            Some(
                self.path
                    .parent()
                    .unwrap_or(Path::new("."))
                    .join(music.replace('\\', "/")),
            )
        };
        assets::resolve_music(&self.path, music)
    }
    /// Local song correction identity. Share across charts with the same resolved
    /// audio and timing in one song directory; never key by title or note pattern.
    /// This intentionally does not survive moving a song directory.
    pub fn song_offset_key(&self, index: usize) -> Result<String, String> {
        use sha2::{Digest, Sha256};
        let p = self.parsed()?;
        let e = p
            .notes_list
            .iter()
            .filter(|e| is_4k(e))
            .nth(index)
            .ok_or("missing chart for song offset")?;
        let (offset, t) = self.timing_parts(&p, e);
        let music = self
            .music_path(&p, e)
            .ok_or("missing audio for song offset")?;
        let directory = self.path.parent().unwrap_or(Path::new("."));
        let mut h = Sha256::new();
        h.update(b"quatrill-song-offset-v1\0");
        for path in [directory, music.as_path()] {
            let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
            let bytes = path.as_os_str().as_encoded_bytes();
            h.update((bytes.len() as u64).to_le_bytes());
            h.update(bytes);
        }
        h.update(offset.to_le_bytes());
        h.update(t.beat0_offset_adjust.to_le_bytes());
        for pairs in [&t.bpms, &t.stops, &t.delays, &t.warps, &t.scrolls, &t.fakes] {
            h.update((pairs.len() as u64).to_le_bytes());
            for &(a, b) in pairs {
                h.update(a.to_le_bytes());
                h.update(b.to_le_bytes());
            }
        }
        h.update((t.speeds.len() as u64).to_le_bytes());
        for &(a, b, c, u) in &t.speeds {
            h.update(a.to_le_bytes());
            h.update(b.to_le_bytes());
            h.update(c.to_le_bytes());
            h.update([match u {
                timing::SpeedUnit::Beats => 0,
                timing::SpeedUnit::Seconds => 1,
            }]);
        }
        Ok(format!("song1:{:x}", h.finalize()))
    }
    fn compile_parsed(
        &self,
        p: &ParsedSimfileData<'_>,
        index: usize,
    ) -> Result<LoadedChart, String> {
        let e = p
            .notes_list
            .iter()
            .filter(|e| is_4k(e))
            .nth(index)
            .ok_or_else(|| format!("no dance-single chart at index {index}"))?;
        let (offset, segments) = self.timing_parts(p, e);
        let td = timing::timing_data_from_segments(offset, 0.0, &segments);
        let mut rows = stats::TypedRowsScratch::<4>::default();
        let mut events = stats::ChartNotesScratch::default();
        let (_, _, _, beats, _) =
            stats::minimize_rows_typed_in_notes(e.note_data, &mut rows, &mut events);
        let row_at = |i: usize| -> Result<i32, String> {
            let beat = *beats.get(i).ok_or("RSSP row index outside beat table")?;
            Ok(timing::beat_to_note_row(f64::from(beat)))
        };
        let time_at = |r: i32| -> Result<i64, String> {
            let time = timing::get_time_for_beat(&td, timing::note_row_to_beat(r));
            if !time.is_finite() || time.abs() > 86400.0 {
                return Err(format!("invalid note time {time}"));
            }
            Ok((time * 1e6).round() as i64)
        };
        let mut notes = Vec::new();
        for n in events.drain() {
            let row = row_at(n.row_index)?;
            let tail_row = n.tail_row_index.map(row_at).transpose()?;
            let hit_us = time_at(row)?;
            let end_us = tail_row.map(time_at).transpose()?;
            let kind = match n.note_type {
                ChartNoteType::Tap => NoteKind::Tap,
                ChartNoteType::Hold => NoteKind::Hold,
                ChartNoteType::Roll => NoteKind::Roll,
                ChartNoteType::Mine => NoteKind::Mine,
                ChartNoteType::Lift => NoteKind::Lift,
                ChartNoteType::Fake => NoteKind::Fake,
            };
            if n.column >= 4
                || tail_row.is_some_and(|r| r <= row)
                || end_us.is_some_and(|end| end < hit_us)
            {
                return Err(format!("invalid note lane/tail at row {row}"));
            }
            notes.push(Note {
                row,
                lane: n.column as u8,
                kind,
                hit_us,
                tail_row,
                end_us,
                judgable: kind != NoteKind::Fake && timing::is_judgable_at_row(&td, row),
                keysound_index: n.keysound_index,
            });
        }
        if notes.is_empty() {
            return Err("chart contains no supported notes".into());
        }
        let music = self.music_path(p, e);
        Ok(LoadedChart {
            title: tag(p.title),
            artist: tag(p.artist),
            info: info(index, e),
            music,
            chart: CompiledChart::new(notes),
            timing: td,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn load(data: &str, ext: &str) -> LoadedChart {
        Simfile {
            path: PathBuf::from(format!("fixture.{ext}")),
            data: data.as_bytes().to_vec(),
            ext: ext.into(),
        }
        .compile(0)
        .unwrap()
    }
    #[test]
    fn song_offset_identity_shares_timing_not_note_patterns() {
        let global = "#TITLE:Test;#MUSIC:track.ogg;#OFFSET:0;#BPMS:0=120;";
        let first = "#NOTES:dance-single::Easy:2:0,0,0,0,0:\n1000\n0000\n0000\n0000\n;";
        let second = "#NOTES:dance-single::Hard:8:0,0,0,0,0:\n0001\n0010\n0100\n1000\n;";
        let fixture = |dir: &str, ext: &str, data: String| Simfile {
            path: PathBuf::from(dir).join(format!("fixture.{ext}")),
            data: data.into_bytes(),
            ext: ext.into(),
        };
        let sm = fixture(
            "/quatrill-test/song-a",
            "sm",
            format!("{global}{first}{second}"),
        );
        let key = sm.song_offset_key(0).unwrap();
        assert_eq!(key, sm.song_offset_key(1).unwrap());
        let other = fixture(
            "/quatrill-test/song-b",
            "sm",
            format!("{global}{first}{second}"),
        );
        assert_ne!(key, other.song_offset_key(0).unwrap());
        let ssc = fixture(
            "/quatrill-test/song-a",
            "ssc",
            format!(
                "#VERSION:0.83;{global}\n{}{}{}{}",
                "#NOTEDATA:;#STEPSTYPE:dance-single;#DIFFICULTY:Easy;#METER:2;#NOTES:\n1000\n0000\n0000\n0000\n;",
                "#NOTEDATA:;#STEPSTYPE:dance-single;#DIFFICULTY:Hard;#METER:8;#NOTES:\n0001\n0010\n0100\n1000\n;",
                "#NOTEDATA:;#STEPSTYPE:dance-single;#DIFFICULTY:Challenge;#METER:10;#OFFSET:0.1;#BPMS:0=120;#NOTES:\n1000\n0000\n0000\n0000\n;",
                "#NOTEDATA:;#STEPSTYPE:dance-single;#DIFFICULTY:Medium;#METER:5;#MUSIC:alternate.ogg;#NOTES:\n1000\n0000\n0000\n0000\n;"
            ),
        );
        let a = ssc.song_offset_key(0).unwrap();
        assert_eq!(a, ssc.song_offset_key(1).unwrap());
        assert_ne!(a, ssc.song_offset_key(2).unwrap());
        assert_ne!(a, ssc.song_offset_key(3).unwrap());
    }
    #[test]
    fn sm_offset_bpm_stop_hold() {
        let c = load(
            "#TITLE:Test;#MUSIC:song.ogg;#OFFSET:0.25;#BPMS:0=120,4=240;#STOPS:2=1;#NOTES:dance-single::Hard:5:0,0,0,0,0:\n1000\n0200\n0000\n0300\n,\n0010\n0000\n0000\n0001\n;",
            "sm",
        );
        let n = c.chart.notes();
        assert_eq!(n.len(), 4);
        assert_eq!(n[0].hit_us, -250000);
        assert_eq!(n[1].kind, NoteKind::Hold);
        assert_eq!(n[1].hit_us, 250000);
        assert_eq!(n[1].end_us, Some(2250000));
        assert_eq!(n[2].hit_us, 2750000);
        assert_eq!(n[3].hit_us, 3500000);
    }
    #[test]
    fn ssc_split_warp_fake_delay() {
        let c = load(
            "#VERSION:0.83;#TITLE:Test;#BPMS:0=60;#OFFSET:0;#NOTEDATA:;#STEPSTYPE:dance-single;#DIFFICULTY:Hard;#BPMS:0=120;#OFFSET:0;#DELAYS:1=0.5;#WARPS:2=1;#FAKES:3=1;#NOTES:\n1000\n0100\n0010\n0001\n,\nFML0\n0000\n0000\n0000\n;",
            "ssc",
        );
        let n = c.chart.notes();
        assert_eq!(n.len(), 7);
        let at = |row, lane| n.iter().find(|n| n.row == row && n.lane == lane).unwrap();
        assert_eq!(at(48, 1).hit_us, 1000000);
        assert!(!at(96, 2).judgable);
        assert!(!at(144, 3).judgable);
        assert_eq!(at(192, 0).kind, NoteKind::Fake);
        assert_eq!(at(192, 1).kind, NoteKind::Mine);
        assert_eq!(at(192, 2).kind, NoteKind::Lift);
    }
}
