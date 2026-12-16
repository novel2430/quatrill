//! The disk schema is deliberately separate from the existing runtime Preferences.
//! Config contains user choices; State contains data maintained by the application.
use super::Preferences;
use crate::{
    feedback::Sound,
    render::Style,
    ui::{
        gameplay::{Coloring, Hud, Options},
        navigation::preferences::Preferences as Navigation,
    },
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

#[derive(Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Appearance {
    theme: String,
}
impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: "fog".into(),
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Profile {
    // Omission preserves the legacy imported avatar; an explicitly empty
    // path selects the default wordmark.
    avatar: Option<PathBuf>,
}

#[derive(Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Library {
    songs_dirs: Option<Vec<PathBuf>>,
    preview: bool,
}
impl Default for Library {
    fn default() -> Self {
        Self {
            songs_dirs: None,
            preview: true,
        }
    }
}

// Keep navigation's existing defaults, but reject unknown config keys.
#[derive(Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct NavigationConfig {
    vim: bool,
    indicator: bool,
}
impl Default for NavigationConfig {
    fn default() -> Self {
        let n = Navigation::default();
        Self {
            vim: n.vim,
            indicator: n.indicator,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Controls {
    keys: [String; 4],
}
impl Default for Controls {
    fn default() -> Self {
        Self::from(&Options::default())
    }
}
impl From<&Options> for Controls {
    fn from(o: &Options) -> Self {
        Self {
            keys: o.keys.clone(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct NoteField {
    style: Style,
    coloring: Coloring,
    reverse: bool,
    speed: f32,
    xmod: bool,
    x_multiplier: f32,
    width: f32,
    opacity: f32,
    #[serde(with = "colors")]
    lane_colors: [[u8; 3]; 4],
    #[serde(with = "colors")]
    beat_colors: [[u8; 3]; 5],
}
impl Default for NoteField {
    fn default() -> Self {
        Self::from(&Options::default())
    }
}
impl From<&Options> for NoteField {
    fn from(o: &Options) -> Self {
        Self {
            style: o.style,
            coloring: o.coloring,
            reverse: o.reverse,
            speed: o.speed,
            xmod: o.xmod,
            x_multiplier: o.x_multiplier,
            width: o.width,
            opacity: o.opacity,
            lane_colors: o.lane_colors,
            beat_colors: o.beat_colors,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct HudConfig {
    style: Hud,
    animation: bool,
}
impl Default for HudConfig {
    fn default() -> Self {
        Self::from(&Options::default())
    }
}
impl From<&Options> for HudConfig {
    fn from(o: &Options) -> Self {
        Self {
            style: o.hud,
            animation: o.hud_animation,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Feedback {
    visual_intensity: f32,
    dynamic: bool,
    hit_sound: Sound,
    hit_volume: f32,
}
impl Default for Feedback {
    fn default() -> Self {
        Self::from(&Options::default())
    }
}
impl From<&Options> for Feedback {
    fn from(o: &Options) -> Self {
        Self {
            visual_intensity: o.visual_intensity,
            dynamic: o.dynamic_feedback,
            hit_sound: o.hit_sound,
            hit_volume: o.hit_volume,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Audio {
    music_volume: f32,
}
impl Default for Audio {
    fn default() -> Self {
        Self::from(&Options::default())
    }
}
impl From<&Options> for Audio {
    fn from(o: &Options) -> Self {
        Self {
            music_volume: o.music_volume,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Display {
    background_video: bool,
    background_brightness: f32,
    vsync: bool,
    fps_limit: u32,
}
impl Default for Display {
    fn default() -> Self {
        Self::from(&Options::default())
    }
}
impl From<&Options> for Display {
    fn from(o: &Options) -> Self {
        Self {
            background_video: o.background_video,
            background_brightness: o.background_brightness,
            vsync: o.vsync,
            fps_limit: o.fps_limit,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Timing {
    offset_ms: f64,
    visual_offset_ms: f64,
}
impl Default for Timing {
    fn default() -> Self {
        Self::from(&Options::default())
    }
}
impl From<&Options> for Timing {
    fn from(o: &Options) -> Self {
        Self {
            offset_ms: o.offset_ms,
            visual_offset_ms: o.visual_offset_ms,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Config {
    appearance: Appearance,
    profile: Profile,
    library: Library,
    navigation: NavigationConfig,
    controls: Controls,
    notefield: NoteField,
    hud: HudConfig,
    feedback: Feedback,
    audio: Audio,
    display: Display,
    timing: Timing,
}
impl Config {
    fn validate(&self) -> Result<(), String> {
        if self
            .library
            .songs_dirs
            .as_ref()
            .is_some_and(|dirs| dirs.iter().any(|p| !p.is_absolute()))
        {
            return Err("library.songs_dirs requires absolute paths".into());
        }
        Ok(())
    }
    fn from_prefs(p: &Preferences) -> Self {
        Self {
            appearance: Appearance {
                theme: p.theme.clone(),
            },
            profile: Profile {
                avatar: p.avatar.clone(),
            },
            library: Library {
                songs_dirs: p.songs_dirs.clone(),
                preview: p.preview,
            },
            navigation: NavigationConfig {
                vim: p.navigation.vim,
                indicator: p.navigation.indicator,
            },
            controls: Controls::from(&p.gameplay),
            notefield: NoteField::from(&p.gameplay),
            hud: HudConfig::from(&p.gameplay),
            feedback: Feedback::from(&p.gameplay),
            audio: Audio::from(&p.gameplay),
            display: Display::from(&p.gameplay),
            timing: Timing::from(&p.gameplay),
        }
    }
    fn apply(self, p: &mut Preferences) {
        p.theme = self.appearance.theme;
        p.avatar = self.profile.avatar;
        p.songs_dirs = self.library.songs_dirs;
        p.preview = self.library.preview;
        p.navigation = Navigation {
            vim: self.navigation.vim,
            indicator: self.navigation.indicator,
        };
        let o = &mut p.gameplay;
        o.keys = self.controls.keys;
        o.style = self.notefield.style;
        o.coloring = self.notefield.coloring;
        o.reverse = self.notefield.reverse;
        o.speed = self.notefield.speed;
        o.xmod = self.notefield.xmod;
        o.x_multiplier = self.notefield.x_multiplier;
        o.width = self.notefield.width;
        o.opacity = self.notefield.opacity;
        o.lane_colors = self.notefield.lane_colors;
        o.beat_colors = self.notefield.beat_colors;
        o.hud = self.hud.style;
        o.hud_animation = self.hud.animation;
        o.visual_intensity = self.feedback.visual_intensity;
        o.dynamic_feedback = self.feedback.dynamic;
        o.hit_sound = self.feedback.hit_sound;
        o.hit_volume = self.feedback.hit_volume;
        o.music_volume = self.audio.music_volume;
        o.background_video = self.display.background_video;
        o.background_brightness = self.display.background_brightness;
        o.vsync = self.display.vsync;
        o.fps_limit = self.display.fps_limit;
        o.offset_ms = self.timing.offset_ms;
        o.visual_offset_ms = self.timing.visual_offset_ms;
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct State {
    pack: String,
    root: Option<PathBuf>,
    scope: String,
    favorites: BTreeSet<String>,
    recent: Vec<String>,
    selected: Option<String>,
    pack_panel_width: Option<f32>,
    detail_panel_width: Option<f32>,
    song_offsets: BTreeMap<String, f64>,
}
impl State {
    fn from_prefs(p: &Preferences) -> Self {
        Self {
            pack: p.pack.clone(),
            root: p.root.clone(),
            scope: p.scope.clone(),
            favorites: p.favorites.clone(),
            recent: p.recent.clone(),
            selected: p.selected.clone(),
            pack_panel_width: p.pack_panel_width,
            detail_panel_width: p.detail_panel_width,
            song_offsets: p.song_offsets.clone(),
        }
    }
    fn apply(self, p: &mut Preferences) {
        p.pack = self.pack;
        p.root = self.root;
        p.scope = self.scope;
        p.favorites = self.favorites;
        p.recent = self.recent;
        p.selected = self.selected;
        p.pack_panel_width = self.pack_panel_width;
        p.detail_panel_width = self.detail_panel_width;
        p.song_offsets = self.song_offsets;
    }
}

mod colors {
    use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Input {
        Hex(String),
        Legacy([u8; 3]),
    }
    pub(super) fn parse(s: &str) -> Result<[u8; 3], String> {
        let hex = s.strip_prefix('#').ok_or("expected #RRGGBB")?;
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("expected #RRGGBB".into());
        }
        let n = u32::from_str_radix(hex, 16).map_err(|e| e.to_string())?;
        Ok([(n >> 16) as u8, (n >> 8) as u8, n as u8])
    }
    pub fn serialize<S: Serializer, const N: usize>(
        value: &[[u8; 3]; N],
        s: S,
    ) -> Result<S::Ok, S::Error> {
        value
            .iter()
            .map(|[r, g, b]| format!("#{r:02X}{g:02X}{b:02X}"))
            .collect::<Vec<_>>()
            .serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>, const N: usize>(
        d: D,
    ) -> Result<[[u8; 3]; N], D::Error> {
        let entries = Vec::<Input>::deserialize(d)?;
        if entries.len() != N {
            return Err(D::Error::custom(format!("expected {N} RGB colors")));
        }
        let mut out = [[0; 3]; N];
        for (dst, entry) in out.iter_mut().zip(entries) {
            *dst = match entry {
                Input::Hex(s) => parse(&s).map_err(D::Error::custom)?,
                Input::Legacy(rgb) => rgb,
            };
        }
        Ok(out)
    }
}

// Shared syntax with the existing custom theme parser; no change to rendering.
pub(in crate::ui) fn parse_rgb(s: &str) -> Result<[u8; 3], String> {
    colors::parse(s)
}

const CONFIG: &str = "config.toml";
const STATE: &str = "state.toml";
const LEGACY: &str = "library-ui.toml";

/// Distinguish an absent file from a broken symlink or other read error.
fn read(path: &Path) -> Result<Option<String>, String> {
    match fs::symlink_metadata(path) {
        Ok(_) => {
            let metadata = fs::metadata(path).map_err(|e| e.to_string())?;
            if !metadata.is_file() {
                return Err("expected a regular preferences file".into());
            }
            fs::read_to_string(path)
                .map(Some)
                .map_err(|e| e.to_string())
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// Write beside the destination, then publish atomically. For first creation,
/// hard_link fails rather than replacing a file created in the meantime.
/// Existing symlinks are resolved by the caller so the link is not replaced.
fn atomic_write(path: &Path, text: &str, creating: bool) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("invalid preferences path"))?;
    fs::create_dir_all(parent)?;
    let (tmp, mut file) = loop {
        let tmp = parent.join(format!(
            ".quatrill-write-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
        {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let result = (|| {
        if !creating {
            file.set_permissions(fs::metadata(path)?.permissions())?;
        }
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        if creating {
            fs::hard_link(&tmp, path)
        } else {
            fs::rename(&tmp, path)
        }
    })();
    // After rename the temporary name is gone. After hard_link remove it.
    let _ = fs::remove_file(&tmp);
    result
}

/// Only the persistence boundary tracks file snapshots, not a second runtime
/// configuration. The canonical serialization is used solely for dirty checks.
struct DiskFile {
    path: PathBuf,
    original: Option<String>,
    canonical: Option<String>,
    blocked: Option<String>,
}
impl DiskFile {
    fn new(path: PathBuf) -> Self {
        let mut f = Self {
            path,
            original: None,
            canonical: None,
            blocked: None,
        };
        match read(&f.path) {
            Ok(raw) => f.original = raw,
            Err(e) => f.blocked = Some(e),
        }
        f
    }
    fn missing(&self) -> bool {
        self.original.is_none() && self.blocked.is_none()
    }
    fn error(&self, e: &str) -> String {
        format!("{}: {e}", self.path.display())
    }
    fn load<T: for<'de> Deserialize<'de>>(&mut self) -> Option<T> {
        let raw = self.original.as_ref()?;
        match toml::from_str(raw) {
            Ok(value) => Some(value),
            Err(e) => {
                self.blocked = Some(e.to_string());
                None
            }
        }
    }
    fn initialize(&mut self, text: Result<String, String>) -> Result<(), String> {
        if let Some(e) = &self.blocked {
            return Err(self.error(e));
        }
        let text = text.map_err(|e| self.error(&e))?;
        if self.original.is_some() {
            self.canonical = Some(text);
            Ok(())
        } else {
            self.save(text)
        }
    }
    fn save(&mut self, text: String) -> Result<(), String> {
        if let Some(e) = &self.blocked {
            return Err(self.error(e));
        }
        if self.canonical.as_ref() == Some(&text) {
            return Ok(());
        }
        // No hot reload: protect manual edits made after startup. This is not
        // a multi-process transaction; simultaneous writers are unsupported.
        let current = read(&self.path).map_err(|e| self.error(&e))?;
        if current != self.original {
            let e = "file changed outside Quatrill; restart before saving";
            self.blocked = Some(e.into());
            return Err(self.error(e));
        }
        let creating = self.original.is_none();
        let target = if creating {
            self.path.clone()
        } else {
            fs::canonicalize(&self.path).map_err(|e| self.error(&e.to_string()))?
        };
        atomic_write(&target, &text, creating).map_err(|e| self.error(&e.to_string()))?;
        self.original = Some(text.clone());
        self.canonical = Some(text);
        Ok(())
    }
}

pub(in crate::ui) struct Store {
    config: DiskFile,
    state: DiskFile,
}
impl Store {
    /// Load each half independently. Legacy is read only for missing halves;
    /// existing new files always win, including invalid files (protected).
    /// Never modify or delete the legacy file: it is the migration backup.
    pub(in crate::ui) fn open(dir: &Path) -> (Self, Preferences, Vec<String>) {
        let mut store = Self {
            config: DiskFile::new(dir.join(CONFIG)),
            state: DiskFile::new(dir.join(STATE)),
        };
        let mut p = Preferences::default();
        let legacy = if store.config.missing() || store.state.missing() {
            read(&dir.join(LEGACY)).and_then(|s| {
                s.map(|s| toml::from_str::<Preferences>(&s).map_err(|e| e.to_string()))
                    .transpose()
            })
        } else {
            Ok(None)
        };
        let fallback = match &legacy {
            Ok(p) => p.as_ref(),
            Err(e) => {
                let message = format!("{LEGACY}: {e}; migration requires a valid legacy file");
                if store.config.missing() {
                    store.config.blocked = Some(message.clone());
                }
                if store.state.missing() {
                    store.state.blocked = Some(message);
                }
                None
            }
        };
        let config = if store.config.missing() {
            fallback.map(|p| {
                let mut c = Config::from_prefs(p);
                // Old CLI --songs accepted relative paths; resolve them as the
                // old process did rather than rejecting an otherwise valid migration.
                if let Some(dirs) = &mut c.library.songs_dirs {
                    for path in dirs {
                        if path.is_relative() {
                            *path = std::path::absolute(&*path).unwrap_or_else(|_| path.clone());
                        }
                    }
                }
                c
            })
        } else {
            store.config.load::<Config>()
        };
        let config = config.unwrap_or_default();
        match config.validate() {
            Ok(()) => config.apply(&mut p),
            Err(e) => {
                store.config.blocked = Some(e);
                Config::default().apply(&mut p);
            }
        }
        p.gameplay.normalize();
        let state = if store.state.missing() {
            fallback.map(State::from_prefs)
        } else {
            store.state.load::<State>()
        };
        state.unwrap_or_default().apply(&mut p);
        let mut notices = Vec::new();
        if let Err(e) = store.config.initialize(config_text(&p)) {
            notices.push(e);
        }
        if let Err(e) = store.state.initialize(state_text(&p)) {
            notices.push(e);
        }
        (store, p, notices)
    }
    pub(in crate::ui) fn save_config(&mut self, p: &Preferences) -> Result<(), String> {
        self.config.save(config_text(p)?)
    }
    pub(in crate::ui) fn save_state(&mut self, p: &Preferences) -> Result<(), String> {
        self.state.save(state_text(p)?)
    }
    #[cfg(test)]
    pub(in crate::ui) fn disabled() -> Self {
        let file = || DiskFile {
            path: PathBuf::new(),
            original: None,
            canonical: None,
            blocked: Some("test fixture".into()),
        };
        Self {
            config: file(),
            state: file(),
        }
    }
}
fn config_text(p: &Preferences) -> Result<String, String> {
    let c = Config::from_prefs(p);
    c.validate()?;
    toml::to_string_pretty(&c).map(|s| format!("# Quatrill user configuration. Manual edits take effect on next launch.\n# GUI changes may rewrite formatting and comments; see docs/Configuration.md.\n{s}")).map_err(|e| e.to_string())
}
fn state_text(p: &Preferences) -> Result<String, String> {
    toml::to_string_pretty(&State::from_prefs(p)).map(|s| format!("# Quatrill application state. Contains favorites and per-song offsets; keep a backup.\n{s}")).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests;
