//! Etterna-style MSD calculation. No SDL or audio device, and no work in the game loop.
use crate::LoadedChart;
use minacalc_rs::{Calc, CalcMode, Note as CalcNote, SkillsetScores};
use quatrill_core::chart::{CompiledChart, NoteKind};
use std::collections::BTreeMap;

pub const CALC_VERSION: i32 = 527;
/// Bump when row selection, origin, time precision or rate semantics change.
pub const SERIALIZATION_VERSION: u32 = 1;
pub const SKILLSETS: [&str; 8] = [
    "Overall",
    "Stream",
    "Jumpstream",
    "Handstream",
    "Stamina",
    "JackSpeed",
    "Chordjack",
    "Technical",
];
pub const RATES: [f32; 14] = [
    0.7, 0.8, 0.9, 1.0, 1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 1.7, 1.8, 1.9, 2.0,
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MsdRow {
    pub row: i32,
    pub mask: u32,
    pub seconds: f32,
}

/// Match NoteData::SerializeNoteData2: gather judgable nonempty rows in beat order,
/// OR Tap/HoldHead (including rolls) bits, and subtract the first nonempty row time
/// even when that first row contains only a mine, lift or explicit fake.
/// TimingData supplies unrounded source seconds; Etterna stores elapsed times as f32
/// before subtracting the origin. R03 does not preserve every original nonempty type
/// (e.g. auto-keysounds), so complete serializer parity remains a regression target.
fn serialize(
    chart: &CompiledChart,
    eligible: impl Fn(i32) -> bool,
    time: impl Fn(i32) -> f64,
) -> Result<Vec<MsdRow>, String> {
    let mut rows = BTreeMap::<i32, u32>::new();
    for n in chart.notes() {
        if !eligible(n.row) {
            continue;
        }
        if n.lane >= 4 {
            return Err(format!("invalid 4K lane {} at row {}", n.lane, n.row));
        }
        let mask = rows.entry(n.row).or_default();
        if n.judgable && matches!(n.kind, NoteKind::Tap | NoteKind::Hold | NoteKind::Roll) {
            *mask |= 1u32 << n.lane;
        }
    }
    let Some((&first, _)) = rows.first_key_value() else {
        return Ok(Vec::new());
    };
    let origin = time(first) as f32;
    if !origin.is_finite() {
        return Err("non-finite MSD origin".into());
    }
    let mut out: Vec<MsdRow> = Vec::new();
    for (row, mask) in rows {
        if mask == 0 {
            continue;
        }
        let seconds = time(row) as f32 - origin;
        if !seconds.is_finite() || seconds < 0.0 || out.last().is_some_and(|p| p.seconds >= seconds)
        {
            // The native calculator requires strictly increasing row times. Do not
            // silently merge two different musical rows or report a misleading rating.
            return Err(format!(
                "unsupported non-increasing MSD time at row {row}: {seconds}"
            ));
        }
        out.push(MsdRow { row, mask, seconds });
    }
    Ok(out)
}

pub fn serialize_chart(chart: &LoadedChart) -> Result<Vec<MsdRow>, String> {
    use rssp_core::timing::{get_time_for_beat, is_judgable_at_row, note_row_to_beat};
    serialize(
        &chart.chart,
        |row| is_judgable_at_row(&chart.timing, row),
        |row| get_time_for_beat(&chart.timing, note_row_to_beat(row)),
    )
}

fn values(s: SkillsetScores) -> [f32; 8] {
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

#[derive(Debug, Clone, Copy)]
pub struct MsdTable {
    pub rates: [[f32; 8]; 14],
}
impl MsdTable {
    /// Steps::GetMSD semantics: cached tenths, interpolate between them, extrapolate outside.
    /// Rate is applied inside MinaCalc once; never scale the serialized row times first.
    pub fn at_rate(&self, rate: f32) -> Result<[f32; 8], String> {
        if !rate.is_finite() || rate <= 0.0 {
            return Err("MSD rate must be finite and positive".into());
        }
        let out = if rate > 2.0 {
            self.rates[13].map(|v| v + v * ((rate - 2.0) * 0.5))
        } else if rate < 0.7 {
            self.rates[0].map(|v| (v - v * (0.7 - rate)).max(0.0))
        } else {
            let x = rate * 10.0;
            let i = ((x as usize).saturating_sub(7)).min(13);
            let prop = x.fract();
            if prop == 0.0 || i == 13 {
                self.rates[i]
            } else {
                std::array::from_fn(|k| {
                    self.rates[i][k] + prop * (self.rates[i + 1][k] - self.rates[i][k])
                })
            }
        };
        if out.iter().any(|v| !v.is_finite()) {
            return Err("non-finite interpolated MSD".into());
        }
        Ok(out)
    }
}

fn validate_rows(rows: &[MsdRow]) -> Result<(), String> {
    if rows
        .iter()
        .any(|r| r.mask == 0 || r.mask > 15 || !r.seconds.is_finite() || r.seconds < 0.0)
        || rows
            .windows(2)
            .any(|r| r[0].row >= r[1].row || r[0].seconds >= r[1].seconds)
    {
        return Err("invalid MinaCalc row sequence".into());
    }
    Ok(())
}

/// One native calculator per worker; reuse for multiple charts. Calc is !Send/!Sync.
pub struct Calculator {
    inner: Calc,
}
impl Calculator {
    pub fn new() -> Result<Self, String> {
        let actual = Calc::version();
        if actual != CALC_VERSION {
            return Err(format!(
                "MinaCalc version {actual}, expected {CALC_VERSION}"
            ));
        }
        Ok(Self {
            inner: Calc::new().map_err(|e| e.to_string())?,
        })
    }
    pub fn calculate(&self, chart: &LoadedChart) -> Result<MsdTable, String> {
        self.calculate_rows(&serialize_chart(chart)?)
    }
    /// Score-specific rating at the recorded rate and Wife3 goal (0..1).
    /// Keep the native SSR cap, low-accuracy scaling and grind scaling intact.
    pub fn calculate_ssr(
        &self,
        chart: &LoadedChart,
        rate: f32,
        goal: f32,
    ) -> Result<[f32; 8], String> {
        self.calculate_ssr_rows(&serialize_chart(chart)?, rate, goal)
    }
    pub fn calculate_ssr_rows(
        &self,
        rows: &[MsdRow],
        rate: f32,
        goal: f32,
    ) -> Result<[f32; 8], String> {
        if !rate.is_finite() || rate <= 0.0 || !goal.is_finite() || goal <= 0.0 || goal > 1.0 {
            return Err("invalid SSR rate or goal".into());
        }
        validate_rows(rows)?;
        if rows.len() <= 1 {
            return Ok([0.0; 8]);
        }
        let notes: Vec<_> = rows
            .iter()
            .map(|r| CalcNote {
                notes: r.mask,
                row_time: r.seconds,
            })
            .collect();
        let out = values(
            self.inner
                .calc_at_rate(&notes, rate, goal, 4, CalcMode::Ssr)
                .map_err(|e| e.to_string())?,
        );
        if out.iter().any(|v| !v.is_finite() || *v < 0.0 || *v > 100.0) {
            return Err("invalid MinaCalc SSR output".into());
        }
        Ok(out)
    }
    pub fn calculate_rows(&self, rows: &[MsdRow]) -> Result<MsdTable, String> {
        validate_rows(rows)?;
        // Etterna returns all-zero ratings for zero or one row. The Rust wrapper rejects empty slices.
        if rows.len() <= 1 {
            return Ok(MsdTable {
                rates: [[0.0; 8]; 14],
            });
        }
        let notes: Vec<_> = rows
            .iter()
            .map(|r| CalcNote {
                notes: r.mask,
                row_time: r.seconds,
            })
            .collect();
        let result = self
            .inner
            .calc_all_rates(&notes, 4, CalcMode::Msd)
            .map_err(|e| e.to_string())?;
        let rates = result.rates.map(values);
        if rates.iter().flatten().any(|v| !v.is_finite() || *v < 0.0) {
            return Err("invalid MinaCalc output".into());
        }
        Ok(MsdTable { rates })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use quatrill_core::chart::Note;
    fn n(row: i32, lane: u8, kind: NoteKind, judgable: bool) -> Note {
        Note {
            row,
            lane,
            kind,
            hit_us: i64::from(row) * 1000,
            tail_row: None,
            end_us: None,
            judgable,
            keysound_index: None,
        }
    }
    #[test]
    fn chord_and_non_tap_origin() {
        let chart = CompiledChart::new(vec![
            n(0, 0, NoteKind::Mine, true),
            n(48, 0, NoteKind::Tap, true),
            n(48, 3, NoteKind::Hold, true),
            n(96, 1, NoteKind::Lift, true),
            n(144, 2, NoteKind::Roll, true),
            n(192, 0, NoteKind::Fake, false),
            n(240, 2, NoteKind::Tap, false),
        ]);
        let rows = serialize(&chart, |row| row != 240, |row| f64::from(row) / 48.0 - 1.0).unwrap();
        assert_eq!(
            rows,
            vec![
                MsdRow {
                    row: 48,
                    mask: 9,
                    seconds: 1.0
                },
                MsdRow {
                    row: 144,
                    mask: 4,
                    seconds: 3.0
                }
            ]
        );
    }
    #[test]
    fn explicit_fake_can_set_origin() {
        let chart = CompiledChart::new(vec![
            n(0, 0, NoteKind::Fake, false),
            n(48, 1, NoteKind::Tap, true),
        ]);
        assert_eq!(
            serialize(&chart, |_| true, |r| f64::from(r) / 48.0).unwrap()[0].seconds,
            1.0
        );
    }
    #[test]
    fn invalid_time_rejected() {
        let chart = CompiledChart::new(vec![
            n(0, 0, NoteKind::Tap, true),
            n(48, 1, NoteKind::Tap, true),
        ]);
        assert!(serialize(&chart, |_| true, |_| 0.0).is_err());
    }
    #[test]
    fn interpolation_and_extrapolation() {
        let table = MsdTable {
            rates: std::array::from_fn(|i| [i as f32 + 7.0; 8]),
        };
        assert_eq!(table.at_rate(1.0).unwrap(), [10.0; 8]);
        assert!((table.at_rate(1.05).unwrap()[0] - 10.5).abs() < 1e-5);
        assert!((table.at_rate(0.5).unwrap()[0] - 5.6).abs() < 1e-5);
        assert_eq!(table.at_rate(2.2).unwrap(), [22.0; 8]);
        assert!(table.at_rate(f32::NAN).is_err());
    }
    // Cross-compiler/libm/CPU tolerance for C++ minacalc-sys: coarse Chisel
    // refinement has a 10.24 / 2^7 = 0.08 step, so a 1-ULP boundary flip can
    // shift a non-dominant skillset by one 0.08 quantum across platforms.
    fn minacalc_within_tolerance(got: f32, expected: f32) -> bool {
        let tol = 0.10_f32.max(expected.abs() * 0.005);
        (got - expected).abs() <= tol
    }

    #[test]
    fn ssr_matches_etterna_v527_oracle() {
        let c = Calculator::new().unwrap();
        let rows: Vec<_> = (0..256)
            .map(|i| MsdRow {
                row: i * 12,
                mask: [1, 2, 4, 8, 3, 4, 1, 10][i as usize % 8],
                seconds: i as f32 * 0.125,
            })
            .collect();
        let golden = include_str!("../tests/fixtures/minacalc-v527-ssr-synthetic.tsv");
        assert_eq!(golden.lines().skip(1).count(), 20);
        for line in golden.lines().skip(1) {
            let fields: Vec<f32> = line.split('\t').map(|v| v.parse().unwrap()).collect();
            let got = c.calculate_ssr_rows(&rows, fields[0], fields[1]).unwrap();
            for k in 0..8 {
                assert!(
                    minacalc_within_tolerance(got[k], fields[k + 2]),
                    "rate {} goal {} skill {}: {} vs {}",
                    fields[0],
                    fields[1],
                    SKILLSETS[k],
                    got[k],
                    fields[k + 2]
                );
            }
        }
        assert_eq!(
            c.calculate_ssr_rows(&rows, 1.0, 0.965).unwrap(),
            c.calculate_ssr_rows(&rows, 1.0, 0.99).unwrap()
        );
        assert_eq!(c.calculate_ssr_rows(&[], 1.0, 0.93).unwrap(), [0.0; 8]);
        assert!(c.calculate_ssr_rows(&rows, 1.0, 0.0).is_err());
        assert!(c.calculate_ssr_rows(&rows, 1.0, 100.0).is_err());
        assert!(c.calculate_ssr_rows(&rows, 0.0, 0.93).is_err());
    }
    #[test]
    fn native_short_chart_and_reuse() {
        let c = Calculator::new().unwrap();
        assert_eq!(c.calculate_rows(&[]).unwrap().rates, [[0.0; 8]; 14]);
        assert_eq!(
            c.calculate_rows(&[MsdRow {
                row: 0,
                mask: 1,
                seconds: 0.0
            }])
            .unwrap()
            .rates,
            [[0.0; 8]; 14]
        );
        let rows: Vec<_> = (0..256)
            .map(|i| MsdRow {
                row: i * 12,
                mask: [1, 2, 4, 8, 3, 4, 1, 10][i as usize % 8],
                seconds: i as f32 * 0.125,
            })
            .collect();
        let a = c.calculate_rows(&rows).unwrap();
        assert!(a.rates[3][0] > 0.0);
        assert_eq!(a.rates, c.calculate_rows(&rows).unwrap().rates);
        // C++ Etterna v527 standalone oracle (default parameters), same 256 rows.
        let golden = include_str!("../tests/fixtures/minacalc-v527-synthetic.tsv");
        let lines: Vec<_> = golden.lines().skip(1).collect();
        assert_eq!(lines.len(), 14);
        for (i, line) in lines.into_iter().enumerate() {
            let fields: Vec<f32> = line.split('\t').map(|s| s.parse().unwrap()).collect();
            assert_eq!(fields.len(), 9);
            for k in 0..8 {
                assert!(
                    minacalc_within_tolerance(a.rates[i][k], fields[k + 1]),
                    "rate {} skill {}: {} vs {}",
                    RATES[i],
                    SKILLSETS[k],
                    a.rates[i][k],
                    fields[k + 1]
                );
            }
        }
    }
}
