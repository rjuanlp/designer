//! The pictures of the documents, served in blocks.
//!
//! A photo is far larger than what is seen of it. It is kept in several
//! sizes, each half of the one before, and every size is cut into blocks. The
//! canvas asks for the size that matches the zoom and draws only the blocks in
//! view, so the original is what is seen up close and a page full of photos
//! needs little more than the pixels of the screen.
//!
//! This is the only place that reads the pixels of a picture. Reading them
//! takes long, so it is done in other threads: meanwhile the canvas shows
//! the closest size there is, and [`PictureStore::arrivals`] tells when there is
//! something better. Sizes that are not used go away when they take too much
//! memory, and all those of a picture when no document has it.
use std::{
    collections::HashMap,
    sync::{
        Arc, LazyLock, Mutex, MutexGuard, PoisonError, Weak,
        atomic::{AtomicU64, Ordering},
    },
};

use designer_core::{AssetId, ImageAsset};
use image::RgbaImage;
use vello::peniko::{Blob, ImageAlphaType, ImageData, ImageFormat};

/// Pixels of a block on each side, with its margin.
pub(crate) const BLOCK: u32 = 512;
/// Pixels a block shares with those beside it, so that they join smoothly.
const MARGIN: u32 = 4;
/// The smallest size is not longer than this.
const SMALLEST: u32 = 32;
/// Memory for sizes that are not being drawn.
const BUDGET: usize = 256 * 1024 * 1024;
/// Scenes after which a size counts as not being drawn.
const RECENT: u64 = 16;
/// Pictures read at once. Each needs its whole picture in memory for a while.
const READERS: usize = 2;

/// One of the sizes of a picture.
pub(crate) struct Level {
    /// Size of the whole picture at this level.
    size: (u32, u32),
    /// Pixels between a block and the next.
    step: u32,
    blocks: Vec<ImageData>,
}

/// A piece of a level.
pub(crate) struct Block<'a> {
    pub image: &'a ImageData,
    /// Where the pixels of the image start.
    pub origin: (u32, u32),
    /// What it is drawn for: left, top, right and bottom.
    pub area: [u32; 4],
}

fn step(size: (u32, u32)) -> u32 {
    if size.0.max(size.1) <= BLOCK {
        BLOCK
    } else {
        BLOCK - 2 * MARGIN
    }
}

/// Columns and rows of blocks of a size.
pub(crate) fn grid(size: (u32, u32)) -> (u32, u32) {
    let step = step(size);
    (size.0.div_ceil(step), size.1.div_ceil(step))
}

/// Pixels between a block of a size and the next.
pub(crate) fn spacing(size: (u32, u32)) -> u32 {
    step(size)
}

/// The size of a picture at a level.
pub(crate) fn level_size(size: (u32, u32), level: usize) -> (u32, u32) {
    (0..level).fold(size, |(width, height), _| {
        (width.div_ceil(2), height.div_ceil(2))
    })
}

/// The smallest level of a picture.
pub(crate) fn last_level(size: (u32, u32)) -> usize {
    let mut level = 0;
    let mut side = size.0.max(size.1);
    while side > SMALLEST {
        side = side.div_ceil(2);
        level += 1;
    }
    level
}

/// Where a block starts and ends with its margin.
fn with_margin(start: u32, step: u32, length: u32) -> (u32, u32) {
    if step == BLOCK {
        return (0, length);
    }
    (
        start.saturating_sub(MARGIN),
        (start + step + MARGIN).min(length),
    )
}

impl Level {
    fn cut(picture: &RgbaImage) -> Self {
        let size = picture.dimensions();
        let step = step(size);
        let (columns, rows) = grid(size);
        let row_bytes = size.0 as usize * 4;
        let pixels = picture.as_raw();
        let mut blocks = Vec::with_capacity((columns * rows) as usize);
        for row in 0..rows {
            let (top, bottom) = with_margin(row * step, step, size.1);
            for column in 0..columns {
                let (left, right) = with_margin(column * step, step, size.0);
                let (from, to) = (left as usize * 4, right as usize * 4);
                let mut data = Vec::with_capacity((to - from) * (bottom - top) as usize);
                for y in top..bottom {
                    let line = y as usize * row_bytes;
                    data.extend_from_slice(&pixels[line + from..line + to]);
                }
                blocks.push(ImageData {
                    width: right - left,
                    height: bottom - top,
                    data: Blob::new(Arc::new(data)),
                    format: ImageFormat::Rgba8,
                    alpha_type: ImageAlphaType::Alpha,
                });
            }
        }
        Self { size, step, blocks }
    }

    pub(crate) fn size(&self) -> (u32, u32) {
        self.size
    }

    pub(crate) fn block(&self, column: u32, row: u32) -> Option<Block<'_>> {
        let (columns, rows) = grid(self.size);
        if column >= columns || row >= rows {
            return None;
        }
        let (x, y) = (column * self.step, row * self.step);
        Some(Block {
            image: self.blocks.get((row * columns + column) as usize)?,
            origin: (
                with_margin(x, self.step, self.size.0).0,
                with_margin(y, self.step, self.size.1).0,
            ),
            area: [
                x,
                y,
                (x + self.step).min(self.size.0),
                (y + self.step).min(self.size.1),
            ],
        })
    }

    fn bytes(&self) -> usize {
        self.blocks.iter().map(|block| block.data.len()).sum()
    }
}

/// The same picture with half the pixels on each side.
fn half(picture: &RgbaImage) -> RgbaImage {
    let (width, height) = picture.dimensions();
    let (new_width, new_height) = (width.div_ceil(2), height.div_ceil(2));
    let row_bytes = width as usize * 4;
    let source = picture.as_raw();
    let mut result = Vec::with_capacity((new_width * new_height) as usize * 4);
    for y in 0..new_height {
        let line = |y: u32| {
            let start = y.min(height - 1) as usize * row_bytes;
            &source[start..start + row_bytes]
        };
        let (above, below) = (line(2 * y), line(2 * y + 1));
        for x in 0..new_width {
            let left = 2 * x as usize * 4;
            let right = (2 * x + 1).min(width - 1) as usize * 4;
            let four = [
                &above[left..left + 4],
                &above[right..right + 4],
                &below[left..left + 4],
                &below[right..right + 4],
            ];
            let alpha: u32 = four.iter().map(|pixel| u32::from(pixel[3])).sum();
            let channel = |index: usize| -> u8 {
                if alpha == 4 * 255 {
                    let sum: u32 = four.iter().map(|pixel| u32::from(pixel[index])).sum();
                    return ((sum + 2) / 4) as u8;
                }
                if alpha == 0 {
                    return 0;
                }
                // What does not show must not tint what does.
                let sum: u32 = four
                    .iter()
                    .map(|pixel| u32::from(pixel[index]) * u32::from(pixel[3]))
                    .sum();
                ((sum + alpha / 2) / alpha) as u8
            };
            result.extend([channel(0), channel(1), channel(2), ((alpha + 2) / 4) as u8]);
        }
    }
    RgbaImage::from_raw(new_width, new_height, result).unwrap_or_default()
}

/// Read a picture and cut the levels that are missing. `None` when its
/// data is damaged.
fn read(asset: &ImageAsset, missing: &[usize]) -> Option<Vec<(usize, Arc<Level>)>> {
    // A damaged file must not stop the application, whatever its reader does.
    let picture = std::panic::catch_unwind(|| crate::images::pixels(asset)).ok()??;
    let mut picture = picture.into_rgba8();
    if picture.width() == 0 || picture.height() == 0 {
        return None;
    }
    let last = missing.iter().max().copied().unwrap_or(0);
    let mut levels = Vec::with_capacity(missing.len());
    for level in 0..=last {
        if level > 0 {
            picture = half(&picture);
        }
        if missing.contains(&level) {
            levels.push((level, Arc::new(Level::cut(&picture))));
        }
    }
    Some(levels)
}

struct Kept {
    level: Arc<Level>,
    /// The last scene that drew it.
    used: u64,
}

#[derive(Default)]
struct Picture {
    /// Alive while some document has the picture.
    source: Option<Weak<[u8]>>,
    /// Its format and size.
    about: Option<(designer_core::ImageFormat, u32, u32)>,
    levels: Vec<Option<Kept>>,
    /// The level that was asked for and is not here, and when.
    wanted: Option<(usize, u64)>,
    reading: bool,
    damaged: bool,
}

impl Picture {
    /// The level closest to one: first the smaller ones, which are the ones
    /// that are always at hand, and otherwise a larger one.
    fn closest(&mut self, level: usize, scene: u64) -> Option<(usize, Arc<Level>)> {
        let here = |at: &usize| self.levels.get(*at).is_some_and(Option::is_some);
        let at = (level..self.levels.len())
            .find(here)
            .or_else(|| (0..level.min(self.levels.len())).rev().find(here))?;
        let kept = self.levels[at].as_mut()?;
        kept.used = scene;
        Some((at, kept.level.clone()))
    }

    /// The levels to read for one: with it, the next larger, for zooming in,
    /// and all the smaller ones.
    fn missing(&self, level: usize, last: usize) -> Vec<usize> {
        (level.saturating_sub(1)..=last)
            .filter(|at| !self.levels.get(*at).is_some_and(Option::is_some))
            .collect()
    }
}

#[derive(Default)]
struct Shelves {
    pictures: HashMap<AssetId, Picture>,
    /// Scenes drawn, to know what is in use.
    scene: u64,
    /// Memory of all the levels.
    bytes: usize,
    readers: usize,
}

impl Shelves {
    fn put(&mut self, id: &AssetId, read: Option<Vec<(usize, Arc<Level>)>>) {
        let scene = self.scene;
        let Some(picture) = self.pictures.get_mut(id) else {
            return;
        };
        let wanted = picture.wanted.map_or(0, |(level, _)| level);
        picture.reading = false;
        let Some(levels) = read else {
            picture.damaged = true;
            picture.wanted = None;
            eprintln!("Unable to decode image asset {id}; drawing placeholder");
            return;
        };
        for (at, level) in levels {
            if picture.levels.len() <= at {
                picture.levels.resize_with(at + 1, || None);
            }
            // The one there is may be on the graphics card already.
            if picture.levels[at].is_none() {
                self.bytes += level.bytes();
                // Those larger than needed are the first to go.
                let used = if at < wanted { 0 } else { scene };
                picture.levels[at] = Some(Kept { level, used });
            }
        }
        if let Some((level, _)) = picture.wanted
            && picture.levels.get(level).is_some_and(Option::is_some)
        {
            picture.wanted = None;
        }
        self.make_room(BUDGET);
    }

    /// Forget the levels that were not drawn lately, the oldest first, while
    /// all of them take more than this.
    fn make_room(&mut self, budget: usize) {
        if self.bytes <= budget {
            return;
        }
        let mut idle = Vec::new();
        for (id, picture) in &self.pictures {
            for (at, kept) in picture.levels.iter().enumerate() {
                let Some(kept) = kept else { continue };
                if kept.used + RECENT < self.scene {
                    // The smallest are always worth keeping.
                    let small = kept.level.blocks.len() == 1;
                    idle.push((small, kept.used, at, id.clone()));
                }
            }
        }
        idle.sort_by_key(|level| (level.0, level.1, level.2));
        for (_, _, at, id) in idle {
            if self.bytes <= budget {
                break;
            }
            let picture = self.pictures.get_mut(&id);
            if let Some(kept) = picture.and_then(|picture| picture.levels[at].take()) {
                self.bytes -= kept.level.bytes();
            }
        }
    }

    /// The next picture to read: the last one asked for.
    fn next(&mut self) -> Option<(AssetId, ImageAsset, Vec<usize>)> {
        loop {
            let (id, level) = self
                .pictures
                .iter()
                .filter(|(_, picture)| !picture.reading)
                .filter_map(|(id, picture)| Some((id, picture.wanted?)))
                .max_by_key(|(_, (_, scene))| *scene)
                .map(|(id, (level, _))| (id.clone(), level))?;
            let picture = self.pictures.get_mut(&id)?;
            let data = picture.source.as_ref().and_then(Weak::upgrade);
            let Some((data, (format, width, height))) = data.zip(picture.about) else {
                // Its document was closed meanwhile.
                self.pictures.remove(&id);
                continue;
            };
            picture.reading = true;
            let missing = picture.missing(level, last_level((width, height)));
            let asset = ImageAsset {
                format,
                width,
                height,
                data,
            };
            return Some((id, asset, missing));
        }
    }
}

/// What there is of a picture.
pub(crate) enum Found {
    /// A level, and which one. It may not be the one asked for.
    Level(usize, Arc<Level>),
    /// Nothing yet.
    Reading,
    /// Its data cannot be read.
    Damaged,
}

/// The pictures of every document that is open.
#[derive(Default)]
pub(crate) struct PictureStore {
    shelves: Mutex<Shelves>,
    arrivals: AtomicU64,
}

impl PictureStore {
    /// The one all the windows share. A picture is known by its contents, so
    /// two documents with the same one keep it once.
    pub(crate) fn shared() -> Arc<Self> {
        static STORE: LazyLock<Arc<PictureStore>> = LazyLock::new(Arc::default);
        STORE.clone()
    }

    fn lock(&self) -> MutexGuard<'_, Shelves> {
        self.shelves.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes each time that a picture was read.
    pub(crate) fn arrivals(&self) -> u64 {
        self.arrivals.load(Ordering::Acquire)
    }

    /// Another scene is going to be made. Forgets the pictures that no
    /// document has.
    pub(crate) fn start_scene(&self) {
        let mut shelves = self.lock();
        shelves.scene += 1;
        let gone = |picture: &Picture| {
            let source = picture.source.as_ref();
            source.is_none_or(|source| source.strong_count() == 0)
        };
        if shelves.pictures.values().any(gone) {
            shelves.pictures.retain(|_, picture| !gone(picture));
            let kept = shelves.pictures.values();
            let levels = kept.flat_map(|picture| picture.levels.iter().flatten());
            shelves.bytes = levels.map(|kept| kept.level.bytes()).sum();
        }
        shelves.make_room(BUDGET);
    }

    /// A level of a picture. With `wait` it is read here; otherwise it is read
    /// in another thread and this gives the closest there is.
    pub(crate) fn find(
        self: &Arc<Self>,
        id: &AssetId,
        asset: &ImageAsset,
        level: usize,
        wait: bool,
    ) -> (Found, bool) {
        let mut shelves = self.lock();
        let scene = shelves.scene;
        let picture = shelves.pictures.entry(id.clone()).or_default();
        if picture
            .source
            .as_ref()
            .is_none_or(|source| source.strong_count() == 0)
        {
            picture.source = Some(Arc::downgrade(&asset.data));
            picture.about = Some((asset.format, asset.width, asset.height));
        }
        if picture.damaged {
            return (Found::Damaged, true);
        }
        let closest = picture.closest(level, scene);
        if let Some((at, found)) = closest.as_ref().filter(|(at, _)| *at == level) {
            return (Found::Level(*at, found.clone()), true);
        }
        if !wait {
            picture.wanted = Some((level, scene));
            if !picture.reading && shelves.readers < READERS {
                shelves.readers += 1;
                drop(shelves);
                self.start_reader();
            }
            return match closest {
                Some((at, found)) => (Found::Level(at, found), false),
                None => (Found::Reading, false),
            };
        }
        let missing = picture.missing(level, last_level((asset.width, asset.height)));
        picture.wanted = Some((level, scene));
        drop(shelves);
        let read = read(asset, &missing);
        let mut shelves = self.lock();
        shelves.put(id, read);
        let found = shelves
            .pictures
            .get_mut(id)
            .and_then(|picture| picture.closest(level, scene));
        match found {
            Some((at, found)) => (Found::Level(at, found), true),
            None => (Found::Damaged, true),
        }
    }

    fn start_reader(self: &Arc<Self>) {
        let store = self.clone();
        let started = std::thread::Builder::new()
            .name("pictures".into())
            .spawn(move || store.read_wanted());
        if started.is_err() {
            // The next scene tries again.
            self.lock().readers -= 1;
            self.arrivals.fetch_add(1, Ordering::Release);
        }
    }

    /// Read pictures until none is wanted.
    fn read_wanted(&self) {
        loop {
            let next = {
                let mut shelves = self.lock();
                let next = shelves.next();
                if next.is_none() {
                    shelves.readers -= 1;
                }
                next
            };
            let Some((id, asset, missing)) = next else {
                return;
            };
            let read = read(&asset, &missing);
            self.lock().put(&id, read);
            self.arrivals.fetch_add(1, Ordering::Release);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn asset(picture: RgbaImage) -> (AssetId, ImageAsset) {
        let mut bytes = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(picture)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        designer_core::images::inspect(bytes.get_ref()).unwrap()
    }

    fn numbered(width: u32, height: u32) -> RgbaImage {
        RgbaImage::from_fn(width, height, |x, y| {
            image::Rgba([x as u8, y as u8, (x / 256 * 16 + y / 256) as u8, 255])
        })
    }

    fn found(result: (Found, bool)) -> (usize, Arc<Level>, bool) {
        match result {
            (Found::Level(at, level), right) => (at, level, right),
            _ => panic!("no level"),
        }
    }

    #[test]
    fn the_blocks_hold_every_pixel_of_the_original() {
        for (width, height) in [(30, 20), (512, 512), (513, 40), (1300, 1010)] {
            let picture = numbered(width, height);
            let level = Level::cut(&picture);
            let (columns, rows) = grid(level.size());
            let mut covered = 0;
            for (column, row) in (0..rows).flat_map(|y| (0..columns).map(move |x| (x, y))) {
                let block = level.block(column, row).unwrap();
                let [left, top, right, bottom] = block.area;
                assert!(block.image.width <= BLOCK && block.image.height <= BLOCK);
                covered += u64::from(right - left) * u64::from(bottom - top);
                for (x, y) in [(left, top), (right - 1, bottom - 1)] {
                    let (inner_x, inner_y) = (x - block.origin.0, y - block.origin.1);
                    let at = ((inner_y * block.image.width + inner_x) * 4) as usize;
                    let pixel = &block.image.data.data()[at..at + 4];
                    assert_eq!(pixel, picture.get_pixel(x, y).0);
                }
            }
            assert_eq!(covered, u64::from(width) * u64::from(height));
            assert!(level.block(columns, 0).is_none());
        }
    }

    #[test]
    fn half_a_picture_does_not_mix_in_what_does_not_show() {
        let mut picture = RgbaImage::from_pixel(3, 2, image::Rgba([200, 100, 50, 255]));
        picture.put_pixel(0, 0, image::Rgba([0, 255, 0, 0]));
        let small = half(&picture);
        assert_eq!(small.dimensions(), (2, 1));
        assert_eq!(small.get_pixel(0, 0).0, [200, 100, 50, 191]);
        assert_eq!(small.get_pixel(1, 0).0, [200, 100, 50, 255]);
        assert_eq!(level_size((3, 2), 1), (2, 1));
        assert_eq!(last_level((32, 8)), 0);
        assert_eq!(last_level((6000, 4000)), 8);
    }

    #[test]
    fn it_gives_the_closest_size_until_the_right_one_arrives() {
        let store = Arc::new(PictureStore::default());
        let (id, asset) = asset(numbered(1200, 900));
        store.start_scene();
        let (at, small, right) = found(store.find(&id, &asset, 3, true));
        assert!(right && at == 3 && small.size() == (150, 113));
        // Another thread reads the original.
        let before = store.arrivals();
        let (at, _, right) = found(store.find(&id, &asset, 0, false));
        // The next larger one was read with it.
        assert!(!right && at == 2);
        let started = std::time::Instant::now();
        while store.arrivals() == before {
            assert!(started.elapsed().as_secs() < 30);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let (at, original, right) = found(store.find(&id, &asset, 0, false));
        assert!(right && at == 0 && original.size() == (1200, 900));
        // The sizes that were there are the same ones.
        assert!(Arc::ptr_eq(
            &small,
            &found(store.find(&id, &asset, 3, false)).1
        ));
        // Without a document nothing is kept.
        drop(asset);
        store.start_scene();
        assert!(store.lock().pictures.is_empty());
    }

    #[test]
    fn what_is_not_drawn_makes_room_and_the_smallest_stay() {
        let store = Arc::new(PictureStore::default());
        let pictures: Vec<_> = [(1200, 900), (1100, 900)]
            .map(|(width, height)| asset(numbered(width, height)))
            .into();
        for (id, asset) in &pictures {
            store.start_scene();
            found(store.find(id, asset, 0, true));
        }
        let level_bytes = |store: &PictureStore| {
            let shelves = store.lock();
            let levels = (shelves.pictures.values()).flat_map(|p| p.levels.iter().flatten());
            (
                levels.map(|kept| kept.level.bytes()).sum::<usize>(),
                shelves.bytes,
            )
        };
        let (counted, noted) = level_bytes(&store);
        assert!(counted > 0 && counted == noted);
        for _ in 0..=RECENT + 1 {
            store.start_scene();
            found(store.find(&pictures[1].0, &pictures[1].1, 0, true));
        }
        store.lock().make_room(0);
        let (counted, noted) = level_bytes(&store);
        assert_eq!(counted, noted);
        let shelves = store.lock();
        let here =
            |index: usize, at: usize| shelves.pictures[&pictures[index].0].levels[at].is_some();
        assert!(!here(0, 0), "the original that is not drawn stays");
        assert!(here(1, 0), "the one being drawn went away");
    }

    #[test]
    fn a_damaged_picture_is_read_once() {
        let store = Arc::new(PictureStore::default());
        let (id, mut asset) = asset(numbered(20, 20));
        asset.data = Arc::from(&b"broken"[..]);
        store.start_scene();
        for wait in [true, false] {
            let (found, right) = store.find(&id, &asset, 0, wait);
            assert!(right && matches!(found, Found::Damaged));
        }
    }
}
