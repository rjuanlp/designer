//! User preferences, stored as versioned JSON in the data directory.
//!
//! The file is small and rewritten whole through an atomic rename. A missing
//! file means defaults. A file that cannot be read, is not valid JSON or comes
//! from a newer version also yields defaults, together with the reason, so
//! the application can tell the user instead of failing to start.

use std::{
    fmt, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{
    arrangement::{Arrangements, KeptList, Mode},
    dsg::write_atomic,
    language::Language,
};

/// File name inside the data directory.
pub const FILE_NAME: &str = "preferences.json";
/// Schema version written by this build.
pub const VERSION: u32 = 1;
/// Most recent documents remembered.
pub const MAX_RECENT: usize = 10;

/// Interface theme.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    /// Dark theme, the default.
    #[default]
    Dark,
    /// Light theme.
    Light,
}

/// Color family of the interface. Each one is a palette of the logo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Accent {
    /// Plum, pink and amber; the default.
    #[default]
    Plum,
    /// Teal and coral.
    Sea,
    /// Raspberry.
    Raspberry,
    /// Cream with pink, under a light header.
    Cream,
    /// Pine green, clay and lake blue.
    Forest,
    /// Bright blue, orange and turquoise.
    Cobalt,
    /// Near-black blue with violet and cyan.
    Midnight,
    /// Grays without any tint.
    Graphite,
    /// Baked clay, olive and petrol.
    Clay,
    /// Pastel violet, under a light header.
    Lavender,
    /// Pale green, coral and violet, under a light header.
    Mint,
    /// Yellow, crimson and blue, under a light header.
    Lemon,
    /// Pale blue, orange and pink, under a light header.
    Sky,
    /// Pink, violet and turquoise, under a light header.
    Bubblegum,
    /// Orange, purple and red over violet neutrals.
    Sunset,
    /// Burgundy, gold and olive.
    Wine,
    /// Bright green, violet and cyan over night blue.
    Aurora,
    /// Ink on paper with red and blue, under a paper header.
    Ink,
}

impl Accent {
    /// Every family, in the order they are offered.
    pub const ALL: [Self; 18] = [
        Self::Plum,
        Self::Sea,
        Self::Raspberry,
        Self::Cream,
        Self::Forest,
        Self::Cobalt,
        Self::Midnight,
        Self::Graphite,
        Self::Clay,
        Self::Lavender,
        Self::Mint,
        Self::Lemon,
        Self::Sky,
        Self::Bubblegum,
        Self::Sunset,
        Self::Wine,
        Self::Aurora,
        Self::Ink,
    ];

    /// Stable name, the same one the preferences file uses.
    pub fn id(self) -> &'static str {
        match self {
            Self::Plum => "plum",
            Self::Sea => "sea",
            Self::Raspberry => "raspberry",
            Self::Cream => "cream",
            Self::Forest => "forest",
            Self::Cobalt => "cobalt",
            Self::Midnight => "midnight",
            Self::Graphite => "graphite",
            Self::Clay => "clay",
            Self::Lavender => "lavender",
            Self::Mint => "mint",
            Self::Lemon => "lemon",
            Self::Sky => "sky",
            Self::Bubblegum => "bubblegum",
            Self::Sunset => "sunset",
            Self::Wine => "wine",
            Self::Aurora => "aurora",
            Self::Ink => "ink",
        }
    }
}

/// Where the bar with the open projects is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectBar {
    /// At the left, with short names; the default.
    #[default]
    Side,
    /// Over the header, with whole names while they fit.
    Top,
}

/// The canvas edge the tool bar rests on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dock {
    /// Under the page, the default.
    #[default]
    Bottom,
    /// Over the page.
    Top,
    /// At the left, upright.
    Left,
    /// At the right, upright.
    Right,
    /// Anywhere over the canvas.
    Free,
}

/// Where the floating tool bar is: the position of its center as fractions
/// of the canvas, so it keeps its place when the window changes size.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolbarPlace {
    /// The edge it rests on. The coordinate across that edge is ignored.
    pub dock: Dock,
    /// Horizontal fraction, from 0 to 1.
    pub x: f32,
    /// Vertical fraction, from 0 to 1.
    pub y: f32,
}

impl Default for ToolbarPlace {
    fn default() -> Self {
        Self {
            dock: Dock::Bottom,
            x: 0.5,
            y: 0.5,
        }
    }
}

/// How the workspace around the canvas is laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Interface {
    /// Layers and properties at the sides; the default.
    #[default]
    ByHand,
    /// The canvas fills the window and everything floats over it.
    Clear,
    /// One part of the design at a time.
    Focus,
}

impl Interface {
    /// Every one, in the order they are offered.
    pub const ALL: [Self; 3] = [Self::ByHand, Self::Clear, Self::Focus];
}

/// A panel that floats over the canvas or is docked in the properties.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelKind {
    /// Saved colors and gradients.
    Colors,
    /// Saved text styles.
    Styles,
    /// Whole looks to give to other layers.
    Presets,
    /// Components of the document.
    Components,
    /// Images of the document.
    Images,
    /// Aligning and spacing.
    Align,
    /// Easing curves.
    Curves,
    /// The animation or the prototype, working.
    Live,
    /// The page in small.
    Map,
    /// What was done, by name.
    History,
    /// Position and size, taken out of the properties.
    Place,
    /// The text properties.
    Text,
    /// Automatic layout.
    Layout,
    /// How an image fills its box.
    Picture,
    /// The fill.
    Fill,
    /// The stroke.
    Stroke,
    /// Shadows and blurs.
    Effects,
    /// How a layer changes size with its parent.
    Resizing,
    /// Styles and component of the layer.
    Shared,
    /// The pages of the document.
    Pages,
    /// The tree of layers.
    Layers,
    /// The properties of what is selected.
    Properties,
    /// The timeline of the animation.
    Timeline,
    /// The states of the prototype.
    States,
    /// The interactions of what is selected.
    Interactions,
}

impl PanelKind {
    /// The ones of their own, in the order they are offered.
    pub const TOOLS: [Self; 10] = [
        Self::Colors,
        Self::Styles,
        Self::Presets,
        Self::Components,
        Self::Images,
        Self::Align,
        Self::Curves,
        Self::Live,
        Self::Map,
        Self::History,
    ];

    /// The ones that are sections of the properties, in their order there.
    pub const SECTIONS: [Self; 9] = [
        Self::Place,
        Self::Text,
        Self::Layout,
        Self::Picture,
        Self::Fill,
        Self::Stroke,
        Self::Effects,
        Self::Resizing,
        Self::Shared,
    ];

    /// The ones every arrangement has, open or closed.
    pub const MAIN: [Self; 6] = [
        Self::Pages,
        Self::States,
        Self::Layers,
        Self::Properties,
        Self::Interactions,
        Self::Timeline,
    ];

    /// Those that are opened and closed from the menu of panels.
    pub const LISTED: [Self; 16] = [
        Self::Pages,
        Self::States,
        Self::Layers,
        Self::Properties,
        Self::Interactions,
        Self::Timeline,
        Self::Colors,
        Self::Styles,
        Self::Presets,
        Self::Components,
        Self::Images,
        Self::Align,
        Self::Curves,
        Self::Live,
        Self::Map,
        Self::History,
    ];

    /// The panel of what is selected in a mode.
    pub fn properties(mode: Mode) -> Self {
        if mode == Mode::Prototype {
            Self::Interactions
        } else {
            Self::Properties
        }
    }

    /// Whether it is for a mode.
    pub fn belongs(self, mode: Mode) -> bool {
        match self {
            Self::Map | Self::History | Self::Layers => true,
            Self::Curves | Self::Timeline => mode == Mode::Animate,
            Self::States | Self::Interactions => mode == Mode::Prototype,
            Self::Live => mode != Mode::Design,
            Self::Pages | Self::Properties => mode != Mode::Prototype,
            _ => mode == Mode::Design,
        }
    }

    /// Whether it is a section of the properties.
    pub fn is_section(self) -> bool {
        Self::SECTIONS.contains(&self)
    }
}

/// An open panel, as it was kept before [`Arrangements`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PanelPlace {
    /// Which one.
    pub kind: PanelKind,
    /// Its left edge as a fraction of the room it has, from 0 to 1.
    #[serde(default)]
    pub x: f32,
    /// Its top edge, in logical pixels from the top of the canvas.
    #[serde(default)]
    pub y: f32,
    /// Docked in the properties, under this many of [`PanelKind::SECTIONS`].
    #[serde(default)]
    pub docked: Option<u8>,
    /// Whether only its title shows. Only while docked.
    #[serde(default)]
    pub folded: bool,
}

/// What a part of the quick wheel does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WheelItem {
    /// The frame tool.
    Frame,
    /// The rectangle tool.
    Rectangle,
    /// The ellipse tool.
    Ellipse,
    /// The text tool.
    Text,
    /// The pen.
    Pen,
    /// Insert an image.
    Image,
    /// Open a panel.
    Panel(PanelKind),
}

/// The wheel that opens while the right button is held.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wheel {
    /// Whether it opens at all.
    pub on: bool,
    /// Its parts, clockwise from the top.
    pub parts: Vec<Option<WheelItem>>,
}

impl Wheel {
    /// How many parts it can have.
    pub const SIZES: [usize; 3] = [4, 6, 8];

    /// Change how many parts it has, keeping the first ones.
    pub fn resize(&mut self, parts: usize) {
        self.parts.resize(parts, None);
    }

    /// Put something in a part, taking it from where it was.
    pub fn put(&mut self, part: usize, item: WheelItem) {
        for other in &mut self.parts {
            if *other == Some(item) {
                *other = None;
            }
        }
        if let Some(place) = self.parts.get_mut(part) {
            *place = Some(item);
        }
    }

    fn cleaned(mut self) -> Self {
        if !Self::SIZES.contains(&self.parts.len()) {
            self.parts = Self::default().parts;
        }
        for index in 0..self.parts.len() {
            if self.parts[index].is_some() && self.parts[..index].contains(&self.parts[index]) {
                self.parts[index] = None;
            }
        }
        self
    }
}

impl Default for Wheel {
    fn default() -> Self {
        use WheelItem::{Ellipse, Frame, Image, Pen, Rectangle, Text};
        Self {
            on: true,
            parts: [Frame, Rectangle, Ellipse, Text, Pen, Image]
                .map(Some)
                .to_vec(),
        }
    }
}

/// An easing curve kept for any document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedCurve {
    /// Name shown to the user.
    pub name: String,
    /// The curve.
    pub easing: designer_core::Easing,
}

/// Colors and looks kept for every document.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mine {
    /// Colors and gradients.
    pub colors: Vec<designer_core::ColorStyle>,
    /// Looks.
    pub presets: Vec<designer_core::Preset>,
    /// Easing curves.
    pub curves: Vec<SavedCurve>,
}

/// Size of the window when it is not maximized, in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowSize {
    /// Width in logical pixels.
    pub width: f32,
    /// Height in logical pixels.
    pub height: f32,
}

/// Panel sizes chosen by dragging, in logical pixels. A missing size means
/// the default one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelSizes {
    /// Height of the page list.
    pub pages: Option<f32>,
    /// Width of the layers panel.
    pub layers: Option<f32>,
    /// Width of the inspector.
    pub inspector: Option<f32>,
    /// Height of the expanded timeline.
    pub timeline: Option<f32>,
}

/// Everything Designer remembers between runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preferences {
    /// Schema version, [`VERSION`] when written by this build.
    pub version: u32,
    /// Interface theme.
    #[serde(default)]
    pub theme: Theme,
    /// Color family.
    #[serde(default)]
    pub accent: Accent,
    /// Language of the interface.
    #[serde(default)]
    pub language: Language,
    /// Position of the floating tool bar.
    #[serde(default)]
    pub toolbar: ToolbarPlace,
    /// Where the zoom controls were left, as fractions of the canvas; in the
    /// corner that is free if they never moved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zoom: Option<(f32, f32)>,
    /// Where the bar with the open projects is.
    #[serde(default)]
    pub project_bar: ProjectBar,
    /// Whether layers keep their proportions when they change size.
    #[serde(default)]
    pub proportional: bool,
    /// How the workspace is laid out.
    #[serde(default)]
    pub interface: Interface,
    /// Where the panels are.
    #[serde(default)]
    pub arrangements: Arrangements,
    /// The arrangements that the person kept with a name.
    #[serde(default)]
    pub kept_arrangements: KeptList,
    /// The open panels of an older file. Only read.
    #[serde(default, skip_serializing)]
    open_panels: Vec<PanelPlace>,
    /// The quick wheel.
    #[serde(default)]
    pub wheel: Wheel,
    /// What is kept for every document.
    #[serde(default)]
    pub mine: Mine,
    /// Whether the timeline starts expanded.
    #[serde(default)]
    pub timeline_open: bool,
    /// Last window size, if known.
    #[serde(default)]
    pub window_size: Option<WindowSize>,
    /// The panel sizes of an older file. Only read.
    #[serde(default, skip_serializing)]
    panels: PanelSizes,
    /// Recently opened or saved documents, most recent first.
    #[serde(default)]
    pub recent: Vec<PathBuf>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            version: VERSION,
            theme: Theme::Dark,
            accent: Accent::Plum,
            language: Language::Spanish,
            toolbar: ToolbarPlace::default(),
            zoom: None,
            project_bar: ProjectBar::default(),
            proportional: false,
            interface: Interface::default(),
            arrangements: Arrangements::default(),
            kept_arrangements: KeptList::default(),
            open_panels: Vec::new(),
            wheel: Wheel::default(),
            mine: Mine::default(),
            timeline_open: false,
            window_size: None,
            panels: PanelSizes::default(),
            recent: Vec::new(),
        }
    }
}

/// Why stored preferences were not used.
#[derive(Debug)]
pub enum PreferencesError {
    /// The file exists but could not be read.
    Io(io::Error),
    /// The file is not valid preferences JSON.
    Invalid(serde_json::Error),
    /// The file was written by a newer version of Designer.
    NewerVersion(u32),
}

impl fmt::Display for PreferencesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::Invalid(error) => write!(f, "invalid preferences: {error}"),
            Self::NewerVersion(version) => {
                write!(f, "preferences version {version} is newer than {VERSION}")
            }
        }
    }
}

impl std::error::Error for PreferencesError {}

/// Preferences read at start, with the reason defaults were used instead.
#[derive(Debug, Default)]
pub struct Loaded {
    /// The preferences to use.
    pub preferences: Preferences,
    /// Why the stored file was ignored, if it was.
    pub problem: Option<PreferencesError>,
}

impl Preferences {
    /// Path of the preferences file inside `data_dir`.
    pub fn path(data_dir: &Path) -> PathBuf {
        data_dir.join(FILE_NAME)
    }

    /// Read the preferences stored in `data_dir`. Never fails: problems are
    /// reported next to default values.
    pub fn load(data_dir: &Path) -> Loaded {
        let bytes = match std::fs::read(Self::path(data_dir)) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Loaded::default(),
            Err(error) => {
                return Loaded {
                    preferences: Self::default(),
                    problem: Some(PreferencesError::Io(error)),
                };
            }
        };
        match Self::from_json(&bytes) {
            Ok(preferences) => Loaded {
                preferences,
                problem: None,
            },
            Err(problem) => Loaded {
                preferences: Self::default(),
                problem: Some(problem),
            },
        }
    }

    /// Parse and clean stored preferences.
    pub fn from_json(bytes: &[u8]) -> Result<Self, PreferencesError> {
        let value: serde_json::Value =
            serde_json::from_slice(bytes).map_err(PreferencesError::Invalid)?;
        let arranged = value.get("arrangements").is_some();
        let mut preferences: Self =
            serde_json::from_value(value).map_err(PreferencesError::Invalid)?;
        if preferences.version > VERSION {
            return Err(PreferencesError::NewerVersion(preferences.version));
        }
        preferences.version = VERSION;
        preferences.window_size = preferences.window_size.filter(|size| {
            size.width.is_finite()
                && size.height.is_finite()
                && size.width > 0.0
                && size.height > 0.0
        });
        let open = std::mem::take(&mut preferences.open_panels);
        let sizes = std::mem::take(&mut preferences.panels);
        if !arranged {
            preferences.arrangements = Arrangements::from_old(&open, sizes);
        }
        preferences.wheel = preferences.wheel.cleaned();
        let recent = std::mem::take(&mut preferences.recent);
        for path in recent.into_iter().rev() {
            preferences.remember(&path);
        }
        Ok(preferences)
    }

    /// Write the preferences to `data_dir`, creating it if needed. The
    /// previous file is replaced atomically.
    pub fn save(&self, data_dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(data_dir)?;
        let mut bytes = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        bytes.push(b'\n');
        write_atomic(&Self::path(data_dir), &bytes)
    }

    /// Put `path` first in the recent documents, removing older mentions of
    /// the same file and keeping at most [`MAX_RECENT`] entries.
    pub fn remember(&mut self, path: &Path) {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
        self.forget(&path);
        self.recent.insert(0, path);
        self.recent.truncate(MAX_RECENT);
    }

    /// Remove `path` from the recent documents.
    pub fn forget(&mut self, path: &Path) {
        self.recent.retain(|entry| !same_file(entry, path));
    }
}

/// Whether two paths name the same file, ignoring letter case on Windows.
pub fn same_file(a: &Path, b: &Path) -> bool {
    let absolute = |path: &Path| std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    let (a, b) = (absolute(a), absolute(b));
    if cfg!(windows) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrangement::Stack;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "designer-preferences-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_missing_file_gives_defaults_without_a_problem() {
        let dir = scratch("missing");
        let loaded = Preferences::load(&dir);
        assert_eq!(loaded.preferences, Preferences::default());
        assert!(loaded.problem.is_none());
    }

    #[test]
    fn files_from_before_the_color_families_still_load() {
        let old: Preferences =
            serde_json::from_str(r#"{"version":1,"theme":"light"}"#).expect("loads");
        assert_eq!(old.theme, Theme::Light);
        assert_eq!(old.accent, Accent::Plum);
        assert_eq!(old.toolbar, ToolbarPlace::default());
        assert_eq!(old.project_bar, ProjectBar::Side);
    }

    #[test]
    fn panels_and_the_wheel_are_cleaned_when_read() {
        let read: Preferences = Preferences::from_json(
            br#"{"version":1,"components_open":true,
                "open_panels":[{"kind":"colors","y":20},{"kind":"colors","docked":3},{"kind":"fill"}],
                "wheel":{"parts":["pen",null,"pen",{"panel":"colors"}]}}"#,
        )
        .expect("loads");
        let own = read.arrangements.of(Interface::ByHand, Mode::Design);
        let kinds: Vec<_> = own.floating.iter().map(Stack::front).collect();
        assert_eq!(kinds, [Some(PanelKind::Colors), Some(PanelKind::Fill)]);
        assert!(own.docked.is_empty());
        let colors = Some(WheelItem::Panel(PanelKind::Colors));
        assert!(read.wheel.on);
        assert_eq!(read.wheel.parts, [Some(WheelItem::Pen), None, None, colors]);
        let odd = Preferences::from_json(br#"{"version":1,"wheel":{"on":false,"parts":[null]}}"#);
        let odd = odd.expect("loads").wheel;
        assert_eq!((odd.on, odd.parts), (false, Wheel::default().parts));
    }

    #[test]
    fn a_thing_is_only_once_in_the_wheel() {
        let mut wheel = Wheel::default();
        wheel.resize(8);
        wheel.put(7, WheelItem::Frame);
        assert_eq!(
            (wheel.parts[0], wheel.parts[7]),
            (None, Some(WheelItem::Frame))
        );
        wheel.resize(4);
        assert_eq!(wheel.parts.len(), 4);
        assert!(!wheel.parts.contains(&Some(WheelItem::Frame)));
    }

    #[test]
    fn color_families_are_stored_by_their_id() {
        for accent in Accent::ALL {
            let stored = serde_json::to_value(accent).expect("stored");
            assert_eq!(stored, accent.id());
        }
    }

    #[test]
    fn preferences_round_trip_through_the_data_directory() {
        let dir = scratch("round-trip");
        let mut preferences = Preferences {
            theme: Theme::Light,
            accent: Accent::Sea,
            toolbar: ToolbarPlace {
                dock: Dock::Free,
                x: 0.25,
                y: 0.75,
            },
            proportional: true,
            timeline_open: true,
            window_size: Some(WindowSize {
                width: 1280.0,
                height: 800.0,
            }),
            ..Preferences::default()
        };
        preferences.remember(Path::new("a.dsg"));
        preferences.save(&dir).expect("saved");
        let loaded = Preferences::load(&dir);
        assert!(loaded.problem.is_none());
        assert_eq!(loaded.preferences, preferences);
        // No temporary file is left behind.
        let names: Vec<_> = std::fs::read_dir(&dir)
            .expect("listed")
            .map(|entry| entry.expect("entry").file_name())
            .collect();
        assert_eq!(names, [FILE_NAME]);
        std::fs::remove_dir_all(&dir).expect("cleaned");
    }

    #[test]
    fn corrupt_or_newer_files_fall_back_to_defaults_and_say_why() {
        let dir = scratch("corrupt");
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(Preferences::path(&dir), b"{ not json").expect("written");
        let loaded = Preferences::load(&dir);
        assert_eq!(loaded.preferences, Preferences::default());
        assert!(matches!(loaded.problem, Some(PreferencesError::Invalid(_))));

        std::fs::write(Preferences::path(&dir), br#"{"version": 99}"#).expect("written");
        let loaded = Preferences::load(&dir);
        assert_eq!(loaded.preferences, Preferences::default());
        assert!(matches!(
            loaded.problem,
            Some(PreferencesError::NewerVersion(99))
        ));
        std::fs::remove_dir_all(&dir).expect("cleaned");
    }

    #[test]
    fn missing_fields_take_defaults_and_bad_sizes_are_dropped() {
        let preferences = Preferences::from_json(
            br#"{"version": 1, "window_size": {"width": -5, "height": 900}}"#,
        )
        .expect("valid");
        assert_eq!(preferences, Preferences::default());
    }

    #[test]
    fn recent_documents_are_unique_newest_first_and_bounded() {
        let mut preferences = Preferences::default();
        for index in 0..15 {
            preferences.remember(Path::new(&format!("doc{index}.dsg")));
        }
        preferences.remember(Path::new("doc12.dsg"));
        assert_eq!(preferences.recent.len(), MAX_RECENT);
        assert!(preferences.recent[0].ends_with("doc12.dsg"));
        assert!(preferences.recent[1].ends_with("doc14.dsg"));
        assert_eq!(
            preferences
                .recent
                .iter()
                .filter(|path| path.ends_with("doc12.dsg"))
                .count(),
            1
        );
        if cfg!(windows) {
            preferences.remember(Path::new("DOC14.DSG"));
            assert_eq!(preferences.recent.len(), MAX_RECENT);
        }
        preferences.forget(Path::new("doc12.dsg"));
        assert!(!preferences.recent.iter().any(|p| p.ends_with("doc12.dsg")));
    }

    #[test]
    fn stored_duplicates_are_collapsed_when_loading() {
        let preferences =
            Preferences::from_json(br#"{"version": 1, "recent": ["x.dsg", "y.dsg", "x.dsg"]}"#)
                .expect("valid");
        assert_eq!(preferences.recent.len(), 2);
        assert!(preferences.recent[0].ends_with("x.dsg"));
        assert!(preferences.recent[1].ends_with("y.dsg"));
    }
}
