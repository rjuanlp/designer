#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Designer application shell.
//!
//! Navigation, panels, themes and a Vello canvas on which frames, rectangles
//! and ellipses can be drawn, moved and deleted, with undo/redo and `.dsg`
//! files. The timeline supports basic keyframe editing and playback. Property
//! editing uses single-line input fields. Windows MCP clients can attach to the
//! live session over a local named pipe or run a separate locked headless session.
//! AccessKit exposes navigation and screen controls; manual screen-reader
//! validation remains pending. Per-control bounds are not supplied.
//!
//! Launch options, mainly for capturing interface states:
//! `--size 1440x900`, `--screen design|animate|preview|documents|import|settings`,
//! `--page N` (zero-based), `--select NODE_ID`, `--panel layers|canvas|inspector`,
//! `--timeline` (the same as `--screen animate`), `--light`, `--open FILE.dsg`.
//! Without `--screen`, `--timeline`, `--open` or `--benchmark` the last document
//! opens with the documents window over it.
//!
//! Hardware benchmark: `--benchmark LAYERS [--frames N] [--zoom PERCENT] [--report FILE.json]`
//! opens a generated scene, pans it for N measured frames, writes the report
//! and quits. See `benchmark.rs`.

#[cfg(any(windows, test))]
mod arrange;
#[cfg(windows)]
mod brand;
#[cfg(any(windows, test))]
mod color_space;
mod easing_editor;
mod icons;
mod inspector;
mod layers;
mod path_edit;
mod prototype_preview;
mod route;
mod stage;
mod strings;
#[cfg(any(windows, test))]
mod text_edit;
pub mod text_field;
#[cfg(any(windows, test))]
mod text_measurer;
mod theme;
#[cfg(any(windows, test))]
mod timeline;
#[cfg(any(windows, test))]
mod transform;

#[cfg(windows)]
mod accessibility;
#[cfg(windows)]
mod benchmark;
#[cfg(windows)]
mod bridge;
#[cfg(windows)]
mod canvas;
#[cfg(windows)]
mod canvas_layers;
#[cfg(windows)]
mod crash;
#[cfg(windows)]
mod engine;
#[cfg(windows)]
mod image_insert;
#[cfg(windows)]
mod motion;
#[cfg(windows)]
mod shell;

use strings::{Dialog, NarrowPanel, Screen};
use theme::metrics;

/// Frames measured when `--frames` is not given.
pub const DEFAULT_BENCHMARK_FRAMES: u32 = 600;
/// Largest `--frames` accepted.
pub const MAX_BENCHMARK_FRAMES: u32 = 100_000;

/// A hardware benchmark run requested with `--benchmark`.
#[derive(Clone, Debug, PartialEq)]
pub struct BenchmarkOptions {
    /// Layers in the generated scene.
    pub layers: usize,
    /// Frames measured after the warm-up.
    pub frames: u32,
    /// Zoom of the canvas in percent, instead of showing the whole scene.
    pub zoom: Option<f64>,
    /// Where the JSON report is written.
    pub report: std::path::PathBuf,
}

/// Initial interface state requested on the command line.
#[derive(Clone, Debug, PartialEq)]
pub struct LaunchOptions {
    /// Initial window size in logical pixels.
    pub size: (f32, f32),
    /// Whether `--size` explicitly supplied the initial size.
    pub size_explicit: bool,
    /// Mode shown first. Without one it is the last used.
    pub screen: Option<Screen>,
    /// Window shown over the workspace.
    pub dialog: Option<Dialog>,
    /// Zero-based index of the page shown first.
    pub page: usize,
    /// Node selected at start, if it exists on that page.
    pub select: Option<u64>,
    /// Panel shown first in the narrow layout.
    pub panel: NarrowPanel,
    /// Start with the light theme.
    pub light: bool,
    /// Document file opened at start instead of the sample document.
    pub open: Option<std::path::PathBuf>,
    /// Run the hardware benchmark instead of opening a document.
    pub benchmark: Option<BenchmarkOptions>,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            size: (metrics::WINDOW_WIDTH, metrics::WINDOW_HEIGHT),
            size_explicit: false,
            screen: None,
            dialog: None,
            page: 0,
            select: None,
            panel: NarrowPanel::Canvas,
            light: false,
            open: None,
            benchmark: None,
        }
    }
}

impl LaunchOptions {
    /// Whether nothing in particular was asked for, so the application starts
    /// with the last document and the documents window.
    pub fn plain(&self) -> bool {
        self.screen.is_none()
            && self.dialog.is_none()
            && self.open.is_none()
            && self.benchmark.is_none()
    }

    /// Whether the application may do this in a window of the one that is
    /// running already, instead of starting again.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn can_join(&self) -> bool {
        let plain = Self {
            open: self.open.clone(),
            ..Self::default()
        };
        *self == plain
    }
}

/// Parse launch options. Every problem is reported instead of ignored.
pub fn parse_options(arguments: impl IntoIterator<Item = String>) -> Result<LaunchOptions, String> {
    let mut options = LaunchOptions::default();
    let (mut layers, mut frames, mut zoom, mut report) = (None, None, None, None);
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        let mut value = |name: &str| {
            arguments
                .next()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match argument.as_str() {
            "--timeline" => options.screen = Some(Screen::Animate),
            "--light" => options.light = true,
            "--open" => options.open = Some(value("--open")?.into()),
            "--benchmark" => {
                let text = value("--benchmark")?;
                let max = designer_core::benchmark::MAX_LAYERS;
                let min = designer_core::benchmark::LAYERS_PER_CARD;
                layers = Some(
                    text.parse::<usize>()
                        .ok()
                        .filter(|n| (min..=max).contains(n))
                        .ok_or_else(|| {
                            format!("--benchmark needs {min} to {max} layers, got {text}")
                        })?,
                );
            }
            "--frames" => {
                let text = value("--frames")?;
                frames = Some(
                    text.parse::<u32>()
                        .ok()
                        .filter(|n| (1..=MAX_BENCHMARK_FRAMES).contains(n))
                        .ok_or_else(|| {
                            format!("--frames needs 1 to {MAX_BENCHMARK_FRAMES}, got {text}")
                        })?,
                );
            }
            "--zoom" => {
                let text = value("--zoom")?;
                zoom = Some(
                    text.parse::<f64>()
                        .ok()
                        .filter(|percent| (0.1..=25600.0).contains(percent))
                        .ok_or_else(|| format!("--zoom needs 0.1 to 25600 percent, got {text}"))?,
                );
            }
            "--report" => report = Some(value("--report")?.into()),
            "--size" => {
                let text = value("--size")?;
                let parsed = text.split_once('x').and_then(|(width, height)| {
                    Some((width.parse::<f32>().ok()?, height.parse::<f32>().ok()?))
                });
                options.size = match parsed {
                    Some((width, height))
                        if width >= metrics::MIN_WINDOW_WIDTH
                            && height >= metrics::MIN_WINDOW_HEIGHT
                            && width.is_finite()
                            && height.is_finite() =>
                    {
                        (width, height)
                    }
                    _ => {
                        return Err(format!(
                            "--size needs WIDTHxHEIGHT of at least {}x{}, got {text}",
                            metrics::MIN_WINDOW_WIDTH,
                            metrics::MIN_WINDOW_HEIGHT
                        ));
                    }
                };
                options.size_explicit = true;
            }
            "--screen" => {
                let text = value("--screen")?;
                match text.as_str() {
                    "design" => options.screen = Some(Screen::Design),
                    "animate" => options.screen = Some(Screen::Animate),
                    "preview" => options.screen = Some(Screen::Preview),
                    "documents" => options.dialog = Some(Dialog::Documents),
                    "import" => options.dialog = Some(Dialog::Import),
                    "settings" => options.dialog = Some(Dialog::Settings),
                    "export" => options.dialog = Some(Dialog::Export),
                    _ => return Err(format!("unknown screen {text}")),
                }
            }
            "--panel" => {
                let text = value("--panel")?;
                options.panel = match text.as_str() {
                    "layers" => NarrowPanel::Layers,
                    "canvas" => NarrowPanel::Canvas,
                    "inspector" => NarrowPanel::Inspector,
                    _ => return Err(format!("unknown panel {text}")),
                };
            }
            "--page" => {
                let text = value("--page")?;
                options.page = text
                    .parse()
                    .map_err(|_| format!("--page needs a zero-based index, got {text}"))?;
            }
            "--select" => {
                let text = value("--select")?;
                options.select = Some(
                    text.parse()
                        .map_err(|_| format!("--select needs a node id, got {text}"))?,
                );
            }
            // The system gives a file it was asked to open as it is.
            other if !other.starts_with('-') && options.open.is_none() => {
                options.open = Some(other.into());
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    match layers {
        Some(layers) => {
            if options.open.is_some() {
                return Err("--benchmark and --open cannot be combined".into());
            }
            options.benchmark = Some(BenchmarkOptions {
                layers,
                frames: frames.unwrap_or(DEFAULT_BENCHMARK_FRAMES),
                zoom,
                report: report
                    .unwrap_or_else(|| format!("designer-benchmark-{layers}.json").into()),
            });
        }
        None if frames.is_some() || zoom.is_some() || report.is_some() => {
            return Err("--frames, --zoom and --report need --benchmark".into());
        }
        None => {}
    }
    Ok(options)
}

#[cfg(windows)]
mod app {
    use designer_ui::{
        App, AppContext as _, Application, Bounds, KeyBinding, TitlebarOptions, WindowBounds,
        WindowOptions, px, size,
    };

    use crate::{
        LaunchOptions,
        shell::{
            self, Cancel, DeleteSelection, FocusNext, FocusPrevious, MoveSelectionDown,
            MoveSelectionEnd, MoveSelectionHome, MoveSelectionUp, MoveTabLeft, MoveTabRight,
            NewDocument, Open, Redo, Save, SaveAs, Shell, ToggleTheme, ToggleTimeline, Undo,
            ZoomFit, ZoomIn, ZoomOut, ZoomReset,
            workspaces::{Start, Windows},
        },
        strings,
        theme::metrics,
    };

    /// Prints warnings and errors, including those the interface reports through the
    /// `log` facade, which would otherwise be silent.
    struct StderrLogger;

    impl log::Log for StderrLogger {
        fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
            metadata.level() <= log::Level::Warn
        }

        fn log(&self, record: &log::Record<'_>) {
            if self.enabled(record.metadata()) {
                eprintln!("[{}] {}", record.level(), record.args());
                // What other programs leave to Vulkan, which is not used, is no news.
                if !record.target().starts_with("wgpu_hal::vulkan") {
                    crate::crash::warned(format!("[{}] {}", record.level(), record.args()));
                }
            }
        }

        fn flush(&self) {}
    }

    pub fn run(options: LaunchOptions) {
        if log::set_logger(&StderrLogger).is_ok() {
            log::set_max_level(log::LevelFilter::Warn);
        }
        Application::new()
            .with_assets(crate::icons::Assets)
            .run(move |cx: &mut App| {
                let context = Some(shell::KEY_CONTEXT);
                cx.bind_keys([
                    KeyBinding::new("ctrl-t", ToggleTimeline, context),
                    KeyBinding::new("ctrl-shift-l", ToggleTheme, context),
                    KeyBinding::new("up", MoveSelectionUp, Some("VerticalList")),
                    KeyBinding::new("down", MoveSelectionDown, Some("VerticalList")),
                    KeyBinding::new("home", MoveSelectionHome, Some("VerticalList")),
                    KeyBinding::new("end", MoveSelectionEnd, Some("VerticalList")),
                    KeyBinding::new("left", MoveTabLeft, Some("TabList")),
                    KeyBinding::new("right", MoveTabRight, Some("TabList")),
                    KeyBinding::new("tab", FocusNext, context),
                    KeyBinding::new("shift-tab", FocusPrevious, context),
                    KeyBinding::new("ctrl-z", Undo, context),
                    KeyBinding::new("ctrl-shift-z", Redo, context),
                    KeyBinding::new("ctrl-y", Redo, context),
                    KeyBinding::new("ctrl-s", Save, context),
                    KeyBinding::new("ctrl-shift-s", SaveAs, context),
                    KeyBinding::new("ctrl-shift-e", shell::Export, context),
                    KeyBinding::new("ctrl-o", Open, context),
                    KeyBinding::new("ctrl-n", NewDocument, context),
                    KeyBinding::new("ctrl-shift-n", shell::NewWindow, context),
                    KeyBinding::new("ctrl-tab", shell::NextProject, context),
                    KeyBinding::new("ctrl-shift-tab", shell::PreviousProject, context),
                    KeyBinding::new("ctrl-w", shell::CloseProject, context),
                    KeyBinding::new("ctrl-f4", shell::CloseProject, context),
                    KeyBinding::new("space", shell::PlayAnimation, context),
                    KeyBinding::new("delete", DeleteSelection, context),
                    KeyBinding::new("backspace", DeleteSelection, context),
                    KeyBinding::new("escape", Cancel, context),
                    KeyBinding::new("ctrl-=", ZoomIn, context),
                    KeyBinding::new("ctrl-+", ZoomIn, context),
                    KeyBinding::new("ctrl--", ZoomOut, context),
                    KeyBinding::new("ctrl-0", ZoomFit, context),
                    KeyBinding::new("ctrl-1", ZoomReset, context),
                    KeyBinding::new("ctrl-shift-k", shell::InsertImage, context),
                    KeyBinding::new("shift-a", shell::ToggleAutoLayout, context),
                    KeyBinding::new("ctrl-alt-k", shell::CreateComponent, context),
                    KeyBinding::new("ctrl-a", shell::SelectAll, context),
                    KeyBinding::new("ctrl-d", shell::DuplicateSelection, context),
                    KeyBinding::new("ctrl-c", shell::Copy, context),
                    KeyBinding::new("ctrl-x", shell::Cut, context),
                    KeyBinding::new("ctrl-v", shell::Paste, context),
                    KeyBinding::new("ctrl-g", shell::GroupSelection, context),
                    KeyBinding::new("ctrl-shift-g", shell::UngroupSelection, context),
                    KeyBinding::new("f2", shell::RenameLayer, context),
                    KeyBinding::new("shift-f10", shell::OpenLayerMenu, Some("LayerTree")),
                    KeyBinding::new("contextmenu", shell::OpenLayerMenu, Some("LayerTree")),
                    KeyBinding::new("shift-f10", shell::OpenTabMenu, Some("PanelTab")),
                    KeyBinding::new("contextmenu", shell::OpenTabMenu, Some("PanelTab")),
                    KeyBinding::new("left", shell::FoldLayer, Some("LayerTree")),
                    KeyBinding::new("right", shell::UnfoldLayer, Some("LayerTree")),
                ]);
                cx.bind_keys(
                    [
                        "space",
                        "delete",
                        "backspace",
                        "escape",
                        "shift-a",
                        "ctrl-a",
                        "ctrl-d",
                        "ctrl-c",
                        "ctrl-x",
                        "ctrl-v",
                    ]
                    .map(|key| KeyBinding::new(key, designer_ui::NoAction, Some("TextField"))),
                );
                let windows = Windows::new(designer_engine::identity::data_dir());
                windows.serve(cx);
                let start = Start::Launch(Box::new(options));
                if let Err(error) = open_window(windows, start, cx) {
                    eprintln!("Window creation failed: {error}");
                    cx.quit();
                    return;
                }
                cx.activate(true);
                cx.on_window_closed(|cx| {
                    if cx.windows().is_empty() {
                        cx.quit();
                    }
                })
                .detach();
            });
    }

    /// Open a window with what it starts with.
    pub fn open_window(windows: Windows, start: Start, cx: &mut App) -> Result<(), String> {
        let explicit = match &start {
            Start::Launch(options) if options.size_explicit => Some(options.size),
            _ => None,
        };
        let (width, height) = explicit
            .or_else(|| {
                let data_dir = designer_engine::identity::data_dir();
                let stored = designer_engine::preferences::Preferences::load(&data_dir);
                let size = (windows.size_of(&start)).or(stored.preferences.window_size)?;
                Some((size.width, size.height))
            })
            .unwrap_or(LaunchOptions::default().size);
        let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(
                px(metrics::MIN_WINDOW_WIDTH),
                px(metrics::MIN_WINDOW_HEIGHT),
            )),
            titlebar: Some(TitlebarOptions {
                title: Some(strings::APP_NAME.into()),
            }),
        };
        let opened = cx.open_window(options, move |window, cx| {
            let shell = cx.new(|cx| Shell::new(start, &windows, window, cx));
            // A dialog may have taken it.
            if !shell.read(cx).has_dialog() {
                window.focus(&shell.read(cx).focus_handle());
            }
            let closing = shell.clone();
            window.on_window_should_close(cx, move |window, cx| {
                closing.update(cx, |shell, cx| shell.should_close(window, cx))
            });
            shell
        });
        opened.map(|_| ()).map_err(|error| error.to_string())
    }
}

fn main() -> std::process::ExitCode {
    let options = match parse_options(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            return std::process::ExitCode::FAILURE;
        }
    };
    #[cfg(windows)]
    if !(options.can_join() && bridge::ask_running(options.open.as_deref())) {
        // Notes would be part of what a benchmark measures.
        if options.benchmark.is_none() {
            crash::watch();
        }
        app::run(options);
        crash::finish();
    }
    #[cfg(not(windows))]
    {
        let _ = options;
        eprintln!("Designer currently runs on Windows only.");
    }
    std::process::ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(arguments: &[&str]) -> Result<LaunchOptions, String> {
        parse_options(arguments.iter().map(|argument| argument.to_string()))
    }

    #[test]
    fn a_file_given_as_it_is_is_opened() {
        let parse = |given: &[&str]| parse_options(given.iter().map(|text| text.to_string()));
        let path = r"C:\My designs\a.dsg";
        assert_eq!(parse(&[path]), parse(&["--open", path]));
        assert!(parse(&[path]).unwrap().can_join());
        assert!(parse(&["--nothing"]).is_err());
        assert!(parse(&[path, "b.dsg"]).is_err());
    }

    #[test]
    fn only_a_start_without_special_wishes_joins_the_one_running() {
        for arguments in [&[][..], &["--open", "a.dsg"]] {
            assert!(parse(arguments).expect("valid").can_join());
        }
        for arguments in [
            &["--light"][..],
            &["--size", "1440x900"],
            &["--screen", "settings"],
            &["--open", "a.dsg", "--page", "1"],
            &["--benchmark", "1000"],
        ] {
            assert!(!parse(arguments).expect("valid").can_join());
        }
    }

    #[test]
    fn only_a_plain_start_offers_the_documents() {
        assert_eq!(parse(&[]), Ok(LaunchOptions::default()));
        assert!(LaunchOptions::default().plain());
        for arguments in [["--screen", "design"], ["--open", "a.dsg"]] {
            assert!(!parse(&arguments).expect("valid options").plain());
        }
    }

    #[test]
    fn reads_every_option() {
        let options = parse(&[
            "--size",
            "390x844",
            "--screen",
            "settings",
            "--page",
            "1",
            "--select",
            "7",
            "--panel",
            "inspector",
            "--timeline",
            "--light",
            "--open",
            "a b.dsg",
        ])
        .expect("valid options");
        assert_eq!(options.size, (390.0, 844.0));
        assert!(options.size_explicit);
        assert_eq!(options.screen, Some(Screen::Animate));
        assert_eq!(options.dialog, Some(Dialog::Settings));
        assert_eq!(options.page, 1);
        assert_eq!(options.select, Some(7));
        assert_eq!(options.panel, NarrowPanel::Inspector);
        assert!(options.light);
        assert_eq!(options.open, Some("a b.dsg".into()));
    }

    #[test]
    fn reads_benchmark_options_with_defaults() {
        let options = parse(&["--benchmark", "1000"]).expect("valid options");
        assert_eq!(
            options.benchmark,
            Some(BenchmarkOptions {
                layers: 1000,
                frames: DEFAULT_BENCHMARK_FRAMES,
                zoom: None,
                report: "designer-benchmark-1000.json".into(),
            })
        );
        let options = parse(&["--frames", "30", "--benchmark", "100", "--report", "r.json"])
            .expect("valid options");
        let benchmark = options.benchmark.expect("a benchmark");
        assert_eq!((benchmark.frames, benchmark.report), (30, "r.json".into()));
        let options = parse(&["--benchmark", "100", "--zoom", "150"]).expect("valid options");
        assert_eq!(options.benchmark.and_then(|b| b.zoom), Some(150.0));
    }

    #[test]
    fn rejects_bad_input_instead_of_guessing() {
        for arguments in [
            &["--size"][..],
            &["--size", "100x100"],
            &["--size", "wide"],
            &["--size", "NaNx900"],
            &["--screen", "home"],
            &["--panel", "left"],
            &["--page", "-1"],
            &["--select", "abc"],
            &["--open"],
            &["--fast"],
            &["--benchmark", "4"],
            &["--benchmark", "50001"],
            &["--benchmark", "many"],
            &["--benchmark", "100", "--frames", "0"],
            &["--benchmark", "100", "--zoom", "NaN"],
            &["--zoom", "100"],
            &["--frames", "10"],
            &["--report", "r.json"],
            &["--benchmark", "100", "--open", "a.dsg"],
        ] {
            assert!(parse(arguments).is_err(), "{arguments:?} was accepted");
        }
    }
}
