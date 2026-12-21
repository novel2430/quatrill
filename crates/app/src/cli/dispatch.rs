use super::{AnalyticsCommand, Backfill, Command, Summary, help};
use crate::terminal::{self, Style as TermStyle};
use crate::{
    analytics,
    ui::runtime::{self, LaunchRequest},
    ui_canvas::EguiCanvas,
};
use egui_sdl3::sdl3;
use quatrill_content::Simfile;

pub(crate) fn run(command: Command) -> Result<(), String> {
    match command {
        Command::Help(topic) => {
            help::print(topic);
            Ok(())
        }
        Command::Version => {
            println!(
                "{} {}",
                terminal::stdout().paint(TermStyle::Heading, "quatrill"),
                env!("CARGO_PKG_VERSION")
            );
            Ok(())
        }
        Command::MediaCheck(dir, expected) => super::media_check::run(&dir, expected.as_deref()),
        Command::Charts(path) => {
            let f = Simfile::open(&path)?;
            for c in f.charts()? {
                println!(
                    "{} | {} | {} | {}",
                    c.index, c.difficulty, c.meter, c.description
                );
            }
            Ok(())
        }
        Command::Analytics(command) => match command {
            AnalyticsCommand::Summary(kind, db) => match kind {
                Summary::Activity => analytics::summary(db),
                Summary::Patterns => analytics::patterns::cli(None, false),
                Summary::Timing => analytics::timing::cli(None, false),
                Summary::Progression => analytics::progression::cli(),
            },
            AnalyticsCommand::Backfill(kind, db) => match kind {
                Backfill::Patterns => analytics::patterns::cli(db, true),
                Backfill::Timing => analytics::timing::cli(db, true),
                Backfill::All => analytics::backfill_all(db),
            },
        },
        Command::Scale(count, db) => crate::ui::model::benchmark_scale(count, &db),
        Command::Launch(request) => launch(request),
    }
}
fn launch(request: LaunchRequest) -> Result<(), String> {
    let started = std::time::Instant::now();
    // SDL/renderer initialization can populate the isolated XDG cache.
    // Check freshness before any graphics initialization.
    if let LaunchRequest::Library(r) = &request {
        if let Some(scenario) = &r.scenario {
            scenario.validate_before_sdl()?;
        }
    }
    let sdl = sdl3::init().map_err(|e| e.to_string())?;
    let video = sdl.video().map_err(|e| e.to_string())?;
    let window = video
        .window("Quatrill", 1200, 760)
        .position_centered()
        .resizable()
        .high_pixel_density()
        .build()
        .map_err(|e| e.to_string())?;
    let mut g = EguiCanvas::new(window);
    let mut events = sdl.event_pump().map_err(|e| e.to_string())?;
    let driver = video.current_video_driver().to_string();
    runtime::run(request, &mut g, &mut events, &driver, started)
}
