use super::Topic;
use crate::terminal::{self, Palette, Style};
use std::fmt::Write;

const PRESENTATION: &str = "  --fps N              Override paced FPS (0 unlimited, 1..1000)\n  --vsync | --no-vsync  Override vertical sync";
const PLAY: &str = "  --chart N            Chart index (default 0)\n  --rate N             Rate (0.5..2, default 1)\n  --music FILE         Override chart music\n  --buffer N           Audio buffer (32..8192 frames)\n  --offset-ms N        Timing offset (-500..500 ms)\n  --xmod N             X-mod multiplier (0.25..10)\n  --autoplay           Assisted playback\n  --exit-on-complete   Quit on completion";
const CAPTURE: &str = "  --output DIR         Capture output directory\n  --seconds N          Stop after N seconds (0 < N <= 3600); omit for manual exit";
fn text(topic: Topic) -> String {
    match topic{
        Topic::Root=>format!("Quatrill {}\nA lightweight 4-key rhythm game.\n\nUsage: quatrill [--color MODE] [OPTIONS]\n       quatrill [--color MODE] <COMMAND> [OPTIONS]\n\nCommands:\n  play       Play a simfile directly\n  charts     List charts in a simfile\n  analytics  Inspect or rebuild local analytics\n  dev        Developer and benchmark tools\n\nGlobal option (before command):\n  --color MODE         auto (default), always, never\n\nLibrary options:\n  --songs DIR          Add a Songs directory (repeatable)\n  --library-db FILE    Library database path\n{PRESENTATION}\n  -h, --help           Print help\n  -V, --version        Print version\n\nRun quatrill <COMMAND> --help for details.",env!("CARGO_PKG_VERSION")),
        Topic::Play=>format!("Usage: quatrill play FILE [OPTIONS]\n{PLAY}\n{PRESENTATION}\nNo personal scores or library scan. F2 retry, F3 pause, Esc quit."),
        Topic::Charts=>"Usage: quatrill charts FILE\nList chart indices and metadata without SDL or audio.".to_owned(),
        Topic::Analytics=>"Usage: quatrill analytics <summary|backfill> TARGET [OPTIONS]\nUse analytics summary --help or analytics backfill --help.".to_owned(),
        Topic::Summary=>"Usage: quatrill analytics summary <activity|patterns|timing|progression>\n  --library-db FILE    Activity only: library database path\nMay initialize local score storage; does not backfill.".to_owned(),
        Topic::Backfill=>"Usage: quatrill analytics backfill <patterns|timing|all> [--library-db FILE]\nAll uses one analysis pipeline and reports independent outcomes.".to_owned(),
        Topic::Dev=>"Usage: quatrill dev <lab|capture|scenario|scale|media-check> [OPTIONS]\nUse dev <command> --help.".to_owned(),
        Topic::MediaCheck=>"Usage: quatrill dev media-check DIR [--expect-ffmpeg PATH]\nCheck tests/fixtures/media with the production decoder, without opening audio or video devices.".into(),
        Topic::Scenario=>"Usage: quatrill dev scenario WORKSPACE CYCLES IDLE_SECONDS\nIsolated benchmark workspace only; prefer tools/benchmark.sh.".into(),
        Topic::Scale=>"Usage: quatrill dev scale COUNT NEW_DB\nSynthetic production search and score-query benchmark (1000/10000/50000).".into(),
        Topic::Lab=>format!("Usage: quatrill dev lab [OPTIONS]\n  --simfile FILE       Diagnostic chart; omit for synthetic scene\n  --idle               Synthetic idle rendering\n  --audio              Synthetic metronome\n{PLAY}\n{PRESENTATION}\n{CAPTURE}\nChart options require --simfile; synthetic audio buffer/rate require --audio or --music. Output is optional."),
        Topic::Capture=>"Usage: quatrill dev capture <renderer|gameplay|audio> [OPTIONS]\nUse dev capture <kind> --help.".to_owned(),
        Topic::Renderer=>format!("Usage: quatrill dev capture renderer --output DIR [OPTIONS]\n  --idle               Synthetic idle rendering\n{CAPTURE}\n{PRESENTATION}"),
        Topic::Gameplay=>format!("Usage: quatrill dev capture gameplay FILE --output DIR [OPTIONS]\n{PLAY}\n{CAPTURE}\n{PRESENTATION}\n  --capture-options FILE  Options TOML (requires --autoplay)\n  --unattended          Ignore focus-loss pause (requires timed autoplay)"),
        Topic::Audio=>format!("Usage: quatrill dev capture audio --output DIR [OPTIONS]\n  --music FILE         Use audio file instead of metronome\n  --buffer N           Buffer frames (32..8192)\n  --rate N             Rate (0.5..2)\n{CAPTURE}\n{PRESENTATION}"),
    }
}

// Help is static, human-readable text. Style only its known structural roles;
// keep spacing identical in both colored and plain output.
fn render(topic: Topic, palette: Palette) -> String {
    let text = text(topic);
    let mut output = String::new();
    for (index, line) in text.lines().enumerate() {
        if index != 0 {
            output.push('\n');
        }
        if let Some(version) = line.strip_prefix("Quatrill ") {
            let _ = write!(
                output,
                "{} {}",
                palette.paint(Style::Heading, "Quatrill"),
                palette.paint(Style::Muted, version)
            );
        } else if let Some(usage) = line.strip_prefix("Usage:") {
            let _ = write!(output, "{}{usage}", palette.paint(Style::Heading, "Usage:"));
        } else if matches!(
            line,
            "Commands:" | "Library options:" | "Global option (before command):"
        ) {
            let _ = write!(output, "{}", palette.paint(Style::Heading, line));
        } else if let Some(row) = line.strip_prefix("  ") {
            if let Some((name, description)) = row.split_once("  ") {
                let style = if name.starts_with('-') {
                    Some(Style::Option)
                } else if matches!(name, "play" | "charts" | "analytics" | "dev") {
                    Some(Style::Command)
                } else {
                    None
                };
                if let Some(style) = style {
                    let _ = write!(output, "  {}  {description}", palette.paint(style, name));
                    continue;
                }
            }
            output.push_str(line);
        } else {
            output.push_str(line);
        }
    }
    output
}
pub(super) fn print(topic: Topic) {
    println!("{}", render(topic, terminal::stdout()));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plain_help_keeps_layout_and_global_option() {
        for topic in [
            Topic::Root,
            Topic::Play,
            Topic::Charts,
            Topic::Analytics,
            Topic::Summary,
            Topic::Backfill,
            Topic::Dev,
            Topic::MediaCheck,
            Topic::Lab,
            Topic::Capture,
            Topic::Renderer,
            Topic::Gameplay,
            Topic::Audio,
        ] {
            assert_eq!(render(topic, Palette::default()), text(topic));
        }
        assert!(text(Topic::Root).contains("--color MODE"));
    }
}
