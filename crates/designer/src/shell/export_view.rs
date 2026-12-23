//! The export window: what comes out, as which files, and how it looks.

use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicBool, AtomicU32, Ordering},
};

use super::*;
use crate::motion;
use designer_core::{ExportOrder, SharedPage};
use designer_engine::{
    bridge::SessionReply,
    export::{Made, deliver, write},
};
use designer_render::{
    RenderContext,
    export::{Assets, Exporter, MAX_SIDE, Note, Subject, make},
};
use designer_ui::{Corners, RenderImage, size};

/// Longest side of the picture shown, in pixels.
const PREVIEW_SIDE: u32 = 960;
/// Side of the squares behind what is see-through.
const SQUARE: u32 = 12;
/// Scales offered for a PNG.
const SCALES: [f64; 3] = [1.0, 2.0, 3.0];
/// Width of the column with the choices.
pub(super) const COLUMN: f32 = 292.0;
/// How long what draws is kept after its last use.
const KEEP: Duration = Duration::from_secs(60);
/// The least the sweep over the picture takes, so that it can be seen.
pub(super) const SWEEP: Duration = Duration::from_millis(520);
/// A picture comes in.
const APPEAR: Duration = Duration::from_millis(220);
/// Layers listed by name; the others are counted.
const LISTED: usize = 5;

pub(super) type Shared = Arc<Mutex<Option<Exporter>>>;

/// A page or a layer that can be exported.
pub(super) struct Thing {
    name: String,
    /// The layer it is; without it, the whole page.
    pub layer: Option<NodeId>,
    /// Shared with the work that is in progress.
    subject: Arc<Subject>,
    /// What an SVG lacks, with outlines and with editable text.
    notes: [Vec<Note>; 2],
}

pub(super) struct Preview {
    pub image: Arc<RenderImage>,
    pub since: Instant,
}

/// Files being made.
pub(super) struct Running {
    pub since: Instant,
    /// The least it takes to be seen.
    pub length: Duration,
    /// Thousandths that are done.
    pub done: Arc<AtomicU32>,
    /// Asks the work to stop.
    pub stop: Arc<AtomicBool>,
    /// What to tell when the sweep arrives, once they are all there.
    pub result: Option<String>,
}

/// Kinds of files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Format {
    #[default]
    Png,
    Svg,
    Pdf,
}

impl Format {
    const ALL: [Self; 3] = [Self::Png, Self::Svg, Self::Pdf];

    fn name(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Svg => "SVG",
            Self::Pdf => "PDF",
        }
    }
}

/// What the export window has open.
#[derive(Default)]
pub(super) struct Exporting {
    pub format: Format,
    /// Which of [`SCALES`] are wanted.
    scales: [bool; SCALES.len()],
    editable_text: bool,
    /// The whole page, although some layers are selected.
    page: bool,
    things: Vec<Thing>,
    /// The sheets of a PDF.
    pub papers: pdf_view::Papers,
    /// The pictures those had when they were read.
    pub assets: Assets,
    /// It was asked for before there was a graphics card.
    pub wanted: bool,
    /// Whether what is there to export is still being looked at.
    pub reading: bool,
    /// Tells the latest reading from those before.
    pub ticket: u64,
    preview: Option<Preview>,
    pub running: Option<Running>,
    /// Where the last files went.
    pub told: Option<String>,
    /// The other face of the window.
    pub film: film_view::Filming,
    /// Also draws the files that are imported.
    pub exporter: Shared,
    pub used: Option<Instant>,
}

impl Exporting {
    /// `open` when the program starts with the window.
    pub(super) fn new(open: bool) -> Self {
        Self {
            wanted: open,
            scales: [true, false, false],
            ..Self::default()
        }
    }

    fn chosen_scales(&self) -> impl Iterator<Item = f64> + '_ {
        (SCALES.into_iter().zip(self.scales))
            .filter_map(|(scale, chosen)| (chosen && self.fits(scale)).then_some(scale))
    }

    /// Whether every picture has a size that can be made at this scale.
    fn fits(&self, scale: f64) -> bool {
        self.things.iter().all(|thing| {
            let (width, height) = thing.subject.pixels(scale);
            width.max(height) <= MAX_SIDE
        })
    }

    fn files(&self) -> usize {
        match self.format {
            Format::Png => self.things.len() * self.chosen_scales().count(),
            Format::Svg => self.things.len(),
            Format::Pdf => usize::from(self.papers.count() > 0),
        }
    }

    /// Whether what was read is the whole page.
    pub fn things_are_page(&self) -> bool {
        pdf_view::is_page(&self.things)
    }

    /// The picture of the first thing, on squares.
    pub fn picture(&self) -> Option<&Arc<RenderImage>> {
        self.preview.as_ref().map(|preview| &preview.image)
    }

    pub fn has_picture(&self) -> bool {
        self.preview.is_some()
    }

    pub fn is_ready(&self) -> bool {
        !self.reading && self.files() > 0 && self.running.is_none()
    }

    /// How far the sweep is, from 0 to 1.
    pub fn sweep(&self) -> Option<f32> {
        let running = self.running.as_ref()?;
        let real = running.done.load(Ordering::Relaxed) as f32 / 1000.0;
        let length = motion::duration(running.length).as_secs_f32();
        let shown = motion::sweep(running.since.elapsed().as_secs_f32() / length);
        Some(real.min(shown))
    }
}

/// A file to make.
#[derive(Clone, Copy, PartialEq)]
enum Output {
    Png(f64),
    Svg { editable_text: bool },
}

impl Output {
    /// The end of the name of its file.
    fn ending(self) -> String {
        match self {
            Self::Png(1.0) => ".png".into(),
            Self::Png(scale) => format!("@{scale}x.png"),
            Self::Svg { .. } => ".svg".into(),
        }
    }
}

/// A name that Windows takes for a file.
pub(super) fn file_name(name: &str) -> String {
    let clean: String = (name.chars())
        .map(|letter| match letter {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
            letter if letter.is_control() => ' ',
            letter => letter,
        })
        .take(80)
        .collect();
    let clean = clean.trim().trim_end_matches('.').trim_end();
    // These are devices, with any extension.
    let stem = clean.split('.').next().unwrap_or_default().trim_end();
    let numbered = |device: &str| {
        (stem.get(..3)).is_some_and(|start| start.eq_ignore_ascii_case(device))
            && stem.len() == 4
            && stem.ends_with(|last: char| last.is_ascii_digit())
    };
    let device = ["con", "prn", "aux", "nul"].map(|name| stem.eq_ignore_ascii_case(name));
    if clean.is_empty() {
        "export".into()
    } else if device.contains(&true) || numbered("com") || numbered("lpt") {
        format!("_{clean}")
    } else {
        clean.into()
    }
}

/// A file of the folder that is not there nor taken by another one to make.
pub(super) fn free_path(folder: &Path, name: &str, ending: &str, taken: &[PathBuf]) -> PathBuf {
    let same = |a: &Path, b: &Path| {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    };
    (1..)
        .map(|copy| match copy {
            1 => folder.join(format!("{name}{ending}")),
            copy => folder.join(format!("{name} {copy}{ending}")),
        })
        .find(|path| !path.exists() && !taken.iter().any(|other| same(other, path)))
        .unwrap_or_else(|| folder.join(name))
}

/// A file as it was named, with the extension it needs, and whether the
/// question of the system about replacing one was about that name.
pub(super) fn free_extension(place: &Path, extension: &str) -> (PathBuf, bool) {
    let right = (place.extension()).is_some_and(|e| e.eq_ignore_ascii_case(extension));
    let mut path = place.as_os_str().to_owned();
    if !right {
        path.push(".");
        path.push(extension);
    }
    let path = PathBuf::from(path);
    let same = path == place;
    (path, same)
}

/// Do something with what draws, which is made if there is none.
pub(super) fn with_exporter<R>(
    shared: &Shared,
    device: Option<(vello::wgpu::Device, vello::wgpu::Queue)>,
    draw: impl FnOnce(&mut Exporter) -> Result<R, String>,
) -> Result<R, String> {
    // One that failed half way is made again.
    let mut exporter = shared.lock().unwrap_or_else(|broken| {
        let mut exporter = PoisonError::into_inner(broken);
        *exporter = None;
        exporter
    });
    let (device, queue) = device.ok_or_else(|| strings::canvas_unavailable().to_owned())?;
    // The card may have changed since.
    if !exporter.as_ref().is_some_and(|known| known.is_of(&device)) {
        *exporter = Some(Exporter::new(device, queue)?);
    }
    let result = match exporter.as_mut() {
        Some(exporter) => draw(exporter),
        None => Err(strings::canvas_unavailable().to_owned()),
    };
    if result.is_err() {
        *exporter = None;
    }
    result
}

/// A picture over a board of squares, which show where it is see-through, as
/// the interface paints it.
fn on_squares(png: &[u8], dark: bool) -> Option<Arc<RenderImage>> {
    let mut picture = image::load_from_memory(png).ok()?.into_rgba8();
    put_squares(&mut picture, dark);
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(picture)])))
}

pub(super) fn put_squares(picture: &mut image::RgbaImage, dark: bool) {
    let board: [u32; 2] = if dark { [44, 56] } else { [255, 232] };
    for (x, y, pixel) in picture.enumerate_pixels_mut() {
        let under = board[((x / SQUARE + y / SQUARE) % 2) as usize];
        let alpha = u32::from(pixel[3]);
        let mix =
            |channel: u8| ((u32::from(channel) * alpha + under * (255 - alpha) + 127) / 255) as u8;
        // The interface takes the colors the other way round.
        *pixel = image::Rgba([mix(pixel[2]), mix(pixel[1]), mix(pixel[0]), 255]);
    }
}

/// Look at what there is to export.
fn read(page: &Page, layers: &[NodeId], name: &str) -> Vec<Thing> {
    let context = &mut RenderContext::default();
    let layers = match layers {
        [] => vec![None],
        layers => layers.iter().copied().map(Some).collect(),
    };
    (layers.into_iter())
        .filter_map(|layer| {
            let subject = Subject::new(page, layer, context)?;
            let notes = [false, true].map(|editable| subject.svg_notes(editable, context));
            let name = match layer.and_then(|layer| page.node(layer)) {
                Some(node) => node.name.clone(),
                None => name.to_owned(),
            };
            Some(Thing {
                name,
                layer,
                subject: Arc::new(subject),
                notes,
            })
        })
        .collect()
}

/// Where a picture is painted in a place: whole and in the middle.
pub(super) fn fitted(image: &RenderImage, at: Bounds<Pixels>) -> Bounds<Pixels> {
    let pixels = image.size(0);
    let (width, height) = (pixels.width.0 as f32, pixels.height.0 as f32);
    let place = (f32::from(at.size.width), f32::from(at.size.height));
    let scale = (place.0 / width).min(place.1 / height);
    let shown = size(px(width * scale), px(height * scale));
    let corner = designer_ui::point(
        at.left() + (at.size.width - shown.width) / 2.0,
        at.top() + (at.size.height - shown.height) / 2.0,
    );
    Bounds::new(corner, shown)
}

/// A picture in the middle of a place, whole.
pub(super) fn paint_picture(image: &Arc<RenderImage>, at: Bounds<Pixels>, window: &mut Window) {
    // A picture that cannot be painted leaves its place empty.
    let _ = window.paint_image(
        fitted(image, at),
        Corners::default(),
        image.clone(),
        0,
        false,
    );
}

impl Shell {
    /// Open the window with what is selected, or with the page.
    pub(super) fn show_export(&mut self, _: &Export, window: &mut Window, cx: &mut Context<Self>) {
        if self.home || self.dialog.is_some() || self.prompt_pending {
            return;
        }
        self.layer_menu = None;
        self.show_dialog(Dialog::Export, window, cx);
        self.exporting.page = false;
        self.exporting.told = None;
        self.exporting.wanted = true;
        self.open_film();
        self.drop_export_preview(cx);
        self.forget_film_picture(cx);
    }

    /// The page as the canvas shows it.
    fn export_page(&self) -> Option<SharedPage> {
        let mut pages = self.session.document().pages.iter();
        let page = pages.find(|page| page.id == self.page)?;
        Some(
            if self.screen == Screen::Animate && self.animation.preview {
                page.at_time(self.animation.time_ms).into()
            } else {
                page.clone()
            },
        )
    }

    /// The name of the files of the page, or of the document.
    pub(super) fn export_name(&self, page: bool) -> String {
        let name = self.document_name();
        let pages = &self.session.document().pages;
        match pages.iter().find(|known| known.id == self.page) {
            Some(known) if page && pages.len() > 1 => format!("{name} - {}", known.name),
            _ => name,
        }
    }

    /// The folder that is offered first.
    pub(super) fn export_folder(&self) -> PathBuf {
        let path = self.session.path();
        (path.and_then(Path::parent).map(Path::to_owned))
            .or_else(std::env::home_dir)
            .unwrap_or_else(|| PathBuf::from("."))
    }

    /// Look at what there is, for the face of the window that shows.
    pub(super) fn read_shown(&mut self, cx: &mut Context<Self>) {
        self.exporting.wanted = false;
        if self.exporting.film.shown {
            self.read_film(cx);
        } else {
            self.read_export(cx);
        }
    }

    fn read_export(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.export_page() else {
            return;
        };
        let layers = if self.exporting.page {
            Vec::new()
        } else {
            self.selected_nodes()
        };
        let name = self.export_name(true);
        let assets = self.session.document().assets.clone();
        let state = &mut self.exporting;
        state.ticket += 1;
        state.reading = true;
        state.wanted = false;
        state.assets = assets.clone();
        state.things.clear();
        let (ticket, shared) = (state.ticket, state.exporter.clone());
        let device = self.canvas.borrow().device();
        let dark = self.dark;
        cx.spawn(async move |this, cx| {
            let work = cx.background_spawn(async move {
                let things = read(&page, &layers, &name);
                let papers = pdf_view::read(&page, &layers);
                let subject = things.first().map(|thing| thing.subject.clone());
                (things, papers, subject, assets, shared, device)
            });
            let (things, papers, subject, assets, shared, device) = work.await;
            // The names and sizes come first; the picture takes longer.
            let shown = this.update(cx, |this, cx| {
                let state = &mut this.exporting;
                if state.ticket == ticket {
                    state.things = things;
                    state.reading = false;
                    this.take_papers(papers, cx);
                }
                cx.notify();
                state_is(this, ticket)
            });
            let (Ok(true), Some(subject)) = (shown, subject) else {
                this.update(cx, |this, cx| {
                    if state_is(this, ticket) {
                        this.drop_export_preview(cx);
                    }
                })
                .ok();
                return;
            };
            let work = cx.background_spawn(async move {
                with_exporter(&shared, device, |exporter| {
                    let scale = subject.scale_within(2.0, PREVIEW_SIDE);
                    exporter.png(&subject, &assets, scale, &|_| {})
                })
                .map(|png| on_squares(&png, dark))
            });
            let picture = work.await;
            this.update(cx, |this, cx| {
                this.exporting.used = Some(Instant::now());
                if !state_is(this, ticket) {
                    return;
                }
                this.drop_export_preview(cx);
                match picture {
                    Ok(image) => {
                        this.exporting.preview = image.map(|image| Preview {
                            image,
                            since: Instant::now(),
                        });
                    }
                    Err(error) => this.exporting.told = Some(strings::export_failed(&error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn drop_export_preview(&mut self, cx: &mut Context<Self>) {
        if let Some(preview) = self.exporting.preview.take() {
            // Later, because the window being updated cannot be reached now.
            cx.defer(move |cx| cx.drop_image(preview.image, None));
        }
    }

    /// Whether something of the window is moving; also finishes the sweep.
    pub(super) fn export_moving(&mut self, cx: &mut Context<Self>) -> bool {
        if self.exporting.wanted && !self.canvas.borrow().preparing() {
            self.read_shown(cx);
        }
        let filming = self.film_moving(cx);
        let state = &mut self.exporting;
        if state.sweep().is_some_and(|at| at >= 1.0)
            && let Some(result) = (state.running.as_mut()).and_then(|running| running.result.take())
        {
            state.running = None;
            self.status = Some(result.clone().into());
            state.told = Some(result);
        }
        let appearing = (state.preview.as_ref())
            .is_some_and(|preview| motion::enabled() && preview.since.elapsed() < APPEAR);
        let sheets = state.papers.moving();
        filming
            || self.dialog == Some(Dialog::Export)
                && (state.running.is_some() || appearing || sheets)
    }

    /// Free what the window used, a while after its last use.
    pub(super) fn rest_exporter(&mut self, cx: &mut Context<Self>) {
        if self.dialog != Some(Dialog::Export) && self.exporting.running.is_none() {
            self.drop_export_preview(cx);
            self.rest_film(cx);
            self.drop_papers(cx);
            self.exporting.things.clear();
            self.exporting.assets.clear();
        }
        let state = &mut self.exporting;
        if state.running.is_none() && state.used.is_some_and(|used| used.elapsed() > KEEP) {
            // One at work is not idle.
            if let Ok(mut exporter) = state.exporter.try_lock() {
                *exporter = None;
                state.used = None;
                // A window at rest draws nothing, and only then is it freed.
                if let Some((device, _)) = self.canvas.borrow().device() {
                    let _ = device.poll(vello::wgpu::PollType::Poll);
                }
            }
        }
    }

    /// Ask where the files go and make them.
    pub(super) fn export_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.exporting.film.shown {
            return self.export_film(window, cx);
        }
        if !self.exporting.is_ready() {
            return;
        }
        if self.exporting.format == Format::Pdf {
            return self.export_pdf(window, cx);
        }
        let state = &self.exporting;
        let outputs: Vec<Output> = if state.format == Format::Svg {
            vec![Output::Svg {
                editable_text: state.editable_text,
            }]
        } else {
            state.chosen_scales().map(Output::Png).collect()
        };
        let mut wanted = Vec::new();
        for thing in &state.things {
            for output in &outputs {
                wanted.push((file_name(&thing.name), thing.subject.clone(), *output));
            }
        }
        let single = match wanted.as_slice() {
            [(name, _, output)] => Some(format!("{name}{}", output.ending())),
            _ => None,
        };
        let one = single.is_some();
        let folder = self.export_folder();
        let (file, files) = match single {
            Some(name) => (Some(cx.prompt_for_new_path(&folder, Some(&name))), None),
            None => {
                let options = PathPromptOptions {
                    files: false,
                    directories: true,
                    multiple: false,
                    prompt: Some(strings::export_folder().into()),
                };
                (None, Some(cx.prompt_for_paths(options)))
            }
        };
        let assets = self.exporting.assets.clone();
        cx.spawn_in(window, async move |this, cx| {
            let chosen = match (file, files) {
                (Some(file), _) => file.await.map(|chosen| {
                    chosen
                        .map(|path| path.into_iter().collect::<Vec<_>>())
                        .map_err(|error| error.to_string())
                }),
                (None, Some(files)) => files.await.map(|chosen| {
                    chosen
                        .map(Option::unwrap_or_default)
                        .map_err(|error| error.to_string())
                }),
                (None, None) => return,
            };
            this.update_in(cx, |this, _, cx| match chosen {
                Ok(Ok(paths)) => {
                    if let Some(path) = paths.first() {
                        this.make_files(path, one, wanted, assets, cx);
                    }
                }
                Err(_) => {}
                Ok(Err(error)) => {
                    this.exporting.told = Some(strings::dialog_failed(&error));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Make the files in another thread. `place` is the file when there is
    /// one, which was already asked about, or the folder.
    fn make_files(
        &mut self,
        place: &Path,
        one: bool,
        wanted: Vec<(String, Arc<Subject>, Output)>,
        assets: Assets,
        cx: &mut Context<Self>,
    ) {
        let mut taken: Vec<PathBuf> = Vec::new();
        let mut jobs = Vec::new();
        for (name, subject, output) in wanted {
            let ending = output.ending();
            let (path, overwrite) = if one {
                let extension = if ending.ends_with("svg") {
                    "svg"
                } else {
                    "png"
                };
                free_extension(place, extension)
            } else {
                (free_path(place, &name, &ending, &taken), false)
            };
            taken.push(path.clone());
            jobs.push((path, subject, output, overwrite));
        }
        let done = Arc::new(AtomicU32::new(0));
        let state = &mut self.exporting;
        state.told = None;
        state.running = Some(Running {
            since: Instant::now(),
            length: SWEEP,
            done: done.clone(),
            stop: Arc::default(),
            result: None,
        });
        let shared = state.exporter.clone();
        let device = self.canvas.borrow().device();
        let count = jobs.len();
        let place = if one {
            taken.first().cloned().unwrap_or_default()
        } else {
            place.to_owned()
        };
        cx.spawn(async move |this, cx| {
            let work = cx.background_spawn(async move {
                let total = jobs.len() as f64;
                for (index, (path, subject, output, overwrite)) in jobs.into_iter().enumerate() {
                    let tell = |part: f64| {
                        let part = (index as f64 + part) / total;
                        done.store((part * 999.0) as u32, Ordering::Relaxed);
                    };
                    let bytes = match output {
                        Output::Png(scale) => with_exporter(&shared, device.clone(), |exporter| {
                            exporter.png(&subject, &assets, scale, &tell)
                        })?,
                        Output::Svg { editable_text } => {
                            let context = &mut RenderContext::default();
                            subject.svg(&assets, editable_text, context).0.into_bytes()
                        }
                    };
                    write(&path, &bytes, overwrite)?;
                }
                Ok::<(), String>(())
            });
            let result = work.await;
            this.update(cx, |this, cx| {
                let state = &mut this.exporting;
                state.used = Some(Instant::now());
                if let Some(running) = &mut state.running {
                    running.done.store(1000, Ordering::Relaxed);
                    running.result = Some(match result {
                        Ok(()) => strings::exported(count, &place),
                        Err(error) => strings::export_failed(&error),
                    });
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Answer an assistant that asks for a picture, without stopping the
    /// window while it is made.
    pub(super) fn draw_for_assistant(
        &mut self,
        order: ExportOrder,
        reply: tokio::sync::oneshot::Sender<SessionReply>,
        cx: &mut Context<Self>,
    ) {
        let document = self.session.document().clone();
        let mut result = serde_json::json!({ "revision": self.session.revision() });
        self.name_project(&mut result);
        let shared = self.exporting.exporter.clone();
        let device = self.canvas.borrow().device();
        cx.spawn(async move |this, cx| {
            let work = cx.background_spawn(async move {
                let made = make(&document, &order, &mut |subject, assets, scale| {
                    with_exporter(&shared, device.clone(), |exporter| {
                        exporter.png(subject, assets, scale, &|_| {})
                    })
                })?;
                let made = Made {
                    bytes: made.bytes,
                    size: made.size,
                    scale: made.scale,
                    sheets: made.sheets,
                    notes: made.notes.iter().map(ToString::to_string).collect(),
                };
                deliver(&order, &made)
            });
            let answer = match work.await {
                Ok(mut answer) => {
                    if let (Some(answer), Some(more)) = (answer.as_object_mut(), result.as_object())
                    {
                        answer.extend(more.clone());
                    }
                    SessionReply::Ok { result: answer }
                }
                Err(error) => SessionReply::Error { error },
            };
            // The assistant may have left.
            let _ = reply.send(answer);
            this.update(cx, |this, _| this.exporting.used = Some(Instant::now()))
                .ok();
        })
        .detach();
    }

    // The window.

    pub(super) fn export_window(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        if self.exporting.film.shown {
            return self.film_window(palette, cx);
        }
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(self.dialog_heading(Dialog::Export, palette, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .gap(px(24.0))
                    .px(px(28.0))
                    .pt(px(metrics::SPACE_M))
                    .pb(px(28.0))
                    .child(if self.exporting.format == Format::Pdf {
                        self.pdf_stage(palette, cx)
                    } else {
                        self.export_stage(palette)
                    })
                    .child(self.export_choices(palette, cx)),
            )
            .children(self.paper_grip(cx))
    }

    /// The picture as it comes out. While the files are made, the colors of
    /// the logo cross it, as far as the work is.
    fn export_stage(&self, palette: &Palette) -> Div {
        let state = &self.exporting;
        let stage = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .rounded(px(metrics::RADIUS_L))
            .bg(rgb(palette.well));
        let Some(preview) = &state.preview else {
            let text = if state.reading || state.wanted || !state.things.is_empty() {
                strings::export_preparing()
            } else {
                strings::export_nothing()
            };
            return stage.child(
                muted(text, palette)
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(px(metrics::SPACE_M))
                    .text_center(),
            );
        };
        let elapsed = preview.since.elapsed().as_secs_f32() / APPEAR.as_secs_f32();
        let shown = if motion::enabled() {
            motion::brake(elapsed.min(1.0))
        } else {
            1.0
        };
        let image = preview.image.clone();
        let picture = canvas(
            |_, _, _| (),
            move |bounds, (), window: &mut Window, _: &mut App| {
                paint_picture(&image, bounds, window);
            },
        );
        let sweep = state.sweep().map(|at| self.export_sweep(at, palette));
        stage
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .p(px(20.0))
                    .opacity(shown)
                    // It comes in from the left, as everything does.
                    .left(px(motion::OPEN_DISTANCE * (shown - 1.0)))
                    .child(picture.size_full()),
            )
            .children(sweep)
    }

    /// The colors of the logo, as far as the work is.
    pub(super) fn export_sweep(&self, at: f32, palette: &Palette) -> Div {
        let colors = crate::brand::logo_colors(self.accent);
        let stripe = |behind: f32, color: u32| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(designer_ui::relative(at * 1.06 - behind))
                .w(designer_ui::relative(0.02))
                .bg(rgb(color))
        };
        div()
            .absolute()
            .inset_0()
            // What is still to be done waits in the shade.
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right_0()
                    .left(designer_ui::relative(at))
                    .bg(rgb(palette.well))
                    .opacity(0.6),
            )
            .child(stripe(0.06, colors.outer))
            .child(stripe(0.04, colors.middle))
            .child(stripe(0.02, palette.accent))
    }

    /// The button that does what the window is for.
    pub(super) fn export_button(
        &self,
        icon: Icon,
        label: impl Into<SharedString>,
        ready: bool,
        palette: &Palette,
    ) -> Stateful<Div> {
        let hue = theme::hue(self.accent, self.screen);
        div()
            .id("export-go")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .relative()
            .overflow_hidden()
            .size(px(48.0))
            .rounded(px(metrics::SPACE_M))
            .border_2()
            .border_color(rgb(hue.band))
            .bg(rgb(hue.band))
            .tooltip(tooltip(label, palette))
            .when(!ready, |this| this.opacity(0.45))
            .when(ready, |this| {
                this.tab_index(0)
                    .cursor_pointer()
                    .focus(|style| style.border_color(rgb(palette.focus_ring)))
                    .child(motion::hover(hue.deep, metrics::RADIUS_L))
            })
            .child(icon_image(icon, 0xffffff).size(px(22.0)))
    }

    /// What is selected or the whole page, when something is selected.
    pub(super) fn export_what(&self, palette: &Palette, cx: &mut Context<Self>) -> Option<Div> {
        if self.exporting.film.shown {
            return None;
        }
        let state = &self.exporting;
        let selected = self.selected_nodes().len();
        let options = [
            (strings::export_selection(selected), false),
            (strings::export_page().to_owned(), true),
        ];
        let tabs = options
            .into_iter()
            .enumerate()
            .map(|(index, (label, page))| {
                segment(("export-what", index), palette, state.page == page)
                    .flex_1()
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.exporting.page != page && this.exporting.running.is_none() {
                            this.exporting.page = page;
                            this.exporting.told = None;
                            this.read_export(cx);
                        }
                    }))
            });
        (selected > 0).then(|| {
            div()
                .flex()
                .w(px(320.0))
                .p(px(2.0))
                .rounded(px(7.0))
                .bg(rgb(palette.well))
                .children(tabs)
        })
    }

    fn export_choices(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let state = &self.exporting;
        let busy = state.running.is_some();
        let title = |label: &'static str| {
            div()
                .text_size(px(14.0))
                .font_weight(designer_ui::FontWeight::SEMIBOLD)
                .child(label)
        };
        let well = || {
            div()
                .flex()
                .p(px(2.0))
                .rounded(px(7.0))
                .bg(rgb(palette.well))
        };
        let formats =
            well().children(Format::ALL.into_iter().enumerate().map(|(index, format)| {
                segment(("export-format", index), palette, state.format == format)
                    .flex_1()
                    .child(format.name())
                    .on_click(cx.listener(move |this, _, _, cx| this.set_format(format, cx)))
            }));
        let pixels = |scale: f64| match state.things.as_slice() {
            [thing] => {
                let (width, height) = thing.subject.pixels(scale);
                format!("{width} × {height}")
            }
            _ => String::new(),
        };
        let pdf = state.format == Format::Pdf;
        let details = if pdf {
            self.pdf_choices(palette, cx)
        } else if state.format == Format::Svg {
            let options = [
                (Icon::Pen, strings::export_outlines(), false),
                (Icon::Text, strings::export_editable(), true),
            ];
            div()
                .flex()
                .flex_col()
                .gap(px(metrics::SPACE_S))
                .child(title(strings::export_texts()))
                .child(well().children(options.into_iter().enumerate().map(
                    |(index, (icon, label, editable))| {
                        let chosen = state.editable_text == editable;
                        segment(("export-text", index), palette, chosen)
                            .flex_1()
                            .gap(px(metrics::SPACE_XS))
                            .child(icon_image(icon, palette.text))
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.exporting.editable_text = editable;
                                cx.notify();
                            }))
                    },
                )))
                .child(
                    muted(strings::export_text_hint(state.editable_text), palette)
                        .text_size(px(metrics::TEXT_S)),
                )
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(metrics::SPACE_S))
                .child(title(strings::export_sizes()))
                .child(div().flex().gap(px(metrics::SPACE_S)).children(
                    SCALES.into_iter().enumerate().map(|(index, scale)| {
                        let fits = state.fits(scale);
                        let chosen = state.scales[index] && fits;
                        control(("export-scale", index), palette, false)
                            .flex_1()
                            .flex_col()
                            .justify_center()
                            .h(px(58.0))
                            .bg(rgb(palette.well))
                            .border_2()
                            .when(chosen, |this| this.border_color(rgb(palette.accent)))
                            .when(!fits, |this| {
                                (this.opacity(0.45))
                                    .tooltip(tooltip(strings::export_too_big(), palette))
                            })
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .when(chosen, |this| {
                                        this.font_weight(designer_ui::FontWeight::SEMIBOLD)
                                    })
                                    .child(format!("{scale}x")),
                            )
                            .child(muted(pixels(scale), palette).text_size(px(10.5)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.exporting.scales[index] = !this.exporting.scales[index];
                                this.exporting.told = None;
                                cx.notify();
                            }))
                    }),
                ))
        };
        let mut notes: Vec<Note> = Vec::new();
        if pdf && state.papers.has_blurs() {
            notes.push(Note::SoftPictures);
        }
        if state.format == Format::Svg {
            let kind = usize::from(state.editable_text);
            notes = (state.things.iter())
                .flat_map(|thing| thing.notes[kind].iter().cloned())
                .collect();
            notes.sort();
            notes.dedup();
        }
        let listed = if pdf { 0 } else { LISTED };
        let names = state.things.iter().take(listed).map(|thing| {
            let size = thing.subject.pixels(1.0);
            div()
                .flex()
                .gap(px(metrics::SPACE_S))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(thing.name.clone()),
                )
                .child(
                    muted(format!("{} × {}", size.0, size.1), palette)
                        .flex_none()
                        .text_size(px(metrics::TEXT_S)),
                )
        });
        let more = if pdf {
            0
        } else {
            state.things.len().saturating_sub(LISTED)
        };
        let files = state.files();
        let ready = state.is_ready();
        let label = strings::export_files(files);
        let go = self
            .export_button(Icon::Export, label.clone(), ready, palette)
            .when(ready, |this| {
                this.on_click(cx.listener(|this, _, window, cx| this.export_files(window, cx)))
            });
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(metrics::SPACE_M))
            .w(px(COLUMN))
            .h_full()
            .children(self.film_or_picture(palette, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(metrics::SPACE_XS))
                    .when(pdf, |this| {
                        let name = self.export_name(state.things_are_page());
                        this.child(
                            div()
                                .flex()
                                .gap(px(metrics::SPACE_S))
                                .child(div().flex_1().min_w_0().truncate().child(name))
                                .child(muted(Format::Pdf.name(), palette).flex_none()),
                        )
                    })
                    .children(names)
                    .when(more > 0, |this| {
                        this.child(
                            muted(strings::export_more(more), palette)
                                .text_size(px(metrics::TEXT_S)),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(metrics::SPACE_S))
                    .child(title(strings::export_format()))
                    .child(formats),
            )
            .child(details)
            .child(
                div()
                    .id("export-notes")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(metrics::SPACE_S))
                    .children(notes.iter().map(|note| {
                        div()
                            .flex()
                            .gap(px(metrics::SPACE_S))
                            .child(
                                div()
                                    .flex_none()
                                    .mt(px(5.0))
                                    .size(px(6.0))
                                    .rounded_full()
                                    .bg(rgb(palette.accent)),
                            )
                            .child(
                                muted(strings::export_note(note), palette)
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(metrics::TEXT_S)),
                            )
                    })),
            )
            .child(if pdf {
                self.pdf_foot(palette, cx)
            } else {
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(metrics::SPACE_M))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(metrics::TEXT_S))
                            .child(match (&state.told, busy) {
                                (_, true) => strings::export_working().to_owned(),
                                (Some(told), _) => told.clone(),
                                (None, _) => label,
                            }),
                    )
                    .child(go)
            })
    }

    /// What an assistive program is told of the window.
    pub(super) fn export_told(&self) -> ExportTold {
        let state = &self.exporting;
        if state.film.shown {
            return self.film_told();
        }
        let mut choices: Vec<_> = (Format::ALL.into_iter())
            .map(|format| (format.name(), state.format == format))
            .collect();
        let summary = if state.format == Format::Pdf {
            let (summary, more) = self.papers_told();
            choices.extend(more);
            summary
        } else {
            let names: Vec<&str> = (state.things.iter()).map(|thing| &*thing.name).collect();
            let told = (state.told.clone()).unwrap_or_else(|| strings::export_files(state.files()));
            format!("{}. {told}", names.join(", "))
        };
        if state.format == Format::Png {
            choices.extend(["1x", "2x", "3x"].into_iter().zip(state.scales));
        }
        ExportTold {
            summary,
            choices: (choices.into_iter().enumerate())
                .map(|(index, (label, on))| (A11Y_EXPORT_BASE + index as u64, label, on))
                .chain(self.kinds_told())
                .collect(),
            ready: state.is_ready(),
        }
    }

    /// Change the kind of file.
    fn set_format(&mut self, format: Format, cx: &mut Context<Self>) {
        if self.exporting.running.is_some() || self.exporting.format == format {
            return;
        }
        self.exporting.format = format;
        self.exporting.told = None;
        if format == Format::Pdf {
            self.open_papers(cx);
        }
        cx.notify();
    }

    /// Change a choice from an assistive program: the formats and then the
    /// scales, or what a PDF has.
    pub(super) fn choose_export(&mut self, index: usize, cx: &mut Context<Self>) {
        match index {
            0..3 => self.set_format(Format::ALL[index], cx),
            index if self.exporting.format == Format::Pdf => self.choose_papers(index - 3, cx),
            index => {
                if let Some(chosen) = self.exporting.scales.get_mut(index - 3) {
                    *chosen = !*chosen;
                }
            }
        }
        cx.notify();
    }
}

fn state_is(shell: &Shell, ticket: u64) -> bool {
    shell.exporting.ticket == ticket && shell.dialog == Some(Dialog::Export)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_have_names_that_windows_takes() {
        for (name, file) in [
            ("Botón", "Botón"),
            ("a/b: c?", "a-b- c-"),
            ("  ", "export"),
            ("final...", "final"),
            ("CON", "_CON"),
            ("com1.x", "_com1.x"),
            ("Comida", "Comida"),
        ] {
            assert_eq!(file_name(name), file);
        }
        assert_eq!(file_name(&"á".repeat(300)).chars().count(), 80);
    }

    #[test]
    fn files_of_a_folder_never_take_the_place_of_others() {
        let folder = std::env::temp_dir().join(format!("designer-free-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        std::fs::write(folder.join("Card.png"), b"x").expect("file");
        let second = free_path(&folder, "Card", ".png", &[]);
        assert_eq!(second, folder.join("Card 2.png"));
        let third = free_path(&folder, "CARD", ".png", &[second]);
        assert_eq!(third, folder.join("CARD 3.png"));
        assert_eq!(
            free_path(&folder, "Card", &Output::Png(2.0).ending(), &[]),
            folder.join("Card@2x.png")
        );
        std::fs::remove_dir_all(folder).expect("clean");
    }

    #[test]
    fn what_is_see_through_shows_the_squares() {
        let mut picture = image::RgbaImage::new(SQUARE * 2, 1);
        picture.put_pixel(0, 0, image::Rgba([10, 20, 30, 255]));
        put_squares(&mut picture, false);
        let pixels = picture.as_raw();
        assert_eq!(pixels[..8], [30, 20, 10, 255, 255, 255, 255, 255]);
        assert_eq!(pixels[(SQUARE * 4) as usize..][..4], [232, 232, 232, 255]);
    }

    #[test]
    fn the_number_of_files_follows_the_choices() {
        let mut state = Exporting::new(false);
        assert_eq!(state.files(), 0);
        let document = sample_document();
        state.things = read(&document.pages[0], &[], "Page");
        assert_eq!((state.files(), state.is_ready()), (1, true));
        state.scales = [true, true, true];
        assert_eq!(state.files(), 3);
        state.scales = [false; 3];
        assert!(!state.is_ready());
        state.format = Format::Svg;
        assert_eq!(state.files(), 1);
        state.format = Format::Pdf;
        assert_eq!(state.files(), 0);
    }
}
