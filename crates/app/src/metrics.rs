use std::{
    collections::VecDeque,
    fs::File,
    io::{self, BufWriter, Write},
    path::Path,
};

#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    pub elapsed_ms: f64,
    pub interval_ms: f64,
    pub work_ms: f64,
    pub present_ms: f64,
    pub note_render_ms: Option<f64>,
}

#[derive(Debug, Default)]
pub struct Metrics {
    recent: VecDeque<Frame>,
    pub captured: Vec<Frame>,
    pub input_events: Vec<(u64, u64, usize, bool)>,
    pub dropped_frames: usize,
    pub dropped_inputs: usize,
}

impl Metrics {
    pub fn push(&mut self, frame: Frame, capture: bool) {
        // Ten seconds of continuous application frame intervals, with a hard bound
        // even for an uncapped renderer. Invalid first/idle intervals are omitted.
        if frame.interval_ms > 0.0 {
            while self
                .recent
                .front()
                .is_some_and(|f| frame.elapsed_ms - f.elapsed_ms >= 10_000.0)
            {
                self.recent.pop_front();
            }
            if self.recent.len() >= 10_000 {
                self.recent.pop_front();
            }
            self.recent.push_back(frame);
        }
        if capture {
            if self.captured.len() < 120_000 {
                self.captured.push(frame);
            } else {
                self.dropped_frames += 1;
            }
        }
    }
    pub fn input(&mut self, event: u64, received: u64, lane: usize, down: bool, capture: bool) {
        if capture {
            if self.input_events.len() < 100_000 {
                self.input_events.push((event, received, lane, down));
            } else {
                self.dropped_inputs += 1;
            }
        }
    }
    pub fn clear_recent(&mut self) {
        self.recent.clear();
    }
    pub fn summary(&self) -> (f64, f64, f64, f64) {
        let mut values: Vec<f64> = self
            .recent
            .iter()
            .map(|x| x.interval_ms)
            .filter(|x| *x > 0.0)
            .collect();
        if values.is_empty() {
            return (0.0, 0.0, 0.0, 0.0);
        }
        let mean = values.iter().sum::<f64>() / values.len() as f64;
        values.sort_by(f64::total_cmp);
        let quantile =
            |p: f64| values[((values.len() as f64 * p).ceil() as usize).saturating_sub(1)];
        (1000.0 / mean, quantile(0.5), quantile(0.95), quantile(0.99))
    }
    pub fn overlay(&self, target_ms: Option<f64>) -> OverlayStats {
        let (fps, _, p95, p99) = self.summary();
        let n = self.recent.len();
        if n == 0 {
            return OverlayStats::default();
        }
        let threshold = target_ms.map(|v| v * 1.5);
        OverlayStats {
            fps,
            p95,
            p99,
            samples: n,
            mean_work: self.recent.iter().map(|f| f.work_ms).sum::<f64>() / n as f64,
            mean_present: self.recent.iter().map(|f| f.present_ms).sum::<f64>() / n as f64,
            max: self
                .recent
                .iter()
                .map(|f| f.interval_ms)
                .fold(0.0, f64::max),
            long: threshold.map(|v| self.recent.iter().filter(|f| f.interval_ms >= v).count()),
            history: self
                .recent
                .iter()
                .skip(n.saturating_sub(120))
                .map(|f| f.interval_ms)
                .collect(),
        }
    }
    pub fn write(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let mut f = BufWriter::new(File::create(dir.join("frames.csv"))?);
        writeln!(
            f,
            "elapsed_ms,interval_ms,work_ms,present_ms,note_render_ms"
        )?;
        for x in &self.captured {
            write!(
                f,
                "{:.6},{:.6},{:.6},{:.6},",
                x.elapsed_ms, x.interval_ms, x.work_ms, x.present_ms
            )?;
            if let Some(ms) = x.note_render_ms {
                write!(f, "{ms:.6}")?;
            }
            writeln!(f)?;
        }
        f.flush()?;
        let mut f = BufWriter::new(File::create(dir.join("inputs.csv"))?);
        writeln!(f, "event_ns,received_ns,lane,down")?;
        for (e, r, l, d) in &self.input_events {
            writeln!(f, "{e},{r},{l},{}", u8::from(*d))?;
        }
        f.flush()?;
        std::fs::write(
            dir.join("capture.txt"),
            format!(
                "dropped_frames={}\ndropped_inputs={}\n",
                self.dropped_frames, self.dropped_inputs
            ),
        )
    }
}

#[derive(Debug, Default)]
pub struct OverlayStats {
    pub fps: f64,
    pub p95: f64,
    pub p99: f64,
    pub samples: usize,
    pub mean_work: f64,
    pub mean_present: f64,
    pub max: f64,
    pub long: Option<usize>,
    pub history: Vec<f64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlay_window_and_threshold() {
        let mut m = Metrics::default();
        for (elapsed_ms, interval_ms) in [
            (0.0, 16.0),
            (1000.0, 16.0),
            (10_000.0, 33.0),
            (10_500.0, 0.0),
        ] {
            m.push(
                Frame {
                    elapsed_ms,
                    interval_ms,
                    ..Frame::default()
                },
                true,
            );
        }
        let s = m.overlay(Some(1000.0 / 60.0));
        assert_eq!(s.samples, 2);
        assert_eq!(s.long, Some(1));
        assert_eq!(s.max, 33.0);
        assert_eq!(m.captured.len(), 4);
        m.clear_recent();
        assert_eq!(m.overlay(None).samples, 0);
    }
    #[test]
    fn percentiles() {
        let mut m = Metrics::default();
        for i in 1..=100 {
            m.push(
                Frame {
                    interval_ms: i as f64,
                    ..Frame::default()
                },
                true,
            );
        }
        let (_, p50, p95, p99) = m.summary();
        assert_eq!((p50, p95, p99), (50.0, 95.0, 99.0));
        assert_eq!(m.captured.len(), 100);
    }
}
