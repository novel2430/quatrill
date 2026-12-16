//! Song-level background resources. Never execute theme/background scripts.
use crate::{Simfile, tag, timing_tag};
use rssp_core::{parse, timing};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Image,
    Video,
}
#[derive(Debug, Clone)]
pub struct Cue {
    pub seconds: f64,
    pub path: PathBuf,
    pub kind: Kind,
    pub rate: f64,
    pub repeat: bool,
}
#[derive(Debug, Default)]
pub struct Plan {
    pub image: Option<PathBuf>,
    pub cues: Vec<Cue>,
}

fn kind(path: &Path) -> Option<Kind> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "bmp" | "gif" | "webp" | "tga" => Some(Kind::Image),
        "avi" | "mp4" | "m4v" | "mpg" | "mpeg" | "mkv" | "webm" | "mov" | "wmv" | "ogv" => {
            Some(Kind::Video)
        }
        _ => None,
    }
}
// Local assets only, including case-insensitive legacy filenames. Reject ambiguous names.
fn resolve(dir: &Path, name: &str) -> Option<PathBuf> {
    let root = dir.canonicalize().ok()?;
    let normalized = name.trim().replace('\\', "/");
    let relative = Path::new(&normalized);
    if relative.as_os_str().is_empty()
        || relative.components().any(|c| {
            !matches!(
                c,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        })
    {
        return None;
    }
    let mut path = root.clone();
    for part in relative.components() {
        if matches!(part, std::path::Component::CurDir) {
            continue;
        }
        let name = part.as_os_str();
        let exact = path.join(name);
        path = if exact.exists() {
            exact
        } else {
            let needle = name.to_str()?.to_lowercase();
            let mut matches = std::fs::read_dir(&path)
                .ok()?
                .filter_map(Result::ok)
                .filter(|e| {
                    e.file_name()
                        .to_str()
                        .is_some_and(|s| s.to_lowercase() == needle)
                });
            let first = matches.next()?.path();
            if matches.next().is_some() {
                return None;
            }
            first
        };
    }
    let path = path.canonicalize().ok()?;
    (path.starts_with(root) && path.is_file() && kind(&path).is_some()).then_some(path)
}
fn named_image(dir: &Path) -> Option<PathBuf> {
    let mut names = std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| kind(p) == Some(Kind::Image))
        .filter_map(|p| {
            let s = p.file_stem()?.to_str()?.to_lowercase();
            let named = s.contains("background")
                || s == "bg"
                || s.ends_with("bg")
                || s.ends_with("bg1")
                || s.ends_with("bg2");
            if named {
                Some(p.file_name()?.to_str()?.to_owned())
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    names.sort();
    names.iter().find_map(|n| resolve(dir, n))
}
fn cue(dir: &Path, expr: &str, seconds: impl Fn(f64) -> f64) -> Option<Cue> {
    let fields = expr.split('=').map(str::trim).collect::<Vec<_>>();
    let beat = fields.first()?.parse::<f64>().ok()?;
    if !beat.is_finite() || beat.abs() > 100_000.0 {
        return None;
    }
    let path = resolve(dir, fields.get(1)?)?;
    let kind = kind(&path)?;
    let rate = fields
        .get(2)
        .filter(|s| !s.is_empty())
        .map_or(Some(1.0), |s| s.parse::<f64>().ok())?;
    if !rate.is_finite() || !(0.1..=4.0).contains(&rate) {
        return None;
    }
    let seconds = seconds(beat);
    if !seconds.is_finite() || seconds.abs() > 86400.0 {
        return None;
    }
    let effect = fields.get(6).copied().unwrap_or("");
    let repeat = if effect.is_empty() {
        fields.get(5).is_some_and(|s| *s == "1")
    } else {
        effect.eq_ignore_ascii_case("StretchNormal") || effect.eq_ignore_ascii_case("StretchLoop")
    };
    Some(Cue {
        seconds,
        path,
        kind,
        rate,
        repeat,
    })
}
impl Simfile {
    /// Resolve only on entering gameplay, not during the library scan. BGCHANGES
    /// is song-level, so use the global timing rather than SSC split-chart timing.
    pub fn background_plan(&self) -> Result<Plan, String> {
        let p = self.parsed()?;
        let dir = self
            .path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let global = [
            p.bpms, p.stops, p.delays, p.warps, p.speeds, p.scrolls, p.fakes,
        ]
        .map(|v| timing_tag(v).unwrap_or_default());
        let segments = timing::compute_timing_segments(
            None,
            &global[0],
            None,
            &global[1],
            None,
            &global[2],
            None,
            &global[3],
            None,
            &global[4],
            None,
            &global[5],
            None,
            &global[6],
            timing::timing_format_from_ext(&self.ext),
            false,
        );
        let td = timing::timing_data_from_segments(
            parse::parse_offset_seconds(p.offset),
            0.0,
            &segments,
        );
        let declared = resolve(dir, &tag(p.background));
        let mut plan = Plan {
            image: declared
                .as_ref()
                .filter(|p| kind(p) == Some(Kind::Image))
                .cloned()
                .or_else(|| named_image(dir)),
            cues: Vec::new(),
        };
        if let Some(path) = declared.filter(|p| kind(p) == Some(Kind::Video)) {
            plan.cues.push(Cue {
                seconds: 0.0,
                path,
                kind: Kind::Video,
                rate: 1.0,
                repeat: false,
            });
        }
        for raw in parse::bgchanges_values(&self.data) {
            let text = parse::decode_bytes(raw);
            for expr in text.split(',').take(4096) {
                if let Some(c) = cue(dir, expr, |b| timing::get_time_for_beat(&td, b)) {
                    plan.cues.push(c);
                }
                if plan.cues.len() >= 4096 {
                    break;
                }
            }
            if plan.cues.len() >= 4096 {
                break;
            }
        }
        // Stable ordering: later declarations win when two changes share a beat.
        plan.cues.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
        Ok(plan)
    }
}
impl Plan {
    /// Select the latest cue; video-off and video failure use the latest image.
    pub fn scene(&self, seconds: f64, video: bool) -> (Option<&Path>, Option<usize>) {
        let n = self.cues.partition_point(|c| c.seconds <= seconds);
        let image = self.cues[..n]
            .iter()
            .rev()
            .find(|c| c.kind == Kind::Image)
            .map(|c| c.path.as_path())
            .or(self.image.as_deref());
        let movie = n
            .checked_sub(1)
            .filter(|&i| video && self.cues[i].kind == Kind::Video);
        (image, movie)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn song_timing_and_local_resources() {
        let fixture = crate::test_temp_dir::TempDir::new("background");
        let dir = fixture.path();
        for name in ["BG.JPG", "MV.AVI", "Second.png"] {
            std::fs::write(dir.join(name), b"fixture").unwrap();
        }
        let path = dir.join("chart.sm");
        std::fs::write(&path,"#TITLE:Fixture;#BACKGROUND:bg.jpg;#OFFSET:0.25;#BPMS:0=120;#BGCHANGES:0=mv.avi=1.5=0=0=1,4=Second.png=1,99999=-nosongbg-=1,8=../outside.avi=1;#NOTES:dance-single::Hard:5:0,0,0,0,0:\n1000\n0100\n0010\n0001\n;").unwrap();
        let plan = Simfile::open(&path).unwrap().background_plan().unwrap();
        assert_eq!(plan.image.as_ref().unwrap().file_name().unwrap(), "BG.JPG");
        assert_eq!(plan.cues.len(), 2);
        assert_eq!(plan.cues[0].kind, Kind::Video);
        assert_eq!(plan.cues[0].rate, 1.5);
        assert!(plan.cues[0].repeat);
        assert!((plan.cues[0].seconds + 0.25).abs() < 0.00001);
        assert!((plan.cues[1].seconds - 1.75).abs() < 0.00001);
    }
    #[test]
    fn scene_switches_and_falls_back() {
        let p = Plan {
            image: Some("base.jpg".into()),
            cues: vec![
                Cue {
                    seconds: 0.,
                    path: "a.avi".into(),
                    kind: Kind::Video,
                    rate: 1.,
                    repeat: false,
                },
                Cue {
                    seconds: 2.,
                    path: "b.png".into(),
                    kind: Kind::Image,
                    rate: 1.,
                    repeat: false,
                },
                Cue {
                    seconds: 4.,
                    path: "c.mp4".into(),
                    kind: Kind::Video,
                    rate: 1.,
                    repeat: false,
                },
            ],
        };
        assert_eq!(p.scene(1., true), (Some(Path::new("base.jpg")), Some(0)));
        assert_eq!(p.scene(4., false), (Some(Path::new("b.png")), None));
        assert_eq!(p.scene(3., true), (Some(Path::new("b.png")), None));
        assert_eq!(p.scene(5., true), (Some(Path::new("b.png")), Some(2)));
    }
}
