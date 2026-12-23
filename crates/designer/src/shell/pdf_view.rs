//! The export window on a PDF: which sheets it has, how they look and in
//! which order they go. Each frame of the page is one.

use std::{
    cell::Cell,
    collections::HashMap,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
};

use super::export_view::{
    Format, Preview, Running, Thing, free_extension, paint_picture, with_exporter,
};
use super::pieces::switch;
use super::projects::ProjectId;
use super::*;
use crate::motion;
use designer_engine::export::write;
use designer_render::{
    RenderContext,
    document::absolute_bounds,
    export::Subject,
    pdf::{Sheet, Sheets, as_read},
};
use designer_ui::RenderImage;

/// Height of the strip with the sheets.
const STRIP: f32 = 128.0;
/// Where the sheets of the strip start.
const STRIP_TOP: f32 = 26.0;
/// The most that a sheet takes in the strip.
const SMALL: (f32, f32) = (122.0, 60.0);
/// Room between the sheets of the strip, and at its ends.
const GAP: f32 = 16.0;
/// Room for the line around the chosen one.
const RIM: f32 = 4.0;
/// Size of a sheet with its number, when all are seen, and from one to the next.
const CELL: (f32, f32) = (104.0, 100.0);
const STEP: (f32, f32) = (114.0, 122.0);
/// Height of the row over them.
const HEAD: f32 = 50.0;
/// Room around what is loose in its sheet, in units of the document.
const MARGIN: f64 = 24.0;
/// Longest side of the pictures of the sheets, in pixels.
const SMALL_SIDE: u32 = 256;
const LARGE_SIDE: u32 = 960;
/// Large pictures kept.
const KEPT: usize = 8;
/// A sheet that is dragged this near the edge turns the strip.
const EDGE: f32 = 36.0;
/// What a press has to move to be a drag.
const DRAG: f32 = 4.0;
/// A sheet makes room for another.
const SLIDE: Duration = Duration::from_millis(220);
/// A frame goes from the page to its place in the strip.
const FLIGHT: Duration = Duration::from_millis(560);
/// The most between the first and the last to leave.
const FLOCK: Duration = Duration::from_millis(660);
/// The least that each sheet is seen to be made, and all of them at most.
const EACH: Duration = Duration::from_millis(150);
const ALL: Duration = Duration::from_millis(1600);

/// The sheet with the whole page.
const WHOLE: usize = usize::MAX;

/// A sheet that the file may have.
pub(super) struct Paper {
    /// Tells it from the others while the window is open.
    id: usize,
    /// The frame it shows; what is loose has none.
    node: Option<NodeId>,
    name: String,
    subject: Arc<Subject>,
    /// It stays in its place, but does not go in the file.
    out: bool,
    small: Option<Arc<RenderImage>>,
    /// It could not be drawn.
    failed: bool,
}

/// What was read of a page.
pub(super) struct Read {
    list: Vec<Paper>,
    loose: Option<Paper>,
    /// How many layers are in no frame.
    loose_layers: usize,
    whole: Option<Arc<Subject>>,
}

/// A sheet that is held by the pointer.
struct Grip {
    id: usize,
    from: Point<Pixels>,
    at: Point<Pixels>,
    /// From the corner of the sheet to the pointer.
    hold: (f32, f32),
    moved: bool,
}

/// The sheets of the PDF, in the export window.
#[derive(Default)]
pub(super) struct Papers {
    /// In the order of the file.
    list: Vec<Paper>,
    /// What is loose, while it is not in the list.
    loose: Option<Paper>,
    loose_layers: usize,
    whole: Option<Arc<Subject>>,
    /// Everything goes in one sheet.
    one: bool,
    outlined: bool,
    chosen: usize,
    /// All the sheets are seen at once.
    all: bool,
    /// The large pictures, the last one used at the end.
    large: Vec<(usize, Preview)>,
    grip: Option<Grip>,
    /// Where a sheet was when its place changed.
    slides: HashMap<usize, ((f32, f32), Instant)>,
    /// Since when the frames leave the page.
    flight: Option<Instant>,
    strip: designer_ui::ScrollHandle,
    grid: designer_ui::ScrollHandle,
    /// Where the stage and what holds the sheets were painted.
    stage: Rc<Cell<Option<Bounds<Pixels>>>>,
    ground: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Pictures are being drawn.
    drawing: bool,
    /// The order given to the sheets of each page, and which stay out.
    orders: HashMap<(ProjectId, PageId), Vec<(NodeId, bool)>>,
    /// The folder with the last file.
    saved: Option<PathBuf>,
}

/// Look at the sheets there are.
pub(super) fn read(page: &Page, layers: &[NodeId]) -> Read {
    let context = &mut RenderContext::default();
    let paper = |id, node: Option<NodeId>, name: &str, subject| Paper {
        id,
        node,
        name: name.to_owned(),
        subject: Arc::new(subject),
        out: false,
        small: None,
        failed: false,
    };
    let sheets = if layers.is_empty() {
        Sheets::of(page)
    } else {
        // What is inside of another that is chosen goes with it.
        let chosen = layers.iter().copied().collect();
        let places = (crate::layers::roots(&page.nodes, &chosen).into_iter())
            .filter_map(|node| Some((node.id, absolute_bounds(page, node.id)?)))
            .collect();
        Sheets {
            frames: as_read(places),
            loose: Vec::new(),
        }
    };
    let list: Vec<Paper> = (sheets.frames.iter().enumerate())
        .filter_map(|(id, layer)| {
            let subject = Subject::sheet(page, *layer, context)?;
            Some(paper(id, Some(*layer), &page.node(*layer)?.name, subject))
        })
        .collect();
    let background = Some(page.background);
    let loose =
        Subject::together(page, &sheets.loose, background, MARGIN, context).map(|subject| {
            paper(
                sheets.frames.len(),
                None,
                strings::pdf_loose_name(),
                subject,
            )
        });
    let whole = if layers.is_empty() {
        Subject::new(page, None, context)
    } else {
        Subject::together(page, layers, None, 0.0, context)
    };
    Read {
        list,
        loose_layers: loose.as_ref().map_or(0, |_| sheets.loose.len()),
        loose,
        whole: whole.map(Arc::new),
    }
}

/// How large a sheet is in a place.
fn fitted(size: (f64, f64), place: (f32, f32)) -> (f32, f32) {
    let (width, height) = (size.0.max(1.0) as f32, size.1.max(1.0) as f32);
    let scale = (place.0 / width).min(place.1 / height);
    // One that is very long still shows.
    ((width * scale).max(4.0), (height * scale).max(4.0))
}

/// Where things of these widths start, one beside another.
fn in_a_row(widths: &[f32]) -> Vec<f32> {
    let mut at = 0.0;
    (widths.iter())
        .map(|width| {
            let start = at;
            at += width + GAP;
            start
        })
        .collect()
}

/// The place in the row for one with its middle at `at`, among the others.
fn slot_in_row(others: &[f32], width: f32, at: f32) -> usize {
    let starts = in_a_row(others);
    (starts.iter().zip(others))
        .filter(|(start, other)| at > *start + (*other + width + GAP) / 2.0)
        .count()
}

/// Sheets in each row of a stage this wide, when all are seen.
fn columns(width: f32) -> usize {
    (((width - 24.0 + STEP.0 - CELL.0) / STEP.0).floor() as usize).max(1)
}

/// The place among `count` for a pointer over all the sheets.
fn slot_in_grid(at: (f32, f32), columns: usize, count: usize) -> usize {
    let part = |at: f32, step: f32| (at / step).floor().max(0.0) as usize;
    let column = part(at.0, STEP.0).min(columns - 1);
    (part(at.1, STEP.1) * columns + column).min(count.saturating_sub(1))
}

/// How far to turn, from `at`, so that something is seen whole.
fn in_view(at: f32, start: f32, length: f32, room: f32) -> f32 {
    let (first, last) = (GAP - start, room - GAP - start - length);
    // When it does not fit, its start is what is seen.
    at.clamp(first, last.max(first)).min(0.0)
}

/// The sheets as they were left; those that are new go after them.
fn arranged(mut list: Vec<Paper>, order: &[(NodeId, bool)]) -> Vec<Paper> {
    let mut sorted = Vec::with_capacity(list.len());
    for (node, out) in order {
        if let Some(index) = list.iter().position(|paper| paper.node == Some(*node)) {
            let mut paper = list.remove(index);
            paper.out = *out;
            sorted.push(paper);
        }
    }
    sorted.extend(list);
    sorted
}

/// A picture on white paper, as the interface paints it.
fn on_paper(png: &[u8]) -> Option<Arc<RenderImage>> {
    let mut picture = image::load_from_memory(png).ok()?.into_rgba8();
    whiten(&mut picture);
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(picture)])))
}

fn whiten(picture: &mut image::RgbaImage) {
    for pixel in picture.pixels_mut() {
        let alpha = u32::from(pixel[3]);
        let mix =
            |channel: u8| ((u32::from(channel) * alpha + 255 * (255 - alpha) + 127) / 255) as u8;
        // The interface takes the colors the other way round.
        *pixel = image::Rgba([mix(pixel[2]), mix(pixel[1]), mix(pixel[0]), 255]);
    }
}

fn between(from: f32, to: f32, at: f32) -> f32 {
    from + (to - from) * at
}

impl Papers {
    /// Whether everything goes in one sheet, because it was asked for or
    /// because there is no frame.
    fn is_one(&self) -> bool {
        self.one || self.list.is_empty()
    }

    /// The sheets of the file.
    fn going(&self) -> impl Iterator<Item = &Paper> {
        self.list.iter().filter(|paper| !paper.out)
    }

    /// How many sheets the file has.
    pub(super) fn count(&self) -> usize {
        if self.is_one() {
            usize::from(self.whole.is_some())
        } else {
            self.going().count()
        }
    }

    fn paper(&self, id: usize) -> Option<&Paper> {
        self.list.iter().find(|paper| paper.id == id)
    }

    /// The sheet that is seen large.
    fn front(&self) -> usize {
        if self.is_one() { WHOLE } else { self.chosen }
    }

    fn subject(&self, id: usize) -> Option<&Arc<Subject>> {
        if id == WHOLE {
            return self.whole.as_ref();
        }
        self.paper(id).map(|paper| &paper.subject)
    }

    /// Whether one of its sheets has something that goes as a picture.
    pub(super) fn has_blurs(&self) -> bool {
        if self.is_one() {
            self.whole.as_ref().is_some_and(|whole| whole.has_blurs())
        } else {
            self.going().any(|paper| paper.subject.has_blurs())
        }
    }

    /// Width and height of the stage.
    fn room(&self) -> (f32, f32) {
        self.stage.get().map_or((604.0, 548.0), |stage| {
            (stage.size.width.into(), stage.size.height.into())
        })
    }

    /// Width of the row of sheets.
    fn row(&self) -> f32 {
        let widths: f32 = self.list.iter().map(|paper| paper.small_size().0).sum();
        widths + GAP * self.list.len().saturating_sub(1) as f32
    }

    /// Where each sheet goes on its ground: corner and size.
    fn places(&self) -> Vec<(f32, f32, f32, f32)> {
        if self.all {
            let columns = columns(self.room().0);
            return (0..self.list.len())
                .map(|index| {
                    let (column, row) = (index % columns, index / columns);
                    let corner = (column as f32 * STEP.0, row as f32 * STEP.1);
                    (corner.0, corner.1, CELL.0, CELL.1)
                })
                .collect();
        }
        let sizes: Vec<_> = self.list.iter().map(Paper::small_size).collect();
        let widths: Vec<_> = sizes.iter().map(|(width, _)| *width).collect();
        (in_a_row(&widths).into_iter().zip(sizes))
            .map(|(x, (width, height))| {
                let y = STRIP_TOP + (SMALL.1 - height) / 2.0;
                (x, y, width, height)
            })
            .collect()
    }

    /// Where a sheet is now, on its way to its place.
    fn now(&self, id: usize, place: (f32, f32)) -> (f32, f32) {
        let Some((from, since)) = self.slides.get(&id) else {
            return place;
        };
        let length = motion::duration(SLIDE).as_secs_f32();
        let at = motion::brake((since.elapsed().as_secs_f32() / length.max(1e-3)).min(1.0));
        (between(from.0, place.0, at), between(from.1, place.1, at))
    }

    /// Change the list, and let every sheet go from where it is to its place.
    fn rearrange(&mut self, change: impl FnOnce(&mut Vec<Paper>)) {
        let before: HashMap<usize, (f32, f32)> = (self.list.iter().zip(self.places()))
            .map(|(paper, (x, y, ..))| (paper.id, self.now(paper.id, (x, y))))
            .collect();
        let middle = self.row() / 2.0;
        change(&mut self.list);
        // The row is in the middle of the strip, so it grows both ways.
        let shift = if self.all || self.row() + 2.0 * GAP > self.room().0 {
            0.0
        } else {
            self.row() / 2.0 - middle
        };
        let places = self.places();
        let now = Instant::now();
        for (paper, (x, y, ..)) in self.list.iter().zip(places) {
            if let Some(from) = before.get(&paper.id) {
                let from = (from.0 + shift, from.1);
                if (from.0 - x).abs() > 0.5 || (from.1 - y).abs() > 0.5 {
                    self.slides.insert(paper.id, (from, now));
                }
            }
        }
    }

    /// Put a sheet in another place of the file.
    fn put(&mut self, id: usize, index: usize) {
        let Some(from) = self.list.iter().position(|paper| paper.id == id) else {
            return;
        };
        let index = index.min(self.list.len() - 1);
        if from != index {
            self.rearrange(|list| {
                let paper = list.remove(from);
                list.insert(index, paper);
            });
        }
    }

    /// Where the held sheet is on its ground.
    fn held(&self) -> Option<(usize, (f32, f32))> {
        let grip = self.grip.as_ref().filter(|grip| grip.moved)?;
        let ground = self.ground.get()?;
        let x = f32::from(grip.at.x - ground.left()) - grip.hold.0;
        let y = f32::from(grip.at.y - ground.top()) - grip.hold.1;
        if self.all {
            return Some((grip.id, (x, y)));
        }
        // In the strip it only goes sideways, a little higher.
        let height = self.paper(grip.id)?.small_size().1;
        Some((grip.id, (x, STRIP_TOP + (SMALL.1 - height) / 2.0 - 14.0)))
    }

    /// Give the held sheet the place it is over.
    fn follow(&mut self) {
        let (Some((id, (x, y))), columns) = (self.held(), columns(self.room().0)) else {
            return;
        };
        let index = if self.all {
            let middle = (x + CELL.0 / 2.0, y + CELL.1 / 2.0);
            slot_in_grid(middle, columns, self.list.len())
        } else {
            let others: Vec<f32> = (self.list.iter())
                .filter(|paper| paper.id != id)
                .map(|paper| paper.small_size().0)
                .collect();
            let width = self.paper(id).map_or(0.0, |paper| paper.small_size().0);
            slot_in_row(&others, width, x + width / 2.0)
        };
        self.put(id, index);
    }

    /// Turn the strip or the grid when a sheet is held at its edge.
    fn turn(&mut self) {
        let Some(grip) = self.grip.as_ref().filter(|grip| grip.moved) else {
            return;
        };
        let handle = if self.all { &self.grid } else { &self.strip };
        let (view, most, mut at) = (handle.bounds(), handle.max_offset(), handle.offset());
        let push = |at: Pixels, start: Pixels, end: Pixels| {
            let edge = px(EDGE);
            if at < start + edge {
                px(9.0)
            } else if at > end - edge {
                px(-9.0)
            } else {
                px(0.0)
            }
        };
        let before = at;
        if self.all {
            let by = push(grip.at.y, view.top(), view.bottom());
            at.y = (at.y + by).min(px(0.0)).max(-most.height);
        } else {
            let by = push(grip.at.x, view.left(), view.right());
            at.x = (at.x + by).min(px(0.0)).max(-most.width);
        }
        if at != before {
            handle.set_offset(at);
            self.follow();
        }
    }

    /// Show a sheet of the strip or the grid whole.
    fn bring(&mut self, id: usize) {
        let Some(index) = self.list.iter().position(|paper| paper.id == id) else {
            return;
        };
        let (x, y, width, height) = self.places()[index];
        let (room, handle) = (self.room(), if self.all { &self.grid } else { &self.strip });
        let mut at = handle.offset();
        if self.all {
            at.y = px(in_view(at.y.into(), y + 2.0 * RIM, height, room.1 - HEAD));
        } else if self.row() + 2.0 * GAP > room.0 {
            // The row starts after its margin.
            at.x = px(in_view(at.x.into(), x + GAP, width, room.0));
        }
        handle.set_offset(at);
    }

    /// How long the frames take to leave the page.
    fn flight_length(&self) -> Duration {
        FLIGHT + self.lag() * self.list.len().saturating_sub(1) as u32
    }

    fn lag(&self) -> Duration {
        (FLOCK / self.list.len().max(1) as u32).min(Duration::from_millis(110))
    }

    /// How far the flight of a sheet is, from 0 to 1.
    fn flown(&self, index: usize) -> f32 {
        let Some(since) = self.flight.filter(|_| motion::enabled()) else {
            return 1.0;
        };
        let gone = since.elapsed().as_secs_f32() - (self.lag() * index as u32).as_secs_f32();
        (gone / FLIGHT.as_secs_f32()).clamp(0.0, 1.0)
    }

    /// Whether something moves; also ends what has arrived.
    pub(super) fn moving(&mut self) -> bool {
        self.turn();
        let length = motion::duration(SLIDE);
        self.slides.retain(|_, (_, since)| since.elapsed() < length);
        if self
            .flight
            .is_some_and(|since| since.elapsed() > self.flight_length())
        {
            self.flight = None;
        }
        self.grip.is_some() || !self.slides.is_empty() || self.flight.is_some()
    }

    /// Take the pictures out, to free them.
    fn pictures(&mut self) -> Vec<Arc<RenderImage>> {
        let papers = self.list.iter_mut().chain(self.loose.as_mut());
        let mut pictures: Vec<_> = papers.filter_map(|paper| paper.small.take()).collect();
        pictures.extend(self.large.drain(..).map(|(_, large)| large.image));
        pictures
    }

    /// Forget what was read, but not the choices.
    fn clear(&mut self) {
        self.list.clear();
        self.loose = None;
        self.loose_layers = 0;
        self.whole = None;
        self.grip = None;
        self.slides.clear();
        self.flight = None;
        self.saved = None;
    }
}

impl Paper {
    fn small_size(&self) -> (f32, f32) {
        fitted(self.subject.size(), SMALL)
    }
}

/// Paints a picture over a whole place.
fn face(image: &Arc<RenderImage>) -> impl IntoElement + use<> {
    let image = image.clone();
    canvas(
        |_, _, _| (),
        move |bounds, (), window: &mut Window, _: &mut App| paint_picture(&image, bounds, window),
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// Remembers where it is painted.
fn mark(place: &Rc<Cell<Option<Bounds<Pixels>>>>) -> impl IntoElement + use<> {
    let place = place.clone();
    canvas(
        move |bounds, _, _| place.set(Some(bounds)),
        |_, (), _, _| (),
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

impl Shell {
    /// Whose order is kept: pages of two projects may have the same number.
    fn paper_place(&self) -> (ProjectId, PageId) {
        (self.projects.slots[self.projects.active].id, self.page)
    }

    /// Take the sheets that were read, in the order they were left.
    pub(super) fn take_papers(&mut self, read: Read, cx: &mut Context<Self>) {
        self.drop_papers(cx);
        let page = self.paper_place();
        let whole_page = self.exporting.things_are_page();
        let papers = &mut self.exporting.papers;
        papers.list = match papers.orders.get(&page).filter(|_| whole_page) {
            Some(order) => arranged(read.list, order),
            None => read.list,
        };
        papers.loose = read.loose;
        papers.loose_layers = read.loose_layers;
        papers.whole = read.whole;
        papers.chosen = papers.list.first().map_or(WHOLE, |paper| paper.id);
        papers
            .strip
            .set_offset(designer_ui::point(px(0.0), px(0.0)));
        papers.grid.set_offset(designer_ui::point(px(0.0), px(0.0)));
        self.draw_papers(cx);
    }

    /// Forget the sheets and free their pictures.
    pub(super) fn drop_papers(&mut self, cx: &mut Context<Self>) {
        let papers = &mut self.exporting.papers;
        let pictures = papers.pictures();
        papers.clear();
        free(pictures, cx);
    }

    /// Whether the window shows the sheets of a PDF.
    pub(super) fn on_papers(&self) -> bool {
        self.dialog == Some(Dialog::Export)
            && !self.exporting.film.shown
            && self.exporting.format == Format::Pdf
    }

    /// The next picture that is missing: the one seen large goes first.
    fn missing_picture(&self) -> Option<(usize, Arc<Subject>, bool)> {
        if !self.on_papers() {
            return None;
        }
        let papers = &self.exporting.papers;
        let front = papers.front();
        let drawn = papers.large.iter().any(|(id, _)| *id == front);
        let failed = papers.paper(front).is_some_and(|paper| paper.failed);
        if !drawn
            && !failed
            && let Some(subject) = papers.subject(front)
        {
            return Some((front, subject.clone(), true));
        }
        if papers.is_one() {
            return None;
        }
        let mut list = papers.list.iter();
        let paper = list.find(|paper| paper.small.is_none() && !paper.failed)?;
        Some((paper.id, paper.subject.clone(), false))
    }

    /// Draw the pictures that are missing, one after another.
    pub(super) fn draw_papers(&mut self, cx: &mut Context<Self>) {
        if self.exporting.papers.drawing || self.missing_picture().is_none() {
            return;
        }
        self.exporting.papers.drawing = true;
        cx.spawn(async move |this, cx| {
            loop {
                let next = this.update(cx, |this, _| {
                    let next = this.missing_picture();
                    if next.is_none() {
                        this.exporting.papers.drawing = false;
                    }
                    let state = &this.exporting;
                    let device = this.canvas.borrow().device();
                    next.map(|next| {
                        let (shared, assets) = (state.exporter.clone(), state.assets.clone());
                        (next, shared, assets, device, state.ticket)
                    })
                });
                let Ok(Some(((id, subject, large), shared, assets, device, ticket))) = next else {
                    return;
                };
                let work = cx.background_spawn(async move {
                    with_exporter(&shared, device, |exporter| {
                        let side = if large { LARGE_SIDE } else { SMALL_SIDE };
                        let scale = subject.scale_within(2.0, side);
                        exporter.png(&subject, &assets, scale, &|_| {})
                    })
                    .map(|png| on_paper(&png))
                });
                let picture = work.await;
                let stored = this.update(cx, |this, cx| {
                    this.exporting.used = Some(Instant::now());
                    if this.exporting.ticket != ticket {
                        return;
                    }
                    match picture {
                        Ok(Some(image)) => this.store_picture(id, image, large, cx),
                        Ok(None) => this.exporting.papers.fail(id),
                        Err(error) => {
                            this.exporting.papers.fail(id);
                            this.exporting.told = Some(strings::export_failed(&error));
                        }
                    }
                    cx.notify();
                });
                if stored.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    fn store_picture(
        &mut self,
        id: usize,
        image: Arc<RenderImage>,
        large: bool,
        cx: &mut Context<Self>,
    ) {
        let papers = &mut self.exporting.papers;
        if large {
            let since = Instant::now();
            papers.large.push((id, Preview { image, since }));
            if papers.large.len() > KEPT {
                let (_, old) = papers.large.remove(0);
                free(vec![old.image], cx);
            }
        } else if let Some(paper) = papers.list.iter_mut().find(|paper| paper.id == id) {
            paper.small = Some(image);
        }
    }

    /// Show the sheets of a PDF, that leave the picture of the page.
    pub(super) fn open_papers(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.exporting;
        state.papers.saved = None;
        let from_page = state.things_are_page() && state.has_picture();
        state.papers.flight =
            (from_page && motion::enabled() && !state.papers.is_one() && !state.papers.all)
                .then(Instant::now);
        self.draw_papers(cx);
        cx.notify();
    }

    /// Whether the sheets can be changed now.
    fn papers_rest(&self) -> bool {
        self.exporting.running.is_none() && !self.exporting.reading
    }

    /// Something of the file changed, so the last one is not it.
    fn papers_changed(&mut self, cx: &mut Context<Self>) {
        let whole_page = self.exporting.things_are_page();
        let place = self.paper_place();
        let papers = &mut self.exporting.papers;
        if whole_page {
            let order = papers.list.iter();
            let order = order.filter_map(|paper| Some((paper.node?, paper.out)));
            papers.orders.insert(place, order.collect());
        }
        papers.saved = None;
        self.exporting.told = None;
        self.draw_papers(cx);
        cx.notify();
    }

    fn choose_paper(&mut self, id: usize, cx: &mut Context<Self>) {
        let papers = &mut self.exporting.papers;
        papers.chosen = id;
        papers.bring(id);
        self.draw_papers(cx);
        cx.notify();
    }

    /// Leave a sheet out of the file, or put it back.
    fn toggle_paper(&mut self, id: usize, cx: &mut Context<Self>) {
        if !self.papers_rest() {
            return;
        }
        let mut list = self.exporting.papers.list.iter_mut();
        if let Some(paper) = list.find(|paper| paper.id == id) {
            paper.out = !paper.out;
            self.papers_changed(cx);
        }
    }

    /// Put what is in no frame in a sheet at the end, or take it out.
    pub(super) fn toggle_loose(&mut self, cx: &mut Context<Self>) {
        if !self.papers_rest() {
            return;
        }
        let papers = &mut self.exporting.papers;
        if let Some(paper) = papers.loose.take() {
            let id = paper.id;
            papers.rearrange(|list| list.push(paper));
            papers.chosen = id;
            papers.bring(id);
        } else if let Some(index) = papers.list.iter().position(|paper| paper.node.is_none()) {
            let mut taken = None;
            papers.rearrange(|list| taken = Some(list.remove(index)));
            papers.loose = taken;
            if papers.paper(papers.chosen).is_none() {
                papers.chosen = papers.list.last().map_or(WHOLE, |paper| paper.id);
            }
        }
        self.papers_changed(cx);
    }

    pub(super) fn set_one_paper(&mut self, one: bool, cx: &mut Context<Self>) {
        let papers = &mut self.exporting.papers;
        if self.exporting.running.is_none() && papers.one != one {
            papers.one = one;
            papers.flight = None;
            self.papers_changed(cx);
        }
    }

    fn drag_paper(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let papers = &mut self.exporting.papers;
        let Some(grip) = &mut papers.grip else {
            return;
        };
        grip.at = at;
        let far = |a: Pixels, b: Pixels| f32::from(a - b).abs() > DRAG;
        if !grip.moved && (far(at.x, grip.from.x) || far(at.y, grip.from.y)) {
            grip.moved = true;
            papers.chosen = grip.id;
            self.draw_papers(cx);
        }
        self.exporting.papers.follow();
        cx.notify();
    }

    fn drop_paper(&mut self, cx: &mut Context<Self>) {
        let papers = &mut self.exporting.papers;
        let held = papers.held();
        let Some(grip) = papers.grip.take() else {
            return;
        };
        if let Some((id, at)) = held {
            // It goes from the hand to its place.
            papers.slides.insert(id, (at, Instant::now()));
            self.papers_changed(cx);
        } else {
            self.choose_paper(grip.id, cx);
        }
    }

    /// Choose, move or leave out a sheet with the keyboard.
    pub(super) fn paper_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let papers = &self.exporting.papers;
        if !self.on_papers() || papers.is_one() || papers.grip.is_some() {
            return false;
        }
        let Some(index) = (papers.list.iter()).position(|paper| paper.id == papers.chosen) else {
            return false;
        };
        let row = if papers.all {
            columns(papers.room().0)
        } else {
            0
        };
        let to = match event.keystroke.key.as_str() {
            "left" => index.checked_sub(1),
            "right" => Some(index + 1),
            "up" if row > 0 => index.checked_sub(row),
            "down" if row > 0 => Some(index + row),
            "delete" => {
                self.toggle_paper(papers.chosen, cx);
                return true;
            }
            _ => return false,
        };
        let Some(to) = to.filter(|to| *to < papers.list.len()) else {
            return true;
        };
        if !event.keystroke.modifiers.control {
            self.choose_paper(papers.list[to].id, cx);
        } else if self.papers_rest() {
            let id = papers.chosen;
            self.exporting.papers.put(id, to);
            self.exporting.papers.bring(id);
            self.papers_changed(cx);
        }
        true
    }

    // The file.

    /// Ask where the PDF goes and make it.
    pub(super) fn export_pdf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = format!(
            "{}.pdf",
            super::export_view::file_name(&self.export_name(self.exporting.things_are_page()))
        );
        let folder = self.export_folder();
        let asked = cx.prompt_for_new_path(&folder, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(chosen) = asked.await else {
                return;
            };
            this.update_in(cx, |this, _, cx| match chosen {
                Ok(Some(path)) => this.make_pdf(&path, cx),
                Ok(None) => {}
                Err(error) => {
                    this.exporting.told = Some(strings::dialog_failed(&error));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Make the PDF in another thread, sheet by sheet.
    pub(super) fn make_pdf(&mut self, place: &Path, cx: &mut Context<Self>) {
        if !self.exporting.is_ready() {
            return;
        }
        let (path, overwrite) = free_extension(place, "pdf");
        let name = self.export_name(self.exporting.things_are_page());
        let state = &mut self.exporting;
        let papers = &mut state.papers;
        let outlined = papers.outlined;
        let sheets: Vec<(String, Arc<Subject>)> = if papers.is_one() {
            let whole = papers.whole.iter();
            whole.map(|whole| (name.clone(), whole.clone())).collect()
        } else {
            (papers.going())
                .map(|paper| (paper.name.clone(), paper.subject.clone()))
                .collect()
        };
        papers.saved = None;
        papers.flight = None;
        let done = Arc::new(AtomicU32::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        state.told = None;
        let since = Instant::now();
        let shown = (EACH * sheets.len() as u32).clamp(super::export_view::SWEEP, ALL);
        let length = motion::duration(shown);
        state.running = Some(Running {
            since,
            length: shown,
            done: done.clone(),
            stop: stop.clone(),
            result: None,
        });
        let (shared, assets) = (state.exporter.clone(), state.assets.clone());
        let device = self.canvas.borrow().device();
        cx.spawn(async move |this, cx| {
            let (told, file) = (done.clone(), path.clone());
            let halt = stop.clone();
            let work = cx.background_spawn(async move {
                let sheets: Vec<Sheet<'_>> = (sheets.iter())
                    .map(|(name, subject)| Sheet { name, subject })
                    .collect();
                let total = sheets.len().max(1);
                let (bytes, _) = designer_render::pdf::write(
                    &name,
                    &sheets,
                    &assets,
                    outlined,
                    &mut RenderContext::default(),
                    &mut |subject, assets, scale| {
                        with_exporter(&shared, device.clone(), |exporter| {
                            exporter.png(subject, assets, scale, &|_| {})
                        })
                    },
                    &|index| {
                        told.store((index * 990 / total) as u32, Ordering::Relaxed);
                        !halt.load(Ordering::Relaxed)
                    },
                )?;
                // Until the last sheet is seen to be made it can be stopped, so
                // the file is not written before.
                while since.elapsed() < length && !halt.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(15));
                }
                if halt.load(Ordering::Relaxed) {
                    return Err(String::new());
                }
                write(&file, &bytes, overwrite)
            });
            let result = work.await;
            this.update(cx, |this, cx| {
                let state = &mut this.exporting;
                state.used = Some(Instant::now());
                if stop.load(Ordering::Relaxed) && result.is_err() {
                    state.running = None;
                    state.told = Some(strings::pdf_stopped().to_owned());
                } else if let Some(running) = &mut state.running {
                    done.store(1000, Ordering::Relaxed);
                    running.result = Some(match &result {
                        Ok(()) => strings::exported(1, &path),
                        Err(error) => strings::export_failed(error),
                    });
                    state.papers.saved = result.is_ok().then_some(path);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn stop_pdf(&mut self, cx: &mut Context<Self>) {
        if let Some(running) = &self.exporting.running {
            running.stop.store(true, Ordering::Relaxed);
            cx.notify();
        }
    }

    /// The sheet that is being made, from 0, while there is one.
    fn making(&self) -> Option<usize> {
        let count = self.exporting.papers.count().max(1);
        let at = self.exporting.sweep()?;
        Some(((at * count as f32) as usize).min(count - 1))
    }

    // How it looks.

    /// The sheets: one large and all of them in a strip, or all at once.
    pub(super) fn pdf_stage(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let papers = &self.exporting.papers;
        let room = papers.room();
        let stage = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .rounded(px(metrics::RADIUS_L))
            .bg(rgb(palette.well))
            .child(mark(&papers.stage));
        if papers.count() == 0 && papers.list.is_empty() {
            let text = if self.exporting.reading || self.exporting.wanted {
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
                    .justify_center(),
            );
        }
        if papers.is_one() {
            let place = (28.0, 24.0, room.0 - 56.0, room.1 - 48.0);
            return stage.children(self.large_paper(WHOLE, place, 1.0, palette));
        }
        let stage = if papers.all {
            stage.child(self.paper_grid(palette, cx))
        } else {
            let place = (33.0, 24.0, room.0 - 66.0, room.1 - STRIP - 80.0);
            let making = self.making().and_then(|at| papers.going().nth(at));
            // The one that is made comes to the front if it is ready.
            let front = (making.map(|paper| paper.id))
                .filter(|id| papers.large.iter().any(|(known, _)| known == id))
                .unwrap_or(papers.chosen);
            let shown = match papers.flight.filter(|_| motion::enabled()) {
                Some(since) => {
                    let late = papers.flight_length().saturating_sub(motion::OPEN);
                    let gone = since.elapsed().saturating_sub(late).as_secs_f32();
                    motion::brake((gone / motion::OPEN.as_secs_f32()).min(1.0))
                }
                None => 1.0,
            };
            let caption = papers.paper(front).map(|paper| {
                let (width, height) = paper.subject.pixels(1.0);
                muted(format!("{}   {width} × {height}", paper.name), palette)
                    .absolute()
                    .left(px(20.0))
                    .right(px(20.0))
                    .bottom(px(STRIP + 14.0))
                    .text_size(px(12.5))
                    .text_center()
                    .truncate()
                    .opacity(shown)
            });
            stage
                .children(self.large_paper(front, place, shown, palette))
                .children(caption)
                .child(self.paper_strip(palette, cx))
                .children(self.flying_papers(palette))
        };
        let all = papers.all;
        let label = if all {
            strings::pdf_see_one()
        } else {
            strings::pdf_see_all()
        };
        let toggle = icon_button("papers-all", Icon::Tiles, label, palette, all)
            .absolute()
            .top(px(metrics::SPACE_M))
            .right(px(metrics::SPACE_M))
            .size(px(32.0))
            .rounded(px(8.0))
            .when(!all, |this| {
                this.bg(rgb(palette.raised))
                    .border_color(rgb(palette.border))
            })
            .on_click(cx.listener(|this, _, _, cx| {
                let papers = &mut this.exporting.papers;
                papers.all = !papers.all;
                papers.slides.clear();
                papers.flight = None;
                papers.bring(papers.chosen);
                cx.notify();
            }));
        stage.child(toggle)
    }

    /// A sheet as large as its place lets it be.
    fn large_paper(
        &self,
        id: usize,
        place: (f32, f32, f32, f32),
        shown: f32,
        palette: &Palette,
    ) -> Option<Div> {
        let papers = &self.exporting.papers;
        let (width, height) = fitted(papers.subject(id)?.size(), (place.2, place.3));
        let known = papers.large.iter().find(|(known, _)| *known == id);
        let small = papers.paper(id).and_then(|paper| paper.small.as_ref());
        let image = known.map(|(_, large)| &large.image).or(small);
        Some(
            div()
                .absolute()
                .left(px(place.0 + (place.2 - width) / 2.0))
                .top(px(place.1 + (place.3 - height) / 2.0))
                .w(px(width))
                .h(px(height))
                .rounded(px(3.0))
                // Its edge would show around a dark picture.
                .when(image.is_none(), |this| this.bg(rgb(0xffffff)))
                .shadow(vec![raised_shadow(palette, 0.6)])
                .opacity(shown)
                .children(image.map(face)),
        )
    }

    fn paper_strip(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let papers = &self.exporting.papers;
        let (room, row) = (papers.room().0, papers.row());
        let ground = div()
            .relative()
            .flex_none()
            .w(px(row))
            .h(px(STRIP - 1.0))
            .child(mark(&papers.ground))
            .children(self.small_papers(palette, cx));
        let gone = -f32::from(papers.strip.offset().x);
        let long = row + 2.0 * GAP;
        let clear = |alpha: u32| designer_ui::rgba((palette.row << 8) | alpha);
        let edge = |angle: f32| {
            (div().absolute().top_0().bottom_0().w(px(40.0))).bg(designer_ui::linear_gradient(
                angle,
                designer_ui::linear_color_stop(clear(0), 0.0),
                designer_ui::linear_color_stop(clear(255), 1.0),
            ))
        };
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .h(px(STRIP))
            .bg(rgb(palette.row))
            .border_t_1()
            .border_color(rgb(palette.border))
            .child(
                div()
                    .id("papers")
                    .flex()
                    .size_full()
                    .overflow_x_scroll()
                    .track_scroll(&papers.strip)
                    .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, _, cx| {
                        let strip = &this.exporting.papers.strip;
                        let delta = event.delta.pixel_delta(px(40.0));
                        let mut at = strip.offset();
                        at.x = (at.x + delta.y + delta.x)
                            .min(px(0.0))
                            .max(-strip.max_offset().width);
                        strip.set_offset(at);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .justify_center()
                            .w(px(long.max(room)))
                            .h_full()
                            .child(ground),
                    ),
            )
            .when(long > room && gone > 0.5, |this| {
                this.child(edge(270.0).left_0())
            })
            .when(long > room && gone < long - room - 0.5, |this| {
                this.child(edge(90.0).right_0())
            })
    }

    /// Every sheet at once, in rows.
    fn paper_grid(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let papers = &self.exporting.papers;
        let columns = columns(papers.room().0);
        let rows = papers.list.len().div_ceil(columns);
        let width = columns as f32 * STEP.0 - (STEP.0 - CELL.0);
        div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(HEAD))
                    .px(px(22.0))
                    .font_weight(designer_ui::FontWeight::SEMIBOLD)
                    .child(strings::pdf_sheets(papers.count())),
            )
            .child(
                div()
                    .id("papers-grid")
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .justify_center()
                    .overflow_y_scroll()
                    .track_scroll(&papers.grid)
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            // The line of the chosen one goes around it.
                            .mt(px(2.0 * RIM))
                            .w(px(width))
                            .h(px(rows as f32 * STEP.1))
                            .child(mark(&papers.ground))
                            .children(self.small_papers(palette, cx)),
                    ),
            )
    }

    /// The sheets on their ground, with the held one over the others.
    fn small_papers(&self, palette: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let papers = &self.exporting.papers;
        let held = papers.held();
        let making = self.making();
        let finished = making.is_none() && papers.saved.is_some();
        let mut number = 0;
        let mut over = None;
        let mut shown = Vec::new();
        for (index, (paper, place)) in papers.list.iter().zip(papers.places()).enumerate() {
            let turn = number;
            number += usize::from(!paper.out);
            let done = !paper.out && (finished || making.is_some_and(|at| turn < at));
            let chosen = match making {
                Some(at) => !paper.out && turn == at,
                None => paper.id == papers.chosen,
            };
            if papers.flown(index) < 1.0 {
                continue;
            }
            let look = Look {
                number: (!paper.out).then_some(turn + 1),
                chosen,
                done,
                held: held.is_some_and(|(id, _)| id == paper.id),
            };
            if let Some((_, at)) = held.filter(|(id, _)| *id == paper.id) {
                shown.push(self.paper_slot(place, turn + 1, palette).into_any_element());
                over = Some(self.small_paper(paper, at, place, look, palette, cx));
            } else {
                let at = papers.now(paper.id, (place.0, place.1));
                shown.push(self.small_paper(paper, at, place, look, palette, cx));
            }
        }
        shown.extend(over);
        shown
    }

    /// Where the held sheet would go.
    fn paper_slot(&self, place: (f32, f32, f32, f32), number: usize, palette: &Palette) -> Div {
        let slot = div()
            .absolute()
            .left(px(place.0))
            .top(px(place.1))
            .w(px(place.2))
            .h(px(place.3))
            .rounded(px(6.0))
            .border_2()
            .border_color(rgb(palette.accent))
            .bg(rgb(palette.selected_soft));
        if self.exporting.papers.all {
            return slot;
        }
        div().absolute().top_0().left_0().child(slot).child(
            div()
                .absolute()
                .left(px(place.0 + place.2 / 2.0 - 14.0))
                .top(px(STRIP_TOP + SMALL.1 + 10.0))
                .w(px(28.0))
                .text_center()
                .text_size(px(12.0))
                .font_weight(designer_ui::FontWeight::SEMIBOLD)
                .text_color(rgb(palette.accent))
                .child(number.to_string()),
        )
    }

    /// A sheet of the strip or the grid with its number.
    fn small_paper(
        &self,
        paper: &Paper,
        at: (f32, f32),
        place: (f32, f32, f32, f32),
        look: Look,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let all = self.exporting.papers.all;
        let id = paper.id;
        // In the grid the sheet is inside of a tile.
        let (width, height, inset) = if all {
            let (width, height) = fitted(paper.subject.size(), (CELL.0 - 16.0, CELL.1 - 36.0));
            let left = (CELL.0 - width) / 2.0;
            (width, height, (left, 8.0 + (CELL.1 - 36.0 - height) / 2.0))
        } else {
            (place.2, place.3, (0.0, 0.0))
        };
        let sheet = div()
            .absolute()
            .left(px(inset.0))
            .top(px(inset.1))
            .w(px(width))
            .h(px(height))
            .rounded(px(2.0))
            .overflow_hidden()
            .when(paper.small.is_none(), |this| this.bg(rgb(0xffffff)))
            .when(paper.out, |this| this.opacity(0.24))
            .children(self.paper_face(paper, width, height));
        let (box_width, box_height) = (place.2, place.3);
        let ring = div()
            .absolute()
            .left(px(-RIM))
            .top(px(-RIM))
            .w(px(box_width + 2.0 * RIM))
            .h(px(box_height + 2.0 * RIM))
            .rounded(px(7.0))
            .border_2()
            .border_color(rgb(palette.accent))
            .when(look.held, |this| {
                this.bg(rgb(palette.raised))
                    .shadow(vec![raised_shadow(palette, 1.0)])
            });
        let tile = all.then(|| {
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .rounded(px(8.0))
                .bg(rgb(if look.chosen {
                    palette.selected_soft
                } else {
                    palette.row
                }))
        });
        let body = div()
            .id(("paper", id))
            .tab_index(0)
            .absolute()
            .top_0()
            .left_0()
            .w(px(box_width))
            .h(px(box_height))
            .cursor_pointer()
            .rounded(px(3.0))
            .children(tile)
            .when(look.chosen || look.held, |this| this.child(ring))
            .child(sheet)
            .when(look.done, |this| {
                this.child(
                    div()
                        .absolute()
                        .left(px(inset.0 + width - 10.0))
                        .top(px(inset.1 - 7.0))
                        .size(px(16.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(rgb(palette.selected))
                        .child(icon_image(Icon::Check, palette.selected_text).size(px(10.0))),
                )
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    let rest = this.papers_rest();
                    let papers = &mut this.exporting.papers;
                    let Some(ground) = papers.ground.get().filter(|_| rest) else {
                        return;
                    };
                    let from = event.position;
                    papers.grip = Some(Grip {
                        id,
                        from,
                        at: from,
                        hold: (
                            f32::from(from.x - ground.left()) - at.0,
                            f32::from(from.y - ground.top()) - at.1,
                        ),
                        moved: false,
                    });
                    cx.notify();
                }),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                // The pointer already chose it when it was let go.
                if this.exporting.papers.chosen != id && this.papers_rest() {
                    this.choose_paper(id, cx);
                }
            }));
        let label = if paper.out {
            strings::pdf_put_back()
        } else {
            strings::pdf_leave_out()
        };
        let pill = div()
            .flex()
            .items_center()
            .justify_center()
            .min_w(px(24.0))
            .h(px(20.0))
            .px(px(6.0))
            .rounded_full()
            .text_size(px(12.0))
            .font_weight(designer_ui::FontWeight::SEMIBOLD)
            .when(look.chosen && look.number.is_some(), |this| {
                this.bg(rgb(palette.selected))
                    .text_color(rgb(palette.selected_text))
            })
            .map(|this| match look.number {
                Some(number) => this.child(number.to_string()),
                None => this.child(icon_image(Icon::EyeOff, palette.text_muted).size(px(14.0))),
            });
        let below = if all {
            CELL.1 - 24.0
        } else {
            STRIP_TOP + SMALL.1 + 10.0 - (STRIP_TOP + (SMALL.1 - box_height) / 2.0)
        };
        let number = div()
            .id(("paper-number", id))
            .tab_index(0)
            .absolute()
            .left(px(box_width / 2.0 - 20.0))
            .top(px(below))
            .w(px(40.0))
            .h(px(20.0))
            .flex()
            .justify_center()
            .cursor_pointer()
            .rounded(px(6.0))
            .tooltip(tooltip(label, palette))
            .focus(|style| style.bg(rgb(palette.hover)))
            .child(pill)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.toggle_paper(id, cx);
            }));
        div()
            .absolute()
            .left(px(at.0))
            .top(px(at.1))
            .w(px(box_width))
            .h(px(box_height))
            .child(body)
            .when(!look.held || all, |this| this.child(number))
            .into_any_element()
    }

    /// The picture of a sheet, or meanwhile its part of the picture of the
    /// page.
    fn paper_face(&self, paper: &Paper, width: f32, height: f32) -> Option<AnyElement> {
        if let Some(small) = &paper.small {
            return Some(face(small).into_any_element());
        }
        let (whole, image) = self.page_picture()?;
        let part = paper.subject.area();
        let scale = (f64::from(width) / part.width.max(1.0)) as f32;
        Some(
            div()
                .absolute()
                .left(px((whole.x - part.x) as f32 * scale))
                .top(px((whole.y - part.y) as f32 * scale))
                .w(px(whole.width as f32 * scale))
                .h(px((whole.height as f32 * scale).max(height)))
                .child(face(image))
                .into_any_element(),
        )
    }

    /// The part of the page that its picture shows, and the picture.
    fn page_picture(&self) -> Option<(designer_core::Rect, &Arc<RenderImage>)> {
        let state = &self.exporting;
        let whole = (state.papers.whole.as_ref()).filter(|_| state.things_are_page())?;
        Some((whole.area(), state.picture()?))
    }

    /// The frames on their way from the page to the strip.
    fn flying_papers(&self, palette: &Palette) -> Vec<Div> {
        let papers = &self.exporting.papers;
        let Some((whole, _)) = (self.page_picture()).filter(|_| papers.flight.is_some()) else {
            return Vec::new();
        };
        let room = papers.room();
        // As the picture of the page was, with its margins.
        let page = fitted((whole.width, whole.height), (room.0 - 40.0, room.1 - 40.0));
        let scale = page.0 / whole.width as f32;
        let corner = ((room.0 - page.0) / 2.0, (room.1 - page.1) / 2.0);
        let start = ((room.0 - papers.row()) / 2.0).max(GAP);
        // Those that leave first go over the ones still in the page.
        (papers.list.iter().zip(papers.places()).enumerate().rev())
            .filter(|(index, _)| papers.flown(*index) < 1.0)
            .map(|(index, (paper, place))| {
                let at = motion::sweep(papers.flown(index));
                let area = paper.subject.area();
                let from = (
                    corner.0 + (area.x - whole.x) as f32 * scale,
                    corner.1 + (area.y - whole.y) as f32 * scale,
                    area.width as f32 * scale,
                    area.height as f32 * scale,
                );
                let to = (start + place.0, room.1 - STRIP + 1.0 + place.1);
                let (width, height) = (between(from.2, place.2, at), between(from.3, place.3, at));
                div()
                    .absolute()
                    .left(px(between(from.0, to.0, at)))
                    .top(px(between(from.1, to.1, at)))
                    .w(px(width))
                    .h(px(height))
                    .rounded(px(2.0))
                    .overflow_hidden()
                    .bg(rgb(0xffffff))
                    .when(at > 0.0, |this| {
                        this.shadow(vec![raised_shadow(palette, 0.5)])
                    })
                    .children(self.paper_face(paper, width, height))
            })
            .collect()
    }

    /// Follows the pointer wherever it goes while it holds a sheet.
    pub(super) fn paper_grip(&self, cx: &mut Context<Self>) -> Option<Div> {
        self.exporting.papers.grip.as_ref()?;
        let shell = cx.weak_entity();
        let follow = canvas(
            |_, _, _| (),
            move |_, (), window: &mut Window, _: &mut App| {
                let moved = shell.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == designer_ui::DispatchPhase::Capture {
                        let _ = moved.update(cx, |this, cx| this.drag_paper(event.position, cx));
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase == designer_ui::DispatchPhase::Capture
                        && event.button == MouseButton::Left
                    {
                        let _ = shell.update(cx, |this, cx| this.drop_paper(cx));
                    }
                });
            },
        );
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .child(follow.absolute().top_0().left_0().size_0()),
        )
    }

    /// The choices of a PDF.
    pub(super) fn pdf_choices(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let papers = &self.exporting.papers;
        let (one, frames) = (papers.is_one(), !papers.list.is_empty());
        let title = |label: &'static str| {
            div()
                .text_size(px(14.0))
                .font_weight(designer_ui::FontWeight::SEMIBOLD)
                .child(label)
        };
        let whole = papers.whole.as_ref().map_or(String::new(), |whole| {
            let (width, height) = whole.pixels(1.0);
            format!("{width} × {height}")
        });
        let each = strings::pdf_sheets(papers.going().count());
        let card = |id: &'static str, label: &'static str, detail: String, chosen: bool| {
            let ink = if chosen {
                palette.accent
            } else {
                palette.text_muted
            };
            let drawing = if id == "pdf-each" {
                sheets_drawing(ink)
            } else {
                sheet_drawing(ink)
            };
            control(id, palette, false)
                .flex_1()
                .flex_col()
                .justify_center()
                .h(px(86.0))
                .rounded(px(9.0))
                .bg(rgb(if chosen {
                    palette.selected_soft
                } else {
                    palette.well
                }))
                .border_color(rgb(if chosen {
                    palette.accent
                } else {
                    palette.border
                }))
                .child(drawing)
                .child(
                    div()
                        .mt(px(4.0))
                        .font_weight(designer_ui::FontWeight::SEMIBOLD)
                        .child(label),
                )
                .child(muted(detail, palette).text_size(px(11.0)))
        };
        let cards = div()
            .flex()
            .gap(px(metrics::SPACE_S))
            .child(
                card("pdf-each", strings::pdf_each(), each, !one)
                    .when(!frames, |this| {
                        this.opacity(0.45)
                            .tooltip(tooltip(strings::pdf_no_frames(), palette))
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.set_one_paper(false, cx))),
            )
            .child(
                card("pdf-one", strings::pdf_one(), whole, one)
                    .on_click(cx.listener(|this, _, _, cx| this.set_one_paper(true, cx))),
            );
        let texts = [
            (Icon::Text, strings::pdf_text(), false),
            (Icon::Pen, strings::export_outlines(), true),
        ];
        let texts = div()
            .flex()
            .p(px(2.0))
            .rounded(px(7.0))
            .bg(rgb(palette.well))
            .children(
                texts
                    .into_iter()
                    .enumerate()
                    .map(|(index, (icon, label, outlined))| {
                        segment(("pdf-text", index), palette, papers.outlined == outlined)
                            .flex_1()
                            .gap(px(metrics::SPACE_XS))
                            .child(icon_image(icon, palette.text))
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.papers_rest() {
                                    this.exporting.papers.outlined = outlined;
                                    this.papers_changed(cx);
                                }
                            }))
                    }),
            );
        let with_loose = papers.list.iter().any(|paper| paper.node.is_none());
        let loose = (!one && papers.loose_layers > 0).then(|| {
            div()
                .flex()
                .flex_none()
                .pt(px(metrics::SPACE_S))
                .border_t_1()
                .border_color(rgb(palette.border))
                .child(
                    control("pdf-loose", palette, false)
                        .flex_1()
                        .justify_between()
                        .px(px(0.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .font_weight(designer_ui::FontWeight::SEMIBOLD)
                                        .child(strings::pdf_loose()),
                                )
                                .child(
                                    muted(strings::pdf_loose_hint(papers.loose_layers), palette)
                                        .text_size(px(metrics::TEXT_S)),
                                ),
                        )
                        .child(switch(with_loose, palette))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_loose(cx))),
                )
        });
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(metrics::SPACE_M))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(metrics::SPACE_S))
                    .child(title(strings::pdf_paper()))
                    .child(cards),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(metrics::SPACE_S))
                    .child(title(strings::export_texts()))
                    .child(texts)
                    .child(
                        muted(strings::pdf_text_hint(papers.outlined), palette)
                            .text_size(px(metrics::TEXT_S)),
                    ),
            )
            .children(loose)
    }

    /// What is told under the choices, and what can be done.
    pub(super) fn pdf_foot(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let state = &self.exporting;
        let count = state.papers.count();
        let ready = state.is_ready();
        let summary = strings::pdf_summary(count);
        let foot = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(metrics::SPACE_S));
        if let Some(at) = self.making() {
            let part = state.sweep().unwrap_or_default();
            let bar = div()
                .relative()
                .h(px(4.0))
                .rounded_full()
                .bg(rgb(palette.border))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .h_full()
                        .w(designer_ui::relative(part))
                        .rounded_full()
                        .bg(rgb(palette.accent)),
                );
            return foot
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(metrics::SPACE_S))
                        .child(
                            div()
                                .font_weight(designer_ui::FontWeight::SEMIBOLD)
                                .child(strings::pdf_making(at + 1, count)),
                        )
                        .child(bar),
                )
                .child(
                    self.export_button(Icon::Close, strings::pdf_stop(), true, palette)
                        .on_click(cx.listener(|this, _, _, cx| this.stop_pdf(cx))),
                );
        }
        let saved = state.papers.saved.clone();
        let told = state.told.clone();
        let icon = if saved.is_some() {
            Icon::Check
        } else {
            Icon::Export
        };
        let folder = saved.clone().map(|path| {
            icon_button(
                "pdf-folder",
                Icon::FolderOpen,
                strings::pdf_open_folder(),
                palette,
                false,
            )
            .size(px(48.0))
            .rounded(px(metrics::SPACE_M))
            .bg(rgb(palette.well))
            .border_color(rgb(palette.border))
            .on_click(cx.listener(move |this, _, _, cx| {
                // It opens the folder with the file selected.
                let mut chosen = std::ffi::OsString::from("/select,");
                chosen.push(&path);
                let opened = std::process::Command::new("explorer").arg(chosen).spawn();
                if let Err(error) = opened {
                    this.exporting.told = Some(strings::dialog_failed(&error));
                    cx.notify();
                }
            }))
        });
        foot.child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(metrics::TEXT_S))
                .font_weight(designer_ui::FontWeight::SEMIBOLD)
                .when(saved.is_some(), |this| this.text_color(rgb(palette.accent)))
                .child(told.unwrap_or_else(|| summary.clone())),
        )
        .children(folder)
        .child(
            self.export_button(icon, strings::pdf_go(count), ready, palette)
                .when(ready, |this| {
                    this.on_click(cx.listener(|this, _, window, cx| this.export_pdf(window, cx)))
                }),
        )
    }

    /// What an assistive program is told of the sheets.
    pub(super) fn papers_told(&self) -> (String, Vec<(&'static str, bool)>) {
        let papers = &self.exporting.papers;
        let summary = strings::pdf_summary(papers.count());
        let names: Vec<&str> = if papers.is_one() {
            Vec::new()
        } else {
            papers.going().map(|paper| paper.name.as_str()).collect()
        };
        let told = (self.exporting.told.clone()).unwrap_or(summary);
        let mut choices = vec![
            (strings::pdf_each(), !papers.is_one()),
            (strings::pdf_one(), papers.is_one()),
            (strings::pdf_text(), !papers.outlined),
            (strings::export_outlines(), papers.outlined),
        ];
        if papers.loose_layers > 0 {
            let with_loose = papers.list.iter().any(|paper| paper.node.is_none());
            choices.push((strings::pdf_loose(), with_loose));
        }
        (format!("{}. {told}", names.join(", ")), choices)
    }

    /// Change one of the choices of [`Self::papers_told`].
    pub(super) fn choose_papers(&mut self, index: usize, cx: &mut Context<Self>) {
        match index {
            0 | 1 => self.set_one_paper(index == 1, cx),
            2 | 3 if self.papers_rest() => {
                self.exporting.papers.outlined = index == 3;
                self.papers_changed(cx);
            }
            4 => self.toggle_loose(cx),
            _ => {}
        }
    }
}

/// How a sheet of the strip is shown.
struct Look {
    /// Its place in the file, when it goes.
    number: Option<usize>,
    chosen: bool,
    done: bool,
    held: bool,
}

impl Papers {
    fn fail(&mut self, id: usize) {
        if let Some(paper) = self.list.iter_mut().find(|paper| paper.id == id) {
            paper.failed = true;
        } else {
            self.whole = None;
        }
    }
}

/// Free pictures of the interface.
fn free(pictures: Vec<Arc<RenderImage>>, cx: &mut Context<Shell>) {
    if !pictures.is_empty() {
        // Later, because the window being updated cannot be reached now.
        cx.defer(move |cx| {
            for picture in pictures {
                cx.drop_image(picture, None);
            }
        });
    }
}

/// Three sheets, one beside another.
fn sheets_drawing(ink: u32) -> Div {
    div()
        .flex()
        .gap(px(6.0))
        .h(px(30.0))
        .items_center()
        .children((0..3).map(|_| {
            div()
                .w(px(16.0))
                .h(px(22.0))
                .rounded(px(2.0))
                .border_1()
                .border_color(rgb(ink))
        }))
}

/// A sheet with several things.
fn sheet_drawing(ink: u32) -> Div {
    let part = |x: f32, y: f32, width: f32, height: f32| {
        div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(width))
            .h(px(height))
            .rounded(px(1.0))
            .bg(rgb(ink))
    };
    div()
        .relative()
        .w(px(50.0))
        .h(px(30.0))
        .rounded(px(3.0))
        .border_1()
        .border_color(rgb(ink))
        .child(part(4.0, 4.0, 16.0, 9.0))
        .child(part(23.0, 4.0, 8.0, 9.0))
        .child(part(34.0, 4.0, 10.0, 9.0))
        .child(part(4.0, 16.0, 24.0, 8.0))
        .child(part(31.0, 16.0, 13.0, 8.0))
}

/// Tells pages from layers in what is read.
pub(super) fn is_page(things: &[Thing]) -> bool {
    matches!(things, [thing] if thing.layer.is_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(id: u64, x: f64, y: f64) -> Node {
        let mut node = Node::clone(&sample_document().pages[0].nodes[0]);
        node.id = NodeId(id);
        node.name = format!("Frame {id}");
        node.kind = NodeKind::Frame {
            clips_content: true,
            corner_radius: 0.0,
        };
        node.bounds = designer_core::Rect::new(x, y, 300.0, 200.0);
        node.fill = Some(designer_core::Color::rgb(255, 255, 255));
        node.children = Vec::new();
        node
    }

    fn page() -> Page {
        let mut loose = frame(904, 900.0, 0.0);
        loose.kind = NodeKind::Rectangle { corner_radius: 0.0 };
        Page {
            nodes: [
                frame(903, 0.0, 400.0),
                frame(902, 400.0, 0.0),
                frame(901, 0.0, 0.0),
                loose,
            ]
            .map(Into::into)
            .to_vec(),
            ..Page::clone(&sample_document().pages[0])
        }
    }

    fn papers() -> Papers {
        let read = read(&page(), &[]);
        Papers {
            list: read.list,
            loose: read.loose,
            loose_layers: read.loose_layers,
            whole: read.whole,
            ..Papers::default()
        }
    }

    fn nodes(papers: &Papers) -> Vec<Option<u64>> {
        let list = papers.list.iter();
        list.map(|paper| paper.node.map(|node| node.0)).collect()
    }

    #[test]
    fn each_frame_is_a_sheet_and_what_is_loose_is_told() {
        let mut papers = papers();
        assert_eq!(nodes(&papers), [Some(901), Some(902), Some(903)]);
        assert_eq!((papers.count(), papers.loose_layers), (3, 1));
        papers.list[1].out = true;
        assert_eq!(papers.count(), 2);
        papers.one = true;
        assert_eq!(papers.count(), 1);
        // Without frames everything is one sheet.
        papers.one = false;
        papers.list.clear();
        assert_eq!((papers.is_one(), papers.count()), (true, 1));
        // The layers that are chosen are the sheets, and nothing is loose.
        let some = read(&page(), &[NodeId(904), NodeId(901)]);
        let ids: Vec<_> = some.list.iter().map(|paper| paper.node).collect();
        assert_eq!(ids, [Some(NodeId(901)), Some(NodeId(904))]);
        assert!(some.loose.is_none());
        // What is in a frame that is chosen too goes with it.
        let mut page = page();
        let mut outer = Node::clone(&page.nodes[2]);
        outer.children = vec![frame(905, 10.0, 10.0).into()];
        page.nodes[2] = outer.into();
        let some = read(&page, &[NodeId(905), NodeId(901)]);
        let ids: Vec<_> = some.list.iter().map(|paper| paper.node).collect();
        assert_eq!(ids, [Some(NodeId(901))]);
    }

    #[test]
    fn the_order_is_kept_and_new_frames_go_last() {
        let left = [
            (NodeId(902), true),
            (NodeId(77), false),
            (NodeId(901), false),
        ];
        let list = arranged(papers().list, &left);
        let kept: Vec<_> = (list.iter())
            .map(|paper| (paper.node.map_or(0, |node| node.0), paper.out))
            .collect();
        assert_eq!(kept, [(902, true), (901, false), (903, false)]);
    }

    #[test]
    fn a_sheet_takes_the_place_it_is_over_and_stays_there() {
        let widths = [86.0, 29.0, 119.0, 32.0];
        let starts = in_a_row(&widths);
        for (index, start) in starts.into_iter().enumerate() {
            let mut others = widths.to_vec();
            let own = others.remove(index);
            // At rest it is in its own place, however wide the others are.
            assert_eq!(slot_in_row(&others, own, start + own / 2.0), index);
        }
        assert_eq!(slot_in_row(&widths[1..], widths[0], 1_000.0), 3);
        assert_eq!(slot_in_row(&widths[1..], widths[0], -50.0), 0);
        assert_eq!(columns(604.0), 5);
        assert_eq!(columns(10.0), 1);
        assert_eq!(slot_in_grid((STEP.0 * 2.5, STEP.1 * 1.5), 5, 20), 7);
        assert_eq!(slot_in_grid((9_000.0, 9_000.0), 5, 20), 19);
        assert_eq!(slot_in_grid((-5.0, -5.0), 5, 20), 0);
    }

    #[test]
    fn the_strip_turns_only_as_far_as_it_needs() {
        // It is already whole, it is past the end, it is before the start.
        assert_eq!(in_view(-100.0, 200.0, 80.0, 600.0), -100.0);
        assert_eq!(in_view(0.0, 700.0, 80.0, 600.0), -196.0);
        assert_eq!(in_view(-500.0, 200.0, 80.0, 600.0), -184.0);
        assert_eq!(in_view(-500.0, 0.0, 80.0, 600.0), 0.0);
        // One that does not fit shows its start.
        assert_eq!(in_view(0.0, 700.0, 900.0, 600.0), -684.0);
    }

    #[test]
    fn another_page_does_not_say_that_it_is_saved() {
        let mut papers = papers();
        papers.saved = Some(PathBuf::from("one.pdf"));
        papers.outlined = true;
        papers.clear();
        assert_eq!((papers.saved, papers.outlined), (None, true));
    }

    #[test]
    fn the_others_slide_when_one_is_moved() {
        let mut papers = papers();
        let last = papers.list[2].id;
        papers.put(last, 0);
        assert_eq!(nodes(&papers), [Some(903), Some(901), Some(902)]);
        assert_eq!(papers.slides.len(), 3);
        // They start where they were.
        let (first, place) = (papers.list[1].id, papers.places()[1]);
        let now = papers.now(first, (place.0, place.1));
        assert!(now.0 < place.0, "{now:?} on its way to {place:?}");
        papers.put(last, 0);
        assert_eq!(nodes(&papers)[0], Some(903));
    }

    #[test]
    fn see_through_sheets_are_on_white_paper() {
        let mut picture = image::RgbaImage::new(2, 1);
        picture.put_pixel(0, 0, image::Rgba([10, 20, 30, 255]));
        whiten(&mut picture);
        assert_eq!(picture.as_raw()[..], [30, 20, 10, 255, 255, 255, 255, 255]);
        assert!(on_paper(b"no").is_none());
    }
}
