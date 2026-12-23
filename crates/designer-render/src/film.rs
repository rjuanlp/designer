//! Takes an animation out of the program: its frames, and the files that hold
//! them. Video is written by the program itself, which gives its own [`Sink`].

use std::{
    borrow::Cow,
    collections::HashMap,
    fs::File,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::{Receiver, SyncSender, sync_channel},
    },
    thread::JoinHandle,
};

use designer_core::{Color, NodeId, NodeKind, Page, Rect, SharedPage};

use crate::{
    RenderContext,
    document::absolute_bounds,
    effects::union,
    export::{Subject, drawn_area},
};

/// Moments looked at to know how much room something that moves takes.
const LOOKS: u32 = 90;
/// Frames that wait for whoever writes them.
const WAITING: usize = 3;
/// Bytes of a pixel.
const PIXEL: usize = 4;

/// A page or a layer while it moves, in a part of its time.
#[derive(Clone)]
pub struct Film {
    page: SharedPage,
    layer: Option<NodeId>,
    /// First and last moments, in milliseconds.
    range: (u32, u32),
    area: Rect,
    background: Option<Color>,
}

impl Film {
    /// `None` when it never shows anything. What moves is seen inside the
    /// frames of the page, if it has any, and otherwise wherever it goes.
    pub fn new(
        page: SharedPage,
        layer: Option<NodeId>,
        context: &mut RenderContext,
    ) -> Option<Self> {
        let end = page.animation.duration_ms;
        let area = stage(&page, layer, context)?;
        Some(Self {
            background: layer.is_none().then_some(page.background),
            page,
            layer,
            range: (0, end),
            area,
        })
    }

    /// Only the part between two moments.
    #[must_use]
    pub fn between(mut self, start: u32, end: u32) -> Self {
        let last = self.page.animation.duration_ms;
        let end = end.min(last);
        self.range = (start.min(end), end);
        self
    }

    /// With the color of the page behind, or with nothing.
    #[must_use]
    pub fn on_page(mut self, background: bool) -> Self {
        self.background = background.then_some(Color {
            a: 255,
            ..self.page.background
        });
        self
    }

    /// How long it lasts, in milliseconds.
    pub fn length(&self) -> u32 {
        self.range.1 - self.range.0
    }

    /// How many frames it has.
    pub fn frames(&self, fps: u32) -> u32 {
        let exact = f64::from(self.length()) * f64::from(fps) / 1000.0;
        (exact.round() as u32).max(1)
    }

    /// When a frame is. The last one shows how everything ends.
    fn moment(&self, fps: u32, index: u32) -> u32 {
        if index > 0 && index + 1 >= self.frames(fps) {
            return self.range.1;
        }
        let after = f64::from(index) * 1000.0 / f64::from(fps);
        (self.range.0 + after.round() as u32).min(self.range.1)
    }

    /// Width and height in pixels when its short side has `short`, and no
    /// side has more than `longest`. Video needs even ones.
    pub fn size(&self, short: u32, longest: u32, even: bool) -> (u32, u32) {
        let (width, height) = (self.area.width, self.area.height);
        let scale =
            (f64::from(short) / width.min(height)).min(f64::from(longest) / width.max(height));
        let side = |length: f64| {
            let step = if even { 2.0 } else { 1.0 };
            (((length * scale / step).round() * step) as u32).max(step as u32)
        };
        (side(width), side(height))
    }

    /// What is seen at a moment.
    pub fn at(&self, time_ms: u32) -> Subject {
        let page = self.page.at_time(time_ms);
        Subject::in_area(&page, self.layer, self.area, self.background)
    }
}

/// The part of the page a film shows.
fn stage(page: &Page, layer: Option<NodeId>, context: &mut RenderContext) -> Option<Rect> {
    let end = page.animation.duration_ms;
    let moments: Vec<Page> = (0..=LOOKS.min(end))
        .map(|look| {
            let time = u64::from(end) * u64::from(look) / u64::from(LOOKS.min(end).max(1));
            page.at_time(time as u32)
        })
        .collect();
    let frames: Vec<NodeId> = match layer {
        Some(layer) => vec![layer],
        None => (page.nodes.iter())
            .filter(|node| node.visible)
            .map(|node| node.id)
            .collect(),
    };
    let still = frames.into_iter().filter(|&id| {
        let is_frame =
            (page.node(id)).is_some_and(|node| matches!(node.kind, NodeKind::Frame { .. }));
        let place = absolute_bounds(page, id);
        is_frame
            && moments
                .iter()
                .all(|then| absolute_bounds(then, id) == place)
    });
    // A frame is a stage of its own size: what comes from outside is not seen
    // until it enters.
    let stage = still
        .filter_map(|id| absolute_bounds(page, id))
        .reduce(union);
    stage.or_else(|| {
        (moments.iter())
            .filter_map(|then| drawn_area(then, layer, context))
            .reduce(union)
    })
}

/// Takes frames, all of the same size, and leaves files.
pub trait Sink {
    /// One more frame, in rows of straight RGBA8.
    ///
    /// # Errors
    ///
    /// When it cannot be written.
    fn frame(&mut self, pixels: Vec<u8>) -> Result<(), String>;

    /// There are no more.
    ///
    /// # Errors
    ///
    /// When the file cannot be closed.
    fn finish(self: Box<Self>) -> Result<(), String>;
}

/// How a film is written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    /// Width and height, in pixels.
    pub size: (u32, u32),
    /// Frames for each second.
    pub fps: u32,
    /// How many frames.
    pub frames: u32,
    /// Starts again when it ends, for ever.
    pub endless: bool,
}

/// How far the making of a film is, and whether it is still wanted.
#[derive(Default)]
pub struct Progress {
    /// Frames that are drawn.
    pub done: AtomicU32,
    /// Nobody wants it any more.
    pub cancelled: AtomicBool,
}

/// Make a film. `open` prepares what writes it, in the thread that will, and
/// `draw` gives the pixels of a moment. Gives false when it was cancelled.
///
/// # Errors
///
/// When a frame cannot be drawn or written.
pub fn record(
    film: &Film,
    shape: Shape,
    progress: &Progress,
    open: impl FnOnce() -> Result<Box<dyn Sink>, String> + Send,
    mut draw: impl FnMut(&Subject, (u32, u32)) -> Result<Vec<u8>, String>,
) -> Result<bool, String> {
    std::thread::scope(|scope| {
        let (frames, waiting) = sync_channel::<Vec<u8>>(WAITING);
        let (whole, is_whole) = sync_channel::<()>(1);
        let writer = scope.spawn(move || {
            let mut sink = open()?;
            for pixels in waiting {
                sink.frame(pixels)?;
            }
            // Half a film is not closed.
            match is_whole.recv() {
                Ok(()) => sink.finish(),
                Err(_) => Ok(()),
            }
        });
        let mut drawn = Ok(true);
        for index in 0..shape.frames {
            if progress.cancelled.load(Ordering::Relaxed) {
                drawn = Ok(false);
                break;
            }
            match draw(&film.at(film.moment(shape.fps, index)), shape.size) {
                Ok(pixels) => {
                    // When it is not taken, the writer tells why.
                    if frames.send(pixels).is_err() {
                        break;
                    }
                    progress.done.store(index + 1, Ordering::Relaxed);
                }
                Err(error) => {
                    drawn = Err(error);
                    break;
                }
            }
        }
        if drawn == Ok(true) {
            let _ = whole.send(());
        }
        drop((frames, whole));
        let written = (writer.join()).unwrap_or_else(|_| Err("the writer stopped".into()));
        let drawn = drawn?;
        written.map(|()| drawn)
    })
}

/// About how many bytes a film takes, from some of its frames. `weigh` gives
/// what a file with these frames takes, and `run` how many follow each other.
///
/// # Errors
///
/// When a frame cannot be drawn or written.
pub fn estimate(
    film: &Film,
    shape: Shape,
    run: u32,
    mut draw: impl FnMut(&Subject, (u32, u32)) -> Result<Vec<u8>, String>,
    weigh: impl Fn(Shape, Vec<Vec<u8>>) -> Result<usize, String>,
) -> Result<u64, String> {
    let run = run.min(shape.frames).max(1);
    let (mut first, mut later) = (0.0, 0.0);
    let spots = [0.2, 0.5, 0.8].map(|part| (f64::from(shape.frames - run) * part) as u32);
    for spot in spots {
        let mut pictures = Vec::new();
        for index in spot..spot + run {
            pictures.push(draw(&film.at(film.moment(shape.fps, index)), shape.size)?);
        }
        let alone = weigh(Shape { frames: 1, ..shape }, vec![pictures[0].clone()])? as f64;
        first += alone;
        if run > 1 {
            let all = weigh(
                Shape {
                    frames: run,
                    ..shape
                },
                pictures,
            )? as f64;
            later += (all - alone).max(0.0) / f64::from(run - 1);
        }
    }
    let count = spots.len() as f64;
    Ok((first / count + later / count * f64::from(shape.frames - 1)) as u64)
}

/// The smallest part of a picture where two differ: left, top, width and
/// height.
fn changed(before: &[u8], now: &[u8], width: usize) -> Option<[usize; 4]> {
    let row = width * PIXEL;
    let differs = |line: usize| {
        let part = line * row..(line + 1) * row;
        before[part.clone()] != now[part]
    };
    let height = now.len() / row;
    let top = (0..height).find(|&line| differs(line))?;
    let bottom = (top..height).rev().find(|&line| differs(line))?;
    let (mut left, mut right) = (width, 0);
    for line in top..=bottom {
        let from = line * row;
        let (old, new) = (&before[from..from + row], &now[from..from + row]);
        let mut pairs = old
            .as_chunks::<PIXEL>()
            .0
            .iter()
            .zip(new.as_chunks::<PIXEL>().0.iter());
        if let Some(at) = pairs.position(|(old, new)| old != new) {
            left = left.min(at);
            let mut pairs = old
                .as_chunks::<PIXEL>()
                .0
                .iter()
                .zip(new.as_chunks::<PIXEL>().0.iter());
            right = right.max(pairs.rposition(|(old, new)| old != new).unwrap_or(at));
        }
    }
    Some([left, top, right + 1 - left, bottom + 1 - top])
}

/// The pixels of a part of a picture.
fn cut(pixels: &[u8], width: usize, [left, top, wide, tall]: [usize; 4]) -> Vec<u8> {
    let mut part = Vec::with_capacity(wide * tall * PIXEL);
    for line in top..top + tall {
        let from = (line * width + left) * PIXEL;
        part.extend_from_slice(&pixels[from..from + wide * PIXEL]);
    }
    part
}

/// A file in memory, still there when who writes it is not.
#[derive(Clone, Default)]
pub struct Memory(Arc<Mutex<Vec<u8>>>);

impl Memory {
    /// What was written.
    pub fn bytes(&self) -> Vec<u8> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// How many bytes were written.
    pub fn length(&self) -> usize {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).len()
    }
}

impl Write for Memory {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        (self.0.lock())
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn unwritten(error: impl std::fmt::Display) -> String {
    format!("write the animation: {error}")
}

/// Moving PNG: every color as it is, and whatever is see-through.
pub struct Apng<W: Write> {
    writer: png::Writer<W>,
    size: (u32, u32),
    before: Vec<u8>,
}

impl<W: Write> Apng<W> {
    /// # Errors
    ///
    /// When it cannot be written.
    pub fn new(to: W, shape: Shape) -> Result<Self, String> {
        let (width, height) = shape.size;
        let mut encoder = png::Encoder::new(to, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        encoder
            .set_animated(shape.frames, u32::from(!shape.endless))
            .map_err(unwritten)?;
        encoder
            .set_frame_delay(1, shape.fps as u16)
            .map_err(unwritten)?;
        encoder
            .set_blend_op(png::BlendOp::Source)
            .map_err(unwritten)?;
        Ok(Self {
            writer: encoder.write_header().map_err(unwritten)?,
            size: shape.size,
            before: Vec::new(),
        })
    }
}

impl<W: Write> Sink for Apng<W> {
    fn frame(&mut self, pixels: Vec<u8>) -> Result<(), String> {
        let width = self.size.0 as usize;
        if self.before.is_empty() {
            self.writer.write_image_data(&pixels).map_err(unwritten)?;
        } else {
            // Every frame counts, although nothing changes in it.
            let part = changed(&self.before, &pixels, width).unwrap_or([0, 0, 1, 1]);
            let [left, top, wide, tall] = part.map(|side| side as u32);
            let writer = &mut self.writer;
            writer.reset_frame_position().map_err(unwritten)?;
            (writer.set_frame_dimension(wide, tall)).map_err(unwritten)?;
            writer.set_frame_position(left, top).map_err(unwritten)?;
            (writer.write_image_data(&cut(&pixels, width, part))).map_err(unwritten)?;
        }
        self.before = pixels;
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<(), String> {
        self.writer.finish().map_err(unwritten)
    }
}

/// One PNG for each frame, numbered, in a folder. Several are written at once.
pub struct Pictures {
    jobs: Option<SyncSender<(PathBuf, Vec<u8>)>>,
    workers: Vec<JoinHandle<Result<(), String>>>,
    folder: PathBuf,
    digits: usize,
    next: u32,
}

impl Pictures {
    /// In a folder that exists.
    pub fn new(folder: &Path, shape: Shape) -> Self {
        let count = std::thread::available_parallelism().map_or(2, |cores| cores.get() / 2);
        let count = count.clamp(1, 6);
        let (jobs, waiting) = sync_channel(count);
        let waiting = Arc::new(Mutex::new(waiting));
        let workers = (0..count)
            .map(|_| {
                let waiting = waiting.clone();
                std::thread::spawn(move || write_pictures(&waiting, shape.size))
            })
            .collect();
        Self {
            jobs: Some(jobs),
            workers,
            folder: folder.to_owned(),
            digits: shape.frames.to_string().len().max(4),
            next: 1,
        }
    }

    fn wait(&mut self) -> Result<(), String> {
        self.jobs = None;
        (self.workers.drain(..)).try_for_each(|worker| {
            (worker.join()).unwrap_or_else(|_| Err("a writer stopped".into()))
        })
    }
}

fn write_pictures(
    waiting: &Mutex<Receiver<(PathBuf, Vec<u8>)>>,
    (width, height): (u32, u32),
) -> Result<(), String> {
    loop {
        let job = waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .recv();
        let Ok((path, pixels)) = job else {
            return Ok(());
        };
        let failed = |error: &dyn std::fmt::Display| format!("write {}: {error}", path.display());
        let file = File::create(&path).map_err(|error| failed(&error))?;
        let mut encoder = png::Encoder::new(BufWriter::new(file), width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        let mut writer = encoder.write_header().map_err(|error| failed(&error))?;
        (writer.write_image_data(&pixels)).map_err(|error| failed(&error))?;
        writer.finish().map_err(|error| failed(&error))?;
    }
}

impl Sink for Pictures {
    fn frame(&mut self, pixels: Vec<u8>) -> Result<(), String> {
        let name = format!("{:0digits$}.png", self.next, digits = self.digits);
        self.next += 1;
        let job = (self.folder.join(name), pixels);
        match self.jobs.as_ref().map(|jobs| jobs.send(job)) {
            Some(Ok(())) => Ok(()),
            // They all stopped, and one of them tells why.
            _ => self.wait(),
        }
    }

    fn finish(mut self: Box<Self>) -> Result<(), String> {
        self.wait()
    }
}

impl Drop for Pictures {
    fn drop(&mut self) {
        // A folder that is still being written cannot be tidied up.
        let _ = self.wait();
    }
}

/// The colors of a GIF, which can only have a few.
#[derive(Clone, Debug)]
pub struct Colors {
    list: Vec<[u8; 3]>,
    /// Colors already looked for: which one is the nearest, and how far.
    known: Vec<(u32, u8, u8)>,
}

/// Places for the colors already looked for.
const KNOWN: usize = 1 << 16;

/// Thresholds that spread a color among its neighbors, always the same in the
/// same place, so that what is still does not flicker.
const SPREAD: [[i32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

impl Colors {
    /// Choose up to `most` colors from some pictures. The ones that fill
    /// surfaces stay exact.
    pub fn of(pictures: &[Vec<u8>], most: usize) -> Self {
        let mut counts: HashMap<[u8; 3], u64> = HashMap::new();
        for pixel in pictures
            .iter()
            .flat_map(|all| all.as_chunks::<PIXEL>().0.iter())
        {
            if pixel[3] >= 128 {
                *counts.entry([pixel[0], pixel[1], pixel[2]]).or_default() += 1;
            }
        }
        let mut all: Vec<([u8; 3], u64)> = counts.into_iter().collect();
        all.sort_unstable_by_key(|&(color, count)| (std::cmp::Reverse(count), color));
        let list = if all.len() <= most {
            all.into_iter().map(|(color, _)| color).collect()
        } else {
            let total: u64 = all.iter().map(|(_, count)| count).sum();
            let flat = (all.iter().take(most / 2))
                .take_while(|(_, count)| count * 500 >= total)
                .count();
            let rest = all.split_off(flat);
            let mut list: Vec<[u8; 3]> = all.into_iter().map(|(color, _)| color).collect();
            list.extend(gathered(rest, most - flat));
            list
        };
        Self {
            list: if list.is_empty() { vec![[0; 3]] } else { list },
            known: vec![(u32::MAX, 0, 0); KNOWN],
        }
    }

    /// The nearest color, and how far it is.
    fn nearest(&mut self, color: [u8; 3]) -> (u8, u8) {
        let key = u32::from_be_bytes([0, color[0], color[1], color[2]]);
        let place = (key.wrapping_mul(0x9e37_79b1) >> 16) as usize;
        let (known, index, far) = self.known[place];
        if known == key {
            return (index, far);
        }
        let distance = |other: &[u8; 3]| {
            let part = |at: usize| (i32::from(color[at]) - i32::from(other[at])).pow(2);
            // The eye sees green better, and blue worse.
            part(0) * 3 + part(1) * 6 + part(2)
        };
        let nearest = (self.list.iter().enumerate())
            .min_by_key(|(_, other)| distance(other))
            .map_or(0, |(index, _)| index);
        let far = (0..3)
            .map(|at| color[at].abs_diff(self.list[nearest][at]))
            .max()
            .unwrap_or(0);
        self.known[place] = (key, nearest as u8, far);
        (nearest as u8, far)
    }

    /// The color for a pixel. One that is missing is made with two others.
    fn pick(&mut self, color: [u8; 3], x: usize, y: usize) -> u8 {
        let (index, far) = self.nearest(color);
        if far < 2 {
            return index;
        }
        let far = i32::from(far.min(24));
        let push = (SPREAD[y % 4][x % 4] * 2 - 15) * far / 15;
        let moved = color.map(|part| (i32::from(part) + push).clamp(0, 255) as u8);
        self.nearest(moved).0
    }
}

/// Reduce colors to `most`, each one the mean of those around it.
fn gathered(colors: Vec<([u8; 3], u64)>, most: usize) -> Vec<[u8; 3]> {
    struct Group {
        colors: Vec<([u8; 3], u64)>,
        channel: usize,
        /// How much it would gain if it were divided.
        worth: u64,
    }
    let group = |colors: Vec<([u8; 3], u64)>| {
        let reach = |at: usize| {
            let parts = colors.iter().map(|(color, _)| color[at]);
            u64::from(parts.clone().max().unwrap_or(0) - parts.min().unwrap_or(0))
        };
        let channel = (0..3).max_by_key(|&at| reach(at)).unwrap_or(0);
        let weight: u64 = colors.iter().map(|(_, count)| count).sum();
        // The wide ones count more than the full ones, or a gradient would
        // lose its colors to a surface.
        let worth = reach(channel).pow(3) * (weight as f64).sqrt() as u64;
        Group {
            colors,
            channel,
            worth,
        }
    };
    let mut groups = vec![group(colors)];
    while groups.len() < most {
        let Some(at) = (0..groups.len())
            .filter(|&at| groups[at].colors.len() > 1 && groups[at].worth > 0)
            .max_by_key(|&at| groups[at].worth)
        else {
            break;
        };
        let Group {
            mut colors,
            channel,
            ..
        } = groups.swap_remove(at);
        colors.sort_unstable_by_key(|(color, _)| (color[channel], *color));
        let half: u64 = colors.iter().map(|(_, count)| count).sum::<u64>() / 2;
        let mut before = 0;
        let middle = colors.iter().position(|(_, count)| {
            before += count;
            before > half
        });
        let middle = middle.unwrap_or(0).clamp(1, colors.len() - 1);
        let second = colors.split_off(middle);
        groups.push(group(colors));
        groups.push(group(second));
    }
    (groups.into_iter())
        .map(|group| {
            let total: u64 = group.colors.iter().map(|(_, count)| count).sum();
            [0, 1, 2].map(|at| {
                let parts = group.colors.iter();
                let sum: u64 = parts
                    .map(|(color, count)| u64::from(color[at]) * count)
                    .sum();
                ((sum + total / 2) / total.max(1)) as u8
            })
        })
        .collect()
}

/// GIF: it opens everywhere, with few colors and no soft edges.
pub struct Gif<W: Write> {
    encoder: gif::Encoder<W>,
    shape: Shape,
    colors: Colors,
    /// Where it can be see-through, each frame is drawn on nothing.
    clear: bool,
    before: Vec<u8>,
    /// The last frame, which lasts more if the next one is the same.
    held: Option<gif::Frame<'static>>,
    count: u32,
}

impl<W: Write> Gif<W> {
    /// `clear` when it can be see-through.
    ///
    /// # Errors
    ///
    /// When it cannot be written, or it is too large for the format.
    pub fn new(to: W, shape: Shape, colors: Colors, clear: bool) -> Result<Self, String> {
        let side = |length: u32| u16::try_from(length).map_err(unwritten);
        let mut palette: Vec<u8> = colors.list.concat();
        // The last one is what cannot be seen.
        palette.extend([0; 3]);
        let mut encoder = gif::Encoder::new(to, side(shape.size.0)?, side(shape.size.1)?, &palette)
            .map_err(unwritten)?;
        if shape.endless {
            encoder
                .set_repeat(gif::Repeat::Infinite)
                .map_err(unwritten)?;
        }
        Ok(Self {
            encoder,
            shape,
            colors,
            clear,
            before: Vec::new(),
            held: None,
            count: 0,
        })
    }

    /// When a frame starts, in hundredths of a second, which is all the
    /// format knows.
    fn start(&self, index: u32) -> u32 {
        (f64::from(index) * 100.0 / f64::from(self.shape.fps)).round() as u32
    }

    fn write(&mut self) -> Result<(), String> {
        match self.held.take() {
            Some(frame) => self.encoder.write_frame(&frame).map_err(unwritten),
            None => Ok(()),
        }
    }
}

impl<W: Write> Sink for Gif<W> {
    fn frame(&mut self, pixels: Vec<u8>) -> Result<(), String> {
        let width = self.shape.size.0 as usize;
        let delay = (self.start(self.count + 1) - self.start(self.count)) as u16;
        self.count += 1;
        let first = self.before.is_empty();
        let whole = [0, 0, width, self.shape.size.1 as usize];
        let part = if first {
            Some(whole)
        } else {
            changed(&self.before, &pixels, width)
        };
        let Some(part) = part else {
            if let Some(held) = &mut self.held {
                held.delay = held.delay.saturating_add(delay);
            }
            return Ok(());
        };
        self.write()?;
        let [left, top, wide, tall] = if self.clear { whole } else { part };
        let nothing = self.colors.list.len() as u8;
        let mut buffer = Vec::with_capacity(wide * tall);
        for y in top..top + tall {
            for x in left..left + wide {
                let at = (y * width + x) * PIXEL;
                let pixel = &pixels[at..at + PIXEL];
                let unseen = pixel[3] < 128;
                let same = !first && !self.clear && self.before[at..at + PIXEL] == *pixel;
                buffer.push(if unseen || same {
                    nothing
                } else {
                    self.colors.pick([pixel[0], pixel[1], pixel[2]], x, y)
                });
            }
        }
        self.held = Some(gif::Frame {
            delay,
            dispose: if self.clear {
                gif::DisposalMethod::Background
            } else {
                gif::DisposalMethod::Keep
            },
            transparent: Some(nothing),
            left: left as u16,
            top: top as u16,
            width: wide as u16,
            height: tall as u16,
            buffer: Cow::Owned(buffer),
            ..gif::Frame::default()
        });
        self.before = pixels;
        Ok(())
    }

    fn finish(mut self: Box<Self>) -> Result<(), String> {
        self.write()?;
        // It writes the end of the file.
        let mut to = self.encoder.into_inner().map_err(unwritten)?;
        to.flush().map_err(unwritten)
    }
}

/// Moments of a film, small, from which the colors of a GIF are chosen.
///
/// # Errors
///
/// When they cannot be drawn.
pub fn samples(
    film: &Film,
    mut draw: impl FnMut(&Subject, (u32, u32)) -> Result<Vec<u8>, String>,
) -> Result<Vec<Vec<u8>>, String> {
    const COUNT: u32 = 12;
    let size = film.size(320, 640, false);
    (0..COUNT)
        .map(|index| {
            let time = film.range.0 + film.length() * index / (COUNT - 1);
            draw(&film.at(time), size)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use designer_core::{Easing, Keyframe, Property, Track, sample_document};

    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];
    const NOTHING: [u8; 4] = [0, 0, 0, 0];

    fn shape(frames: u32) -> Shape {
        Shape {
            size: (8, 4),
            fps: 15,
            frames,
            endless: true,
        }
    }

    /// Eight by four, red, with one column of another color.
    fn striped(column: usize, color: [u8; 4]) -> Vec<u8> {
        (0..32)
            .flat_map(|at| if at % 8 == column { color } else { RED })
            .collect()
    }

    fn write(mut sink: Box<dyn Sink>, frames: &[Vec<u8>]) {
        for frame in frames {
            sink.frame(frame.clone()).expect("frame");
        }
        sink.finish().expect("finish");
    }

    /// The pictures of a GIF as they are seen, with how long each one lasts.
    fn seen(file: &[u8]) -> Vec<(Vec<u8>, u16)> {
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::RGBA);
        let mut reader = options.read_info(file).expect("a GIF");
        let mut screen = NOTHING.repeat(32);
        let mut all = Vec::new();
        while let Some(frame) = reader.read_next_frame().expect("frame") {
            let place = (frame.left as usize, frame.top as usize);
            for (at, pixel) in frame.buffer.as_chunks::<4>().0.iter().enumerate() {
                let x = place.0 + at % frame.width as usize;
                let y = place.1 + at / frame.width as usize;
                if pixel[3] > 0 {
                    screen[(y * 8 + x) * 4..][..4].copy_from_slice(pixel);
                }
            }
            all.push((screen.clone(), frame.delay));
            if frame.dispose == gif::DisposalMethod::Background {
                screen = NOTHING.repeat(32);
            }
        }
        all
    }

    #[test]
    fn a_gif_plays_what_it_was_given() {
        let frames = [striped(1, BLUE), striped(1, BLUE), striped(5, BLUE)];
        let to = Memory::default();
        let colors = Colors::of(&frames, 200);
        let gif = Gif::new(to.clone(), shape(3), colors, false).expect("start");
        write(Box::new(gif), &frames);
        let seen = seen(&to.bytes());
        // Two that are the same become one that lasts both, and the time that
        // hundredths cannot hold is not lost.
        assert_eq!(seen.len(), 2);
        assert_eq!((&seen[0].0, &seen[1].0), (&frames[0], &frames[2]));
        assert_eq!((seen[0].1, seen[1].1), (13, 7));
    }

    #[test]
    fn a_gif_can_be_see_through() {
        let frames = [striped(1, NOTHING), striped(5, NOTHING)];
        let to = Memory::default();
        let gif = Gif::new(to.clone(), shape(2), Colors::of(&frames, 200), true).expect("start");
        write(Box::new(gif), &frames);
        let seen = seen(&to.bytes());
        assert_eq!((&seen[0].0, &seen[1].0), (&frames[0], &frames[1]));
    }

    #[test]
    fn the_colors_of_surfaces_stay_exact_and_the_rest_come_close() {
        let mut picture = [18, 52, 86, 255].repeat(20_000);
        for at in 0..20_000u32 {
            let part = (at % 256) as u8;
            picture.extend([part, 255 - part, (at / 256) as u8 * 3, 255]);
        }
        let mut colors = Colors::of(&[picture], 200);
        assert!(colors.list.len() <= 200);
        assert_eq!(colors.nearest([18, 52, 86]).1, 0);
        for part in (0..=255).step_by(15) {
            let far = colors.nearest([part, 255 - part, 90]).1;
            assert!(far <= 40, "{part}: {far}");
        }
    }

    #[test]
    fn a_moving_png_keeps_every_pixel() {
        let half = [10, 200, 30, 90];
        let frames = [striped(1, half), striped(1, half), striped(5, NOTHING)];
        let to = Memory::default();
        write(
            Box::new(Apng::new(to.clone(), shape(3)).expect("start")),
            &frames,
        );
        let file = to.bytes();
        let mut reader = png::Decoder::new(std::io::Cursor::new(&file))
            .read_info()
            .expect("a PNG");
        let told = *reader.info().animation_control().expect("it moves");
        assert_eq!((told.num_frames, told.num_plays), (3, 0));
        let mut screen = NOTHING.repeat(32);
        for frame in &frames {
            let mut part = vec![0; reader.output_buffer_size().expect("size")];
            reader.next_frame(&mut part).expect("frame");
            let at = *reader.info().frame_control().expect("place");
            for line in 0..at.height as usize {
                let wide = at.width as usize * 4;
                let to = ((at.y_offset as usize + line) * 8 + at.x_offset as usize) * 4;
                screen[to..to + wide].copy_from_slice(&part[line * wide..][..wide]);
            }
            assert_eq!(&screen, frame);
            assert_eq!((at.delay_num, at.delay_den), (1, 15));
        }
    }

    #[test]
    fn single_pictures_are_numbered() {
        let folder = std::env::temp_dir().join(format!("designer-frames-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        let frames: Vec<_> = (0..8).map(|column| striped(column, BLUE)).collect();
        write(Box::new(Pictures::new(&folder, shape(8))), &frames);
        for (index, frame) in frames.iter().enumerate() {
            let path = folder.join(format!("{:04}.png", index + 1));
            let picture = image::open(path).expect("a PNG").into_rgba8();
            assert_eq!(picture.as_raw(), frame);
        }
        // One that cannot be written tells it instead of waiting for ever.
        let mut lost: Box<dyn Sink> = Box::new(Pictures::new(&folder.join("no"), shape(9)));
        let taken = (0..40).try_for_each(|_| lost.frame(frames[0].clone()));
        assert!(taken.and_then(|()| lost.finish()).is_err());
        std::fs::remove_dir_all(&folder).expect("tidy up");
    }

    /// A page with a frame where something enters from the left.
    fn page() -> Page {
        let mut page = Page::clone(&sample_document().pages[0]);
        let frame = (page.nodes.iter())
            .position(|node| matches!(node.kind, NodeKind::Frame { .. }))
            .expect("a frame");
        let mut frame = page.nodes.swap_remove(frame);
        frame.effects.clear();
        let child = frame.children[0].id;
        page.nodes = vec![frame];
        page.animation.duration_ms = 1000;
        page.animation.tracks = vec![Track {
            node: child,
            property: Property::X,
            keys: [(0, -900.0), (1000, 40.0)]
                .map(|(time_ms, value)| Keyframe {
                    time_ms,
                    value,
                    easing: Easing::Linear,
                })
                .to_vec(),
        }];
        page
    }

    #[test]
    fn the_frame_of_the_page_is_the_stage() {
        let page = page();
        let (frame, child) = (page.nodes[0].id, page.nodes[0].children[0].id);
        let context = &mut RenderContext::default();
        let bounds = page.nodes[0].bounds;
        for layer in [None, Some(frame)] {
            let film = Film::new(page.clone().into(), layer, context).expect("film");
            assert_eq!(
                (film.area.width, film.area.height),
                (bounds.width, bounds.height)
            );
        }
        // What moves alone is seen all the way.
        let film = Film::new(page.clone().into(), Some(child), context).expect("film");
        assert!(film.area.width >= 940.0, "{:?}", film.area);
    }

    #[test]
    fn a_film_has_its_time_and_its_size() {
        let film = Film::new(page().into(), None, &mut RenderContext::default()).expect("film");
        assert_eq!((film.frames(60), film.moment(60, 1)), (60, 17));
        assert_eq!(film.moment(60, 59), 1000, "it ends as it ends");
        let part = film.clone().between(250, 750);
        assert_eq!((part.length(), part.frames(24)), (500, 12));
        assert_eq!((part.moment(24, 0), part.moment(24, 11)), (250, 750));
        let mut wide = film;
        wide.area = Rect::new(0.0, 0.0, 1921.0, 1080.0);
        assert_eq!(wide.size(1080, 4096, true), (1922, 1080));
        assert_eq!(wide.size(2160, 3000, false).0, 3000);
    }

    #[test]
    fn a_film_can_be_left_half_way_and_tells_what_fails() {
        struct Counts(Arc<AtomicU32>, Arc<AtomicBool>);
        impl Sink for Counts {
            fn frame(&mut self, _: Vec<u8>) -> Result<(), String> {
                let count = self.0.fetch_add(1, Ordering::Relaxed);
                if count == 30 {
                    Err("full".into())
                } else {
                    Ok(())
                }
            }
            fn finish(self: Box<Self>) -> Result<(), String> {
                self.1.store(true, Ordering::Relaxed);
                Ok(())
            }
        }
        let film = Film::new(page().into(), None, &mut RenderContext::default()).expect("film");
        let run = |frames: u32, cancel: u32| {
            let (count, closed) = (Arc::default(), Arc::<AtomicBool>::default());
            let progress = Progress::default();
            let sink = Counts(Arc::clone(&count), closed.clone());
            let mut drawn = 0;
            let result = record(
                &film,
                shape(frames),
                &progress,
                || Ok(Box::new(sink)),
                |_, _| {
                    drawn += 1;
                    progress.cancelled.store(drawn == cancel, Ordering::Relaxed);
                    Ok(Vec::new())
                },
            );
            (result, closed.load(Ordering::Relaxed))
        };
        assert_eq!(run(10, 0), (Ok(true), true));
        assert_eq!(run(10, 4), (Ok(false), false), "nobody closes half a film");
        assert_eq!(run(60, 0), (Err("full".into()), false));
    }
}
