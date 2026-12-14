use super::Topic;

const PRESENTATION:&str="  --fps N              Override paced FPS (0 unlimited, 1..1000)\n  --vsync | --no-vsync Override vertical sync";
const PLAY:&str="  --chart N            Chart index (default 0)\n  --rate N             Rate (0.5..2, default 1)\n  --music FILE         Override chart music\n  --buffer N           Audio buffer (32..8192 frames)\n  --offset-ms N        Timing offset (-500..500 ms)\n  --xmod N             X-mod multiplier (0.25..10)\n  --autoplay           Assisted playback\n  --exit-on-complete   Quit on completion";
const CAPTURE:&str="  --output DIR         Capture output directory\n  --seconds N          Stop after N seconds (0 < N <= 3600); omit for manual exit";
pub(super) fn print(topic:Topic){
    match topic{
        Topic::Root=>println!("Quatrill {}\nA lightweight 4-key rhythm game.\n\nUsage: quatrill [OPTIONS]\n       quatrill <COMMAND> [OPTIONS]\n\nCommands:\n  play       Play a simfile directly\n  charts     List charts in a simfile\n  analytics  Inspect or rebuild local analytics\n  dev        Developer and benchmark tools\n\nLibrary options:\n  --songs DIR          Add a Songs directory (repeatable)\n  --library-db FILE    Library database path\n{PRESENTATION}\n  -h, --help           Print help\n  -V, --version        Print version\n\nRun quatrill <COMMAND> --help for details.",env!("CARGO_PKG_VERSION")),
        Topic::Play=>println!("Usage: quatrill play FILE [OPTIONS]\n{PLAY}\n{PRESENTATION}\nNo personal scores or library scan. F2 retry, F3 pause, Esc quit."),
        Topic::Charts=>println!("Usage: quatrill charts FILE\nList chart indices and metadata without SDL or audio."),
        Topic::Analytics=>println!("Usage: quatrill analytics <summary|backfill> TARGET [OPTIONS]\nUse analytics summary --help or analytics backfill --help."),
        Topic::Summary=>println!("Usage: quatrill analytics summary <activity|patterns|timing|progression>\n  --library-db FILE    Activity only: library database path\nMay initialize local score storage; does not backfill."),
        Topic::Backfill=>println!("Usage: quatrill analytics backfill <patterns|timing|all> [--library-db FILE]\nAll uses one analysis pipeline and reports independent outcomes."),
        Topic::Dev=>println!("Usage: quatrill dev <lab|capture> [OPTIONS]\nUse dev lab --help or dev capture --help."),
        Topic::Lab=>println!("Usage: quatrill dev lab [OPTIONS]\n  --simfile FILE       Diagnostic chart; omit for synthetic scene\n  --idle               Synthetic idle rendering\n  --audio              Synthetic metronome\n{PLAY}\n{PRESENTATION}\n{CAPTURE}\nChart options require --simfile; synthetic audio buffer/rate require --audio or --music. Output is optional."),
        Topic::Capture=>println!("Usage: quatrill dev capture <renderer|gameplay|audio> [OPTIONS]\nUse dev capture <kind> --help."),
        Topic::Renderer=>println!("Usage: quatrill dev capture renderer --output DIR [OPTIONS]\n  --idle               Synthetic idle rendering\n{CAPTURE}\n{PRESENTATION}"),
        Topic::Gameplay=>println!("Usage: quatrill dev capture gameplay FILE --output DIR [OPTIONS]\n{PLAY}\n{CAPTURE}\n{PRESENTATION}\n  --capture-options FILE  Options TOML (requires --autoplay)"),
        Topic::Audio=>println!("Usage: quatrill dev capture audio --output DIR [OPTIONS]\n  --music FILE         Use audio file instead of metronome\n  --buffer N           Buffer frames (32..8192)\n  --rate N             Rate (0.5..2)\n{CAPTURE}\n{PRESENTATION}"),
    }
}
