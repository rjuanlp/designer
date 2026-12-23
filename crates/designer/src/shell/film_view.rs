//! The export window on an animation: which part of it, as which file, and how
//! good. The frames are drawn by the same code as the canvas.

use std::{
    cell::RefCell,
    collections::HashMap,
    io::BufWriter,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use super::export_view::{file_name, free_path, paint_picture, put_squares, with_exporter};
use super::pieces::switch;
use super::*;
use crate::accessibility::A11Y_FILM_BASE;
use crate::motion;
use designer_gpu_bridge::Mp4;
use designer_render::{
    RenderContext,
    export::{Assets, MAX_SIDE, Subject},
    film::{
        Apng, Colors, Film, Gif, Memory, Pictures, Progress, Shape, Sink, estimate, record, samples,
    },
};
use designer_ui::RenderImage;

/// Longest side of the picture shown, in pixels.
const PREVIEW_SIDE: u32 = 960;
/// The shortest part that can be taken, in milliseconds.
const SHORTEST: u32 = 100;
/// How near a handle the pointer takes it, in interface pixels.
const REACH: f32 = 12.0;
/// The least the sweep over the picture takes, so that it can be seen.
const SWEEP: Duration = Duration::from_millis(520);
const BAR: f32 = 32.0;
const HANDLE: f32 = 8.0;
/// A change of mind waits this long before the size is worked out again.
const SETTLE: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Format {
    #[default]
    Mp4,
    Gif,
    Apng,
    Frames,
}

impl Format {
    const ALL: [Self; 4] = [Self::Mp4, Self::Gif, Self::Apng, Self::Frames];

    fn name(self) -> &'static str {
        match self {
            Self::Mp4 => "MP4",
            Self::Gif => "GIF",
            Self::Apng => "APNG",
            Self::Frames => "PNG",
        }
    }

    /// The extension of its files.
    fn extension(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Gif => "gif",
            // The one that every program opens.
            Self::Apng | Self::Frames => "png",
        }
    }

    /// Lengths offered for the short side.
    fn sizes(self) -> &'static [(u32, &'static str)] {
        match self {
            Self::Gif => &[(480, "480"), (720, "720"), (1080, "1080")],
            _ => &[(720, "720"), (1080, "1080"), (1440, "1440"), (2160, "4K")],
        }
    }

    /// Frames offered for each second. A GIF counts in hundredths.
    fn rates(self) -> &'static [(u32, &'static str)] {
        match self {
            Self::Gif => &[(15, "15"), (25, "25"), (50, "50")],
            _ => &[(24, "24"), (30, "30"), (60, "60")],
        }
    }

    fn loses(self) -> bool {
        matches!(self, Self::Mp4 | Self::Gif)
    }

    fn can_be_clear(self) -> bool {
        self != Self::Mp4
    }

    fn can_repeat(self) -> bool {
        matches!(self, Self::Gif | Self::Apng)
    }

    /// How many frames in a row tell what the others take.
    fn run(self) -> u32 {
        match self {
            Self::Mp4 => 8,
            _ => 2,
        }
    }
}

/// What the user chose for one format, which it keeps.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Choices {
    short: u32,
    fps: u32,
    quality: f32,
    clear: bool,
    endless: bool,
}

impl Choices {
    fn of(format: Format) -> Self {
        match format {
            Format::Gif => Self {
                short: 720,
                fps: 25,
                quality: 0.7,
                clear: false,
                endless: true,
            },
            _ => Self {
                short: 1080,
                fps: 60,
                quality: 0.8,
                clear: format.can_be_clear(),
                endless: true,
            },
        }
    }
}

/// What can be dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Grip {
    Start,
    End,
    Head,
    Quality,
}

/// Where something that is dragged over is painted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Rail {
    Time,
    Quality,
}

struct Shown {
    image: Arc<RenderImage>,
    time: u32,
    clear: bool,
}

struct Making {
    since: Instant,
    progress: Arc<Progress>,
    frames: u32,
    result: Option<String>,
}

/// What the export window has open of an animation.
pub(super) struct Filming {
    /// The window is about the animation, and not about a picture.
    pub shown: bool,
    format: Format,
    choices: [Choices; 4],
    /// The selected layer alone, instead of the page.
    layer: bool,
    film: Option<Film>,
    assets: Assets,
    name: String,
    /// How long the whole animation is.
    duration: u32,
    range: (u32, u32),
    time: u32,
    /// Since when it plays, and from which moment.
    playing: Option<(Instant, u32)>,
    picture: Option<Shown>,
    drawing: bool,
    /// Tells the latest reading from those before.
    ticket: u64,
    grip: Option<Grip>,
    rails: Rc<RefCell<HashMap<Rail, Bounds<Pixels>>>>,
    /// About how many bytes it takes, once it is known.
    guess: Option<u64>,
    /// Since when it is wanted, and what stops the one before.
    guess_since: Option<Instant>,
    guessing: Arc<AtomicBool>,
    making: Option<Making>,
    told: Option<String>,
}

impl Default for Filming {
    fn default() -> Self {
        Self {
            shown: false,
            format: Format::default(),
            choices: Format::ALL.map(Choices::of),
            layer: false,
            film: None,
            assets: Assets::default(),
            name: String::new(),
            duration: 0,
            range: (0, 0),
            time: 0,
            playing: None,
            picture: None,
            drawing: false,
            ticket: 0,
            grip: None,
            rails: Rc::default(),
            guess: None,
            guess_since: None,
            guessing: Arc::default(),
            making: None,
            told: None,
        }
    }
}

impl Filming {
    fn chosen(&self) -> &Choices {
        &self.choices[self.format as usize]
    }

    fn chosen_mut(&mut self) -> &mut Choices {
        &mut self.choices[self.format as usize]
    }

    /// Something chosen changed what comes out.
    fn changed(&mut self) {
        self.told = None;
        self.guess = None;
        self.guess_since = Some(Instant::now());
        self.guessing.store(true, Ordering::Relaxed);
    }

    /// Without what is behind, if the format can.
    fn clear(&self) -> bool {
        self.format.can_be_clear() && self.chosen().clear
    }

    /// The film as it is chosen, and how it is written.
    fn wanted(&self) -> Option<(Film, Shape)> {
        let chosen = self.chosen();
        let film = (self.film.clone()?)
            .between(self.range.0, self.range.1)
            .on_page(!self.clear());
        let video = self.format == Format::Mp4;
        let longest = if video { Mp4::LONGEST } else { MAX_SIDE };
        let shape = Shape {
            size: film.size(chosen.short, longest, video),
            fps: chosen.fps,
            frames: film.frames(chosen.fps),
            endless: self.format.can_repeat() && chosen.endless,
        };
        Some((film, shape))
    }

    fn is_ready(&self) -> bool {
        self.film.is_some() && self.making.is_none()
    }

    /// The moment that shows, which moves on while it plays.
    fn now(&self) -> u32 {
        let Some((since, from)) = self.playing else {
            return self.time;
        };
        let length = (self.range.1 - self.range.0).max(1);
        let gone = from - self.range.0 + since.elapsed().as_millis() as u32;
        self.range.0 + gone % length
    }

    /// How far the sweep is, from 0 to 1.
    fn sweep(&self) -> Option<f32> {
        let making = self.making.as_ref()?;
        let real = making.progress.done.load(Ordering::Relaxed) as f32 / making.frames as f32;
        // The end of the file comes after its last frame.
        let real = if making.result.is_some() {
            1.0
        } else {
            real.min(0.99)
        };
        let length = motion::duration(SWEEP).as_secs_f32();
        let shown = motion::sweep(making.since.elapsed().as_secs_f32() / length);
        Some(real.min(shown))
    }
}

/// The part of a length that a pointer is at.
fn along(rail: Bounds<Pixels>, x: Pixels) -> f32 {
    (f32::from(x - rail.left()) / f32::from(rail.size.width).max(1.0)).clamp(0.0, 1.0)
}

/// Where the ends of the part go when one of them is taken to a moment.
fn trimmed((start, end): (u32, u32), from_start: bool, time: u32, duration: u32) -> (u32, u32) {
    let shortest = SHORTEST.min(duration);
    if from_start {
        (time.min(end.saturating_sub(shortest)), end)
    } else {
        (
            start,
            time.clamp((start + shortest).min(duration), duration),
        )
    }
}

/// Moves by hand go by hundredths of a second.
fn rounded(part: f32, duration: u32) -> u32 {
    let time = f64::from(part) * f64::from(duration);
    (((time / 10.0).round() * 10.0) as u32).min(duration)
}

/// Windows writes the video.
struct Video(Mp4);

impl Sink for Video {
    fn frame(&mut self, pixels: Vec<u8>) -> Result<(), String> {
        self.0.frame(&pixels)
    }
    fn finish(self: Box<Self>) -> Result<(), String> {
        self.0.finish()
    }
}

/// How many colors a GIF has.
fn colors_of(quality: f32) -> usize {
    64 + (quality.clamp(0.0, 1.0) * 191.0) as usize
}

/// A name that nothing has in the folder of a file, with its extension.
fn unfinished(path: &Path) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ending = path.extension().unwrap_or_default().to_string_lossy();
    let folder = path.parent().unwrap_or(Path::new("."));
    free_path(
        folder,
        &format!("~{stem}-{}", std::process::id()),
        &format!(".{ending}"),
        &[],
    )
}

/// What a file with these frames takes.
fn weigh(
    format: Format,
    choices: Choices,
    colors: &Option<Colors>,
    shape: Shape,
    frames: Vec<Vec<u8>>,
) -> Result<usize, String> {
    if format == Format::Mp4 {
        let path = unfinished(&std::env::temp_dir().join("designer.mp4"));
        let written = Mp4::new(&path, shape.size, shape.fps, choices.quality).and_then(|mut to| {
            frames.iter().try_for_each(|pixels| to.frame(pixels))?;
            to.finish()
        });
        let length = std::fs::metadata(&path).map_or(0, |file| file.len());
        // It is only there to be weighed.
        let _ = std::fs::remove_file(&path);
        return written.map(|()| length as usize);
    }
    let to = Memory::default();
    let mut sink: Box<dyn Sink> = match colors {
        Some(colors) => Box::new(Gif::new(to.clone(), shape, colors.clone(), choices.clear)?),
        None => Box::new(Apng::new(to.clone(), shape)?),
    };
    frames
        .into_iter()
        .try_for_each(|pixels| sink.frame(pixels))?;
    sink.finish()?;
    Ok(to.length())
}

impl Shell {
    /// Whether the page has something that moves.
    fn page_moves(&self) -> bool {
        let Some(page) = self.session.document().page(self.page) else {
            return false;
        };
        let animation = &page.animation;
        !(animation.tracks.is_empty()
            && animation.morph_tracks.is_empty()
            && animation.sequences.is_empty())
    }

    /// Which face the export window opens with.
    pub(super) fn open_film(&mut self) {
        let shown = self.screen == Screen::Animate && self.page_moves();
        let filming = &mut self.exporting.film;
        filming.shown = shown || filming.making.is_some();
        filming.layer = false;
        filming.told = None;
        filming.playing = None;
        filming.time = self.animation.time_ms;
        filming.film = None;
        filming.range = (0, 0);
    }

    /// Look at what there is to film.
    pub(super) fn read_film(&mut self, cx: &mut Context<Self>) {
        let mut pages = self.session.document().pages.iter();
        let Some(page) = pages.find(|page| page.id == self.page).cloned() else {
            return;
        };
        let name = self.document_name();
        let assets = self.session.document().assets.clone();
        let layer = self.selection.filter(|_| self.exporting.film.layer);
        let name = match layer.and_then(|layer| page.node(layer)) {
            Some(node) => node.name.clone(),
            None if self.session.document().pages.len() > 1 => format!("{name} - {}", page.name),
            None => name,
        };
        let filming = &mut self.exporting.film;
        filming.ticket += 1;
        filming.assets = assets;
        filming.name = file_name(&name);
        filming.duration = page.animation.duration_ms;
        if filming.range.1 == 0 {
            filming.range = (0, filming.duration);
        }
        filming.time = filming.time.min(filming.duration);
        let ticket = filming.ticket;
        cx.spawn(async move |this, cx| {
            let work = cx.background_spawn(async move {
                Film::new(page, layer, &mut RenderContext::default())
            });
            let film = work.await;
            this.update(cx, |this, cx| {
                let filming = &mut this.exporting.film;
                if filming.ticket != ticket {
                    return;
                }
                if film.is_none() {
                    filming.told = Some(strings::export_nothing().to_owned());
                }
                filming.film = film;
                let told = filming.told.take();
                filming.changed();
                filming.told = told;
                this.forget_film_picture(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub(super) fn forget_film_picture(&mut self, cx: &mut Context<Self>) {
        if let Some(shown) = self.exporting.film.picture.take() {
            // Later, because the window being updated cannot be reached now.
            cx.defer(move |cx| cx.drop_image(shown.image, None));
        }
    }

    /// Free what the window used of the film.
    pub(super) fn rest_film(&mut self, cx: &mut Context<Self>) {
        self.forget_film_picture(cx);
        let filming = &mut self.exporting.film;
        filming.film = None;
        filming.assets.clear();
    }

    /// Whether something of the film is moving; also asks for the picture
    /// and the size that are missing, and finishes the sweep.
    pub(super) fn film_moving(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.dialog == Some(Dialog::Export) && self.exporting.film.shown;
        let filming = &mut self.exporting.film;
        if filming.sweep().is_some_and(|at| at >= 1.0)
            && let Some(result) = (filming.making.as_mut()).and_then(|making| making.result.take())
        {
            filming.making = None;
            self.status = Some(result.clone().into());
            filming.told = Some(result);
        }
        if !open {
            filming.playing = None;
            filming.guessing.store(true, Ordering::Relaxed);
            return filming.making.is_some();
        }
        if filming.making.is_some() {
            filming.time = filming.now();
            filming.playing = None;
        }
        let settling = filming.guess_since;
        if settling.is_some_and(|since| since.elapsed() > SETTLE)
            && filming.grip.is_none()
            && filming.is_ready()
        {
            filming.guess_since = None;
            self.guess_film(cx);
        }
        self.draw_film(cx);
        let filming = &self.exporting.film;
        filming.playing.is_some() || filming.making.is_some() || settling.is_some()
    }

    /// Draw the moment that shows, one after another.
    fn draw_film(&mut self, cx: &mut Context<Self>) {
        let device = self.canvas.borrow().device();
        let shared = self.exporting.exporter.clone();
        let dark = self.dark;
        let filming = &mut self.exporting.film;
        let (time, clear) = (filming.now(), filming.clear());
        let there = (filming.picture.as_ref())
            .is_some_and(|shown| (shown.time, shown.clear) == (time, clear));
        let Some(film) = filming.film.clone().filter(|_| !there && !filming.drawing) else {
            return;
        };
        if device.is_none() {
            return;
        }
        filming.drawing = true;
        let film = film.on_page(!clear);
        let (ticket, assets) = (filming.ticket, filming.assets.clone());
        cx.spawn(async move |this, cx| {
            let work = cx.background_spawn(async move {
                let size = film.size(PREVIEW_SIDE, PREVIEW_SIDE, false);
                let subject = film.at(time);
                let pixels = with_exporter(&shared, device, |exporter| {
                    exporter.picture(&subject, &assets, size)
                })?;
                let mut picture = image::RgbaImage::from_raw(size.0, size.1, pixels)
                    .ok_or_else(|| strings::canvas_unavailable().to_owned())?;
                put_squares(&mut picture, dark);
                let frame = image::Frame::new(picture);
                Ok::<_, String>(Arc::new(RenderImage::new(vec![frame])))
            });
            let drawn = work.await;
            this.update(cx, |this, cx| {
                this.exporting.used = Some(Instant::now());
                this.exporting.film.drawing = false;
                if this.exporting.film.ticket == ticket {
                    match drawn {
                        Ok(image) => {
                            this.forget_film_picture(cx);
                            this.exporting.film.picture = Some(Shown { image, time, clear });
                        }
                        Err(error) => {
                            // It is not asked for again and again.
                            this.exporting.film.film = None;
                            this.exporting.film.told = Some(strings::export_failed(&error));
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Work out about how much the file takes, from some of its frames.
    fn guess_film(&mut self, cx: &mut Context<Self>) {
        let device = self.canvas.borrow().device();
        let shared = self.exporting.exporter.clone();
        let filming = &mut self.exporting.film;
        filming.guessing.store(true, Ordering::Relaxed);
        if filming.format == Format::Frames {
            return;
        }
        let Some((film, shape)) = filming.wanted() else {
            return;
        };
        let stop = Arc::new(AtomicBool::new(false));
        filming.guessing = stop.clone();
        let (format, choices) = (filming.format, *filming.chosen());
        let assets = filming.assets.clone();
        let mine = stop.clone();
        cx.spawn(async move |this, cx| {
            let work = cx.background_spawn(async move {
                let mut draw = |subject: &Subject, size: (u32, u32)| {
                    if stop.load(Ordering::Relaxed) {
                        return Err(String::new());
                    }
                    with_exporter(&shared, device.clone(), |exporter| {
                        exporter.picture(subject, &assets, size)
                    })
                };
                let colors = match format {
                    Format::Gif => {
                        let samples = samples(&film, &mut draw)?;
                        Some(Colors::of(&samples, colors_of(choices.quality)))
                    }
                    _ => None,
                };
                estimate(&film, shape, format.run(), draw, |shape, frames| {
                    weigh(format, choices, &colors, shape, frames)
                })
            });
            let guess = work.await;
            this.update(cx, |this, cx| {
                this.exporting.used = Some(Instant::now());
                let filming = &mut this.exporting.film;
                if Arc::ptr_eq(&filming.guessing, &mine) && !mine.load(Ordering::Relaxed) {
                    // Without it, there is just no number.
                    filming.guess = guess.ok();
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Ask where the film goes and make it.
    pub(super) fn export_film(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let filming = &self.exporting.film;
        let Some((film, shape)) = filming.wanted().filter(|_| filming.is_ready()) else {
            return;
        };
        let folder = (self.session.path().and_then(Path::parent))
            .map(Path::to_owned)
            .or_else(std::env::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let (format, name) = (filming.format, filming.name.clone());
        let extension = format.extension();
        if format == Format::Frames {
            let chosen = cx.prompt_for_paths(PathPromptOptions {
                files: false,
                directories: true,
                multiple: false,
                prompt: Some(strings::export_folder().into()),
            });
            cx.spawn_in(window, async move |this, cx| {
                let Ok(chosen) = chosen.await else { return };
                this.update(cx, |this, cx| match chosen {
                    Ok(paths) => {
                        if let Some(place) = paths.and_then(|paths| paths.into_iter().next()) {
                            this.make_film(free_path(&place, &name, "", &[]), film, shape, cx);
                        }
                    }
                    Err(error) => this.film_failed(strings::dialog_failed(&error), cx),
                })
                .ok();
            })
            .detach();
            return;
        }
        let chosen = cx.prompt_for_new_path(&folder, Some(&format!("{name}.{extension}")));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(chosen) = chosen.await else { return };
            this.update(cx, |this, cx| match chosen {
                Ok(Some(path)) => {
                    let right =
                        (path.extension()).is_some_and(|end| end.eq_ignore_ascii_case(extension));
                    let path = if right {
                        path
                    } else {
                        // The question of the system was about another name.
                        let stem = path.file_name().unwrap_or_default().to_string_lossy();
                        let folder = path.parent().unwrap_or(Path::new("."));
                        free_path(folder, &stem, &format!(".{extension}"), &[])
                    };
                    this.make_film(path, film, shape, cx);
                }
                Ok(None) => {}
                Err(error) => this.film_failed(strings::dialog_failed(&error), cx),
            })
            .ok();
        })
        .detach();
    }

    fn film_failed(&mut self, told: String, cx: &mut Context<Self>) {
        self.exporting.film.told = Some(told);
        cx.notify();
    }

    /// Make the film in other threads. What was there is only replaced when
    /// it is whole.
    fn make_film(&mut self, path: PathBuf, film: Film, shape: Shape, cx: &mut Context<Self>) {
        let device = self.canvas.borrow().device();
        let shared = self.exporting.exporter.clone();
        let filming = &mut self.exporting.film;
        if filming.making.is_some() {
            return;
        }
        let (format, choices) = (filming.format, *filming.chosen());
        let (clear, assets) = (filming.clear(), filming.assets.clone());
        let progress = Arc::new(Progress::default());
        filming.guessing.store(true, Ordering::Relaxed);
        filming.told = None;
        filming.making = Some(Making {
            since: Instant::now(),
            progress: progress.clone(),
            frames: shape.frames,
            result: None,
        });
        let place = path.clone();
        cx.spawn(async move |this, cx| {
            let work = cx.background_spawn(async move {
                let mut draw = |subject: &Subject, size: (u32, u32)| {
                    with_exporter(&shared, device.clone(), |exporter| {
                        exporter.picture(subject, &assets, size)
                    })
                };
                let folder = format == Format::Frames;
                let partial = if folder {
                    path.clone()
                } else {
                    unfinished(&path)
                };
                let failed = |error: std::io::Error| format!("{}: {error}", path.display());
                if folder {
                    std::fs::create_dir(&partial).map_err(failed)?;
                }
                let colors = match format {
                    Format::Gif => {
                        let samples = samples(&film, &mut draw)?;
                        Some(Colors::of(&samples, colors_of(choices.quality)))
                    }
                    _ => None,
                };
                let to = partial.clone();
                let open = move || -> Result<Box<dyn Sink>, String> {
                    let file = || {
                        let file = std::fs::File::create(&to);
                        (file.map(BufWriter::new))
                            .map_err(|error| format!("{}: {error}", to.display()))
                    };
                    Ok(match (format, colors) {
                        (Format::Mp4, _) => Box::new(Video(Mp4::new(
                            &to,
                            shape.size,
                            shape.fps,
                            choices.quality,
                        )?)),
                        (Format::Gif, Some(colors)) => {
                            Box::new(Gif::new(file()?, shape, colors, clear)?)
                        }
                        (Format::Frames, _) => Box::new(Pictures::new(&to, shape)),
                        _ => Box::new(Apng::new(file()?, shape)?),
                    })
                };
                let mut result = record(&film, shape, &progress, open, draw);
                if result == Ok(true) && !folder {
                    result = (std::fs::rename(&partial, &path).map_err(failed)).map(|()| true);
                }
                if result != Ok(true) {
                    // Half a film is of no use to anyone. All of it was made
                    // here, in a place where there was nothing.
                    let _ = if folder {
                        std::fs::remove_dir_all(&partial)
                    } else {
                        std::fs::remove_file(&partial)
                    };
                }
                result
            });
            let result = work.await;
            this.update(cx, |this, cx| {
                this.exporting.used = Some(Instant::now());
                let filming = &mut this.exporting.film;
                match (result, &mut filming.making) {
                    (Ok(true), Some(making)) => {
                        making.result = Some(strings::exported(1, &place));
                    }
                    (Ok(_), _) => {
                        filming.making = None;
                        filming.told = Some(strings::film_cancelled().to_owned());
                    }
                    (Err(error), _) => {
                        filming.making = None;
                        let told = strings::export_failed(&error);
                        this.status = Some(told.clone().into());
                        this.exporting.film.told = Some(told);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn cancel_film(&mut self, cx: &mut Context<Self>) {
        if let Some(making) = &self.exporting.film.making {
            making.progress.cancelled.store(true, Ordering::Relaxed);
        }
        cx.notify();
    }

    fn toggle_film(&mut self, cx: &mut Context<Self>) {
        let filming = &mut self.exporting.film;
        filming.time = filming.now();
        filming.playing = match filming.playing {
            Some(_) => None,
            None => {
                let inside = (filming.range.0..filming.range.1).contains(&filming.time);
                let from = if inside {
                    filming.time
                } else {
                    filming.range.0
                };
                Some((Instant::now(), from))
            }
        };
        cx.notify();
    }

    /// Take what is under the pointer: an end of the part, or the moment.
    fn grip_film(&mut self, rail: Rail, x: Pixels, cx: &mut Context<Self>) {
        let filming = &mut self.exporting.film;
        if filming.making.is_some() {
            return;
        }
        let Some(area) = filming.rails.borrow().get(&rail).copied() else {
            return;
        };
        filming.grip = Some(match rail {
            Rail::Quality => Grip::Quality,
            Rail::Time => {
                let place = |time: u32| {
                    let part = time as f32 / filming.duration.max(1) as f32;
                    (f32::from(area.left()) + part * f32::from(area.size.width) - f32::from(x))
                        .abs()
                };
                let (start, end) = (place(filming.range.0), place(filming.range.1));
                if start.min(end) > REACH {
                    Grip::Head
                } else if start < end {
                    Grip::Start
                } else {
                    Grip::End
                }
            }
        });
        self.drag_film(x, cx);
    }

    fn drag_film(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let filming = &mut self.exporting.film;
        let Some(grip) = filming.grip else {
            return;
        };
        let rail = if grip == Grip::Quality {
            Rail::Quality
        } else {
            Rail::Time
        };
        let Some(area) = filming.rails.borrow().get(&rail).copied() else {
            return;
        };
        let part = along(area, x);
        let time = rounded(part, filming.duration);
        match grip {
            Grip::Quality => {
                filming.chosen_mut().quality = part;
                filming.changed();
            }
            Grip::Head => {
                filming.playing = None;
                filming.time = time.clamp(filming.range.0, filming.range.1);
            }
            Grip::Start | Grip::End => {
                filming.playing = None;
                let start = grip == Grip::Start;
                filming.range = trimmed(filming.range, start, time, filming.duration);
                // The end that moves is what one wants to see.
                filming.time = if start {
                    filming.range.0
                } else {
                    filming.range.1
                };
                filming.changed();
            }
        }
        cx.notify();
    }

    // The window.

    /// A picture or the animation, when there is one.
    pub(super) fn film_or_picture(&self, palette: &Palette, cx: &mut Context<Self>) -> Option<Div> {
        let options = [
            (Icon::InsertImage, strings::export_picture(), false),
            (Icon::Timeline, strings::export_animation(), true),
        ];
        self.page_moves().then(|| {
            film_well(palette).children(options.into_iter().enumerate().map(
                |(index, (icon, label, film))| {
                    segment(
                        ("export-kind", index),
                        palette,
                        self.exporting.film.shown == film,
                    )
                    .flex_1()
                    .gap(px(metrics::SPACE_XS))
                    .child(icon_image(icon, palette.text))
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| this.show_film(film, cx)))
                },
            ))
        })
    }

    fn show_film(&mut self, film: bool, cx: &mut Context<Self>) {
        let state = &mut self.exporting;
        if state.film.shown == film || state.film.making.is_some() {
            return;
        }
        state.film.shown = film;
        self.read_shown(cx);
    }

    pub(super) fn film_window(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let filming = &self.exporting.film;
        let body = div()
            .flex()
            .flex_1()
            .min_h_0()
            .gap(px(24.0))
            .px(px(28.0))
            .pt(px(metrics::SPACE_M))
            .pb(px(metrics::SPACE_M))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .flex_col()
                    .gap(px(metrics::SPACE_M))
                    .child(self.film_stage(palette))
                    .child(self.film_time(palette, cx)),
            )
            .child(self.film_choices(palette, cx));
        let shell = cx.weak_entity();
        let follow = canvas(
            |_, _, _| (),
            move |_, (), window: &mut Window, _: &mut App| {
                let moved = shell.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == designer_ui::DispatchPhase::Capture {
                        let _ = moved.update(cx, |this, cx| this.drag_film(event.position.x, cx));
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase == designer_ui::DispatchPhase::Capture
                        && event.button == MouseButton::Left
                    {
                        let _ = shell.update(cx, |this, cx| {
                            this.exporting.film.grip = None;
                            cx.notify();
                        });
                    }
                });
            },
        );
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(self.dialog_heading(Dialog::Export, palette, cx))
            .child(body)
            .child(self.film_foot(palette, cx))
            .when(filming.grip.is_some(), |this| {
                this.child(follow.absolute().top_0().left_0().size_0())
            })
    }

    fn film_stage(&self, palette: &Palette) -> Div {
        let filming = &self.exporting.film;
        let stage = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .rounded(px(metrics::RADIUS_L))
            .bg(rgb(palette.well));
        let Some(shown) = &filming.picture else {
            let text = match (&filming.film, &filming.told) {
                (None, Some(told)) => told.clone(),
                _ => strings::export_preparing().to_owned(),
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
        let image = shown.image.clone();
        let picture = canvas(
            |_, _, _| (),
            move |bounds, (), window: &mut Window, _: &mut App| {
                paint_picture(&image, bounds, window);
            },
        );
        stage
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .p(px(20.0))
                    .child(picture.size_full()),
            )
            .children(filming.sweep().map(|at| self.export_sweep(at, palette)))
    }

    /// The part of the animation that is taken, and how long it is.
    fn film_time(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let filming = &self.exporting.film;
        let playing = filming.playing.is_some();
        let part = |time: u32| designer_ui::relative(time as f32 / filming.duration.max(1) as f32);
        let (start, end) = filming.range;
        let ready = filming.is_ready();
        let (icon, label) = if playing {
            (Icon::Pause, strings::pause())
        } else {
            (Icon::Play, strings::play())
        };
        let play = command(
            "film-play",
            icon,
            label,
            ready,
            palette,
            cx.listener(|this, _, _, cx| this.toggle_film(cx)),
        );
        let handle = |time: u32| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(part(time))
                .ml(px(-HANDLE / 2.0))
                .w(px(HANDLE))
                .rounded(px(HANDLE / 2.0))
                .bg(rgb(palette.accent))
                .child(
                    // What it is held by.
                    div()
                        .absolute()
                        .left(px(HANDLE / 2.0 - 1.0))
                        .top(px(BAR / 2.0 - 5.0))
                        .w(px(2.0))
                        .h(px(10.0))
                        .rounded_full()
                        .bg(rgb(palette.panel)),
                )
        };
        let bar = div()
            .relative()
            .size_full()
            .child(
                div()
                    .absolute()
                    .top(px(4.0))
                    .bottom(px(4.0))
                    .left_0()
                    .right_0()
                    .rounded(px(metrics::RADIUS))
                    .bg(rgb(palette.well)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(4.0))
                    .bottom(px(4.0))
                    .left(part(start))
                    .w(part(end - start))
                    .bg(rgb(palette.accent))
                    .opacity(0.3),
            )
            .child(
                div()
                    .absolute()
                    .top(px(-2.0))
                    .bottom(px(-2.0))
                    .left(part(filming.now().clamp(start, end)))
                    .ml(px(-1.0))
                    .w(px(2.0))
                    .rounded_full()
                    .bg(rgb(palette.text)),
            )
            .child(handle(start))
            .child(handle(end))
            .child(self.film_rail(Rail::Time));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(metrics::SPACE_S))
            .child(play)
            .child(
                div()
                    .id("film-time")
                    .flex_1()
                    .h(px(BAR))
                    // The ends stick out of the bar.
                    .px(px(HANDLE / 2.0))
                    .when(ready, |this| {
                        this.cursor_pointer().on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, event: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                this.grip_film(Rail::Time, event.position.x, cx);
                            }),
                        )
                    })
                    .child(bar),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .justify_end()
                    .w(px(48.0))
                    .child(strings::seconds(end - start)),
            )
    }

    /// Remember where what is dragged over is painted.
    fn film_rail(&self, rail: Rail) -> impl IntoElement + use<> {
        let rails = self.exporting.film.rails.clone();
        canvas(
            move |bounds, _, _| {
                rails.borrow_mut().insert(rail, bounds);
            },
            |_, (), _, _| (),
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    fn film_choices(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let filming = &self.exporting.film;
        let (format, chosen) = (filming.format, *filming.chosen());
        let group = |label: &'static str, content: AnyElement| {
            div()
                .flex()
                .flex_col()
                .flex_none()
                .gap(px(metrics::SPACE_XS))
                .child(
                    div()
                        .text_size(px(metrics::TEXT_S))
                        .font_weight(designer_ui::FontWeight::SEMIBOLD)
                        .child(label),
                )
                .child(content)
        };
        let cards = Format::ALL.map(|other| self.film_card(other, palette, cx));
        let [first, second, third, fourth] = cards;
        let pair = |one: AnyElement, other: AnyElement| {
            div()
                .flex()
                .gap(px(metrics::SPACE_XS))
                .children([one, other])
        };
        let cards = div()
            .flex()
            .flex_col()
            .gap(px(metrics::SPACE_XS))
            .child(pair(first, second))
            .child(pair(third, fourth));
        let sizes = film_well(palette).children(format.sizes().iter().enumerate().map(
            |(index, &(short, label))| {
                film_segment(("film-size", index), palette, chosen.short == short)
                    .flex_1()
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.choose_film(|chosen| chosen.short = short, cx);
                    }))
            },
        ));
        let rates = film_well(palette).children(format.rates().iter().enumerate().map(
            |(index, &(fps, label))| {
                film_segment(("film-rate", index), palette, chosen.fps == fps)
                    .flex_1()
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.choose_film(|chosen| chosen.fps = fps, cx);
                    }))
            },
        ));
        let toggle = |id: &'static str, label: &'static str, on: bool| {
            control(id, palette, false)
                .justify_between()
                .child(label)
                .child(switch(on, palette))
        };
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(metrics::SPACE_M))
            .w(px(super::export_view::COLUMN))
            .h_full()
            .when(filming.making.is_some(), |this| this.opacity(0.55))
            .children(self.film_or_picture(palette, cx))
            .children(self.film_what(palette, cx))
            .child(group(strings::export_format(), cards.into_any_element()))
            .child(group(strings::film_size(), sizes.into_any_element()))
            .child(group(strings::film_rate(), rates.into_any_element()))
            .child(if format.loses() {
                group(
                    strings::film_quality(),
                    self.film_quality(chosen.quality, palette, cx)
                        .into_any_element(),
                )
            } else {
                div()
                    .flex()
                    .flex_none()
                    .justify_between()
                    .text_size(px(metrics::TEXT_S))
                    .child(
                        div()
                            .font_weight(designer_ui::FontWeight::SEMIBOLD)
                            .child(strings::film_quality()),
                    )
                    .child(muted(strings::film_lossless(), palette))
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .when(format.can_be_clear(), |this| {
                        this.child(
                            toggle("film-clear", strings::film_clear(), chosen.clear).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.choose_film(|chosen| chosen.clear ^= true, cx);
                                }),
                            ),
                        )
                    })
                    .when(format.can_repeat(), |this| {
                        this.child(
                            toggle("film-endless", strings::film_endless(), chosen.endless)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.choose_film(|chosen| chosen.endless ^= true, cx);
                                })),
                        )
                    }),
            )
    }

    /// The page or the layer, when one is selected.
    fn film_what(&self, palette: &Palette, cx: &mut Context<Self>) -> Option<Div> {
        self.selection?;
        let options = [
            (strings::export_page().to_owned(), false),
            (strings::export_selection(1), true),
        ];
        Some(
            film_well(palette).children(options.into_iter().enumerate().map(
                |(index, (label, layer))| {
                    segment(
                        ("film-what", index),
                        palette,
                        self.exporting.film.layer == layer,
                    )
                    .flex_1()
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let filming = &mut this.exporting.film;
                        if filming.layer != layer && filming.making.is_none() {
                            filming.layer = layer;
                            this.read_film(cx);
                        }
                    }))
                },
            )),
        )
    }

    fn film_card(&self, format: Format, palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let chosen = self.exporting.film.format == format;
        control(("film-format", format as usize), palette, false)
            .flex_1()
            .flex_col()
            .items_start()
            .justify_center()
            .h(px(48.0))
            .px(px(metrics::SPACE_M))
            .bg(rgb(palette.well))
            .border_2()
            .when(chosen, |this| this.border_color(rgb(palette.accent)))
            .child(
                div()
                    .font_weight(designer_ui::FontWeight::SEMIBOLD)
                    .child(format.name()),
            )
            .child(muted(strings::film_format_hint(format.name()), palette).text_size(px(10.5)))
            .on_click(cx.listener(move |this, _, _, cx| this.choose_format(format, cx)))
            .into_any_element()
    }

    fn film_quality(&self, quality: f32, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let rail = |width: f32, color: u32| {
            div()
                .absolute()
                .left_0()
                .top(px(8.0))
                .w(designer_ui::relative(width))
                .h(px(4.0))
                .rounded_full()
                .bg(rgb(color))
        };
        let slider = div()
            .relative()
            .size_full()
            .child(rail(1.0, palette.border))
            .child(rail(quality, palette.accent))
            .child(
                div()
                    .absolute()
                    .left(designer_ui::relative(quality))
                    .top(px(3.0))
                    .ml(px(-7.0))
                    .size(px(14.0))
                    .rounded_full()
                    .border_2()
                    .border_color(rgb(palette.accent))
                    .bg(rgb(palette.raised)),
            )
            .child(self.film_rail(Rail::Quality));
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("film-quality")
                    .h(px(20.0))
                    .px(px(7.0))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.grip_film(Rail::Quality, event.position.x, cx);
                        }),
                    )
                    .child(slider),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(px(metrics::TEXT_S))
                    .child(muted(strings::film_light(), palette))
                    .child(muted(strings::film_best(), palette)),
            )
    }

    /// The file that comes out, how much it takes, and the way to make it.
    fn film_foot(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let filming = &self.exporting.film;
        let wanted = filming.wanted();
        let frames = wanted.as_ref().map_or(0, |(_, shape)| shape.frames);
        let file = if filming.format == Format::Frames {
            strings::film_folder(&filming.name)
        } else {
            format!("{}.{}", filming.name, filming.format.extension())
        };
        let pixels = wanted.map(|(_, shape)| format!("{} × {}", shape.size.0, shape.size.1));
        let amount = match (&filming.making, filming.format, filming.guess) {
            (Some(making), ..) => {
                let done = making.progress.done.load(Ordering::Relaxed);
                strings::film_frame(done.min(making.frames), making.frames)
            }
            (None, Format::Frames, _) => strings::film_files(frames),
            (None, _, Some(bytes)) => format!("≈ {}", strings::file_size(bytes)),
            (None, _, None) if filming.film.is_some() => "…".to_owned(),
            _ => String::new(),
        };
        let making = filming.making.is_some();
        let go = if making {
            self.export_button(Icon::Close, strings::cancel(), true, palette)
                .on_click(cx.listener(|this, _, _, cx| this.cancel_film(cx)))
        } else {
            let ready = filming.is_ready();
            self.export_button(Icon::Export, strings::export_animation_go(), ready, palette)
                .when(ready, |this| {
                    this.on_click(cx.listener(|this, _, window, cx| this.export_film(window, cx)))
                })
        };
        let told = filming.told.clone().filter(|_| !making);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(metrics::SPACE_M))
            .px(px(28.0))
            .py(px(metrics::SPACE_M))
            .border_t_1()
            .border_color(rgb(palette.border))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(metrics::SPACE_S))
                    .child(icon_image(Icon::FolderOpen, palette.text_muted))
                    .child(div().min_w_0().truncate().child(told.unwrap_or(file)))
                    .children(pixels.map(|pixels| {
                        muted(pixels, palette)
                            .flex_none()
                            .text_size(px(metrics::TEXT_S))
                    })),
            )
            .child(muted(amount, palette).flex_none())
            .child(go)
    }

    fn choose_film(&mut self, change: impl FnOnce(&mut Choices), cx: &mut Context<Self>) {
        let filming = &mut self.exporting.film;
        if filming.making.is_none() {
            change(filming.chosen_mut());
            filming.changed();
            cx.notify();
        }
    }

    fn choose_format(&mut self, format: Format, cx: &mut Context<Self>) {
        let filming = &mut self.exporting.film;
        if filming.making.is_none() && filming.format != format {
            filming.format = format;
            filming.changed();
            cx.notify();
        }
    }

    /// The choices an assistive program can change, in the order of
    /// [`Self::choose_film_at`].
    fn film_choices_told(&self) -> Vec<(&'static str, bool)> {
        let filming = &self.exporting.film;
        let (format, chosen) = (filming.format, filming.chosen());
        let mut all: Vec<(&'static str, bool)> = Format::ALL
            .map(|other| (other.name(), other == format))
            .to_vec();
        all.extend((format.sizes().iter()).map(|&(short, label)| (label, short == chosen.short)));
        all.extend((format.rates().iter()).map(|&(fps, label)| (label, fps == chosen.fps)));
        if format.can_be_clear() {
            all.push((strings::film_clear(), chosen.clear));
        }
        if format.can_repeat() {
            all.push((strings::film_endless(), chosen.endless));
        }
        all
    }

    /// What an assistive program is told of the window.
    pub(super) fn film_told(&self) -> ExportTold {
        let filming = &self.exporting.film;
        let told = (filming.told.clone()).unwrap_or_else(|| match &filming.making {
            Some(_) => strings::export_working().to_owned(),
            None => strings::export_animation().to_owned(),
        });
        let choices = (self.film_choices_told().into_iter().enumerate())
            .map(|(index, (label, on))| (A11Y_FILM_BASE + 2 + index as u64, label, on));
        ExportTold {
            summary: format!("{}. {told}", filming.name),
            choices: self.kinds_told().into_iter().chain(choices).collect(),
            ready: filming.is_ready(),
        }
    }

    /// Picture or animation, for an assistive program.
    pub(super) fn kinds_told(&self) -> Vec<(u64, &'static str, bool)> {
        if !self.page_moves() {
            return Vec::new();
        }
        let film = self.exporting.film.shown;
        vec![
            (A11Y_FILM_BASE, strings::export_picture(), !film),
            (A11Y_FILM_BASE + 1, strings::export_animation(), film),
        ]
    }

    /// Change a choice from an assistive program.
    pub(super) fn choose_film_at(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(mut index) = index.checked_sub(2) else {
            return self.show_film(index == 1, cx);
        };
        let format = self.exporting.film.format;
        if let Some(&format) = Format::ALL.get(index) {
            return self.choose_format(format, cx);
        }
        index -= Format::ALL.len();
        if let Some(&(short, _)) = format.sizes().get(index) {
            return self.choose_film(|chosen| chosen.short = short, cx);
        }
        index -= format.sizes().len();
        if let Some(&(fps, _)) = format.rates().get(index) {
            return self.choose_film(|chosen| chosen.fps = fps, cx);
        }
        index -= format.rates().len();
        match index {
            0 if format.can_be_clear() => self.choose_film(|chosen| chosen.clear ^= true, cx),
            1 if format.can_repeat() => self.choose_film(|chosen| chosen.endless ^= true, cx),
            _ => {}
        }
    }
}

/// One of several numbers; the chosen one is in the color of the theme.
fn film_segment(id: impl Into<ElementId>, palette: &Palette, active: bool) -> Stateful<Div> {
    segment(id, palette, active).when(active, |this| {
        this.bg(rgb(palette.selected))
            .text_color(rgb(palette.selected_text))
    })
}

/// The hollow several choices sit in.
fn film_well(palette: &Palette) -> Div {
    div()
        .flex()
        .flex_none()
        .p(px(2.0))
        .rounded(px(7.0))
        .bg(rgb(palette.well))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ends_of_the_part_never_cross() {
        assert_eq!(trimmed((0, 2000), true, 500, 2000), (500, 2000));
        assert_eq!(trimmed((500, 900), true, 1500, 2000), (800, 900));
        assert_eq!(trimmed((500, 900), false, 100, 2000), (500, 600));
        assert_eq!(trimmed((500, 900), false, 9000, 2000), (500, 2000));
        // One that is shorter than the shortest part is taken whole.
        assert_eq!(trimmed((0, 60), true, 40, 60), (0, 60));
        assert_eq!(trimmed((0, 60), false, 10, 60), (0, 60));
    }

    #[test]
    fn each_format_keeps_what_was_chosen_for_it() {
        let mut filming = Filming::default();
        assert_eq!((filming.chosen().short, filming.chosen().fps), (1080, 60));
        filming.chosen_mut().short = 2160;
        filming.format = Format::Gif;
        assert_eq!((filming.chosen().short, filming.chosen().fps), (720, 25));
        filming.format = Format::Mp4;
        assert_eq!(filming.chosen().short, 2160);
        for format in Format::ALL {
            let chosen = Choices::of(format);
            assert!(
                format
                    .sizes()
                    .iter()
                    .any(|(short, _)| *short == chosen.short)
            );
            assert!(format.rates().iter().any(|(fps, _)| *fps == chosen.fps));
        }
        // Video is always over something.
        filming.chosen_mut().clear = true;
        assert!(!filming.clear());
    }

    #[test]
    fn a_change_forgets_the_size_that_was_known() {
        let mut filming = Filming {
            guess: Some(10),
            ..Filming::default()
        };
        let before = filming.guessing.clone();
        filming.changed();
        assert!(filming.guess.is_none() && before.load(Ordering::Relaxed));
    }

    #[test]
    fn it_plays_the_part_again_and_again() {
        let since = Instant::now() - Duration::from_millis(1250);
        let filming = Filming {
            range: (500, 1000),
            playing: Some((since, 600)),
            ..Filming::default()
        };
        let now = filming.now();
        assert!((850..1000).contains(&now), "{now}");
    }
}
