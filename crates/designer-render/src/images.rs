//! Where the pictures of a page go, and which of their blocks are drawn.
use designer_core::{AssetId, Gradient, ImageAsset, ImageScaleMode, Rect};
use std::{io::Cursor, ops::Range, sync::Arc};
use vello::{
    Scene, kurbo,
    kurbo::Affine,
    peniko::{Blob, Color, Fill, ImageAlphaType, ImageBrush, ImageData, ImageFormat},
};

use crate::{
    document::{DrawItem, Shape, ViewTransform},
    pictures::{Found, PictureStore, grid, last_level, level_size, spacing},
};

/// Memory that reading one picture may take.
const MAX_READ_BYTES: u64 = 512 * 1024 * 1024;
/// Blocks drawn in a scene, at most: half of what Vello holds, as those of the
/// last frames stay for a while. A screen of 4K takes them.
const MAX_BLOCKS: u32 = 128;

/// Side in pixels of the picture a free gradient is painted with. The colors
/// change slowly, so it is stretched over the layer without visible steps.
pub const FREE_GRADIENT_SIDE: u32 = 96;
/// Free gradients kept between frames.
const MAX_FREE_GRADIENTS: usize = 64;

/// Center an image in bounds using cover, contain, or stretch.
pub fn placement(bounds: Rect, width: u32, height: u32, mode: ImageScaleMode) -> Rect {
    if mode == ImageScaleMode::Stretch || width == 0 || height == 0 {
        return bounds;
    }
    let sx = bounds.width / f64::from(width);
    let sy = bounds.height / f64::from(height);
    let scale = if mode == ImageScaleMode::Fill {
        sx.max(sy)
    } else {
        sx.min(sy)
    };
    let width = f64::from(width) * scale;
    let height = f64::from(height) * scale;
    Rect::new(
        bounds.x + (bounds.width - width) / 2.0,
        bounds.y + (bounds.height - height) / 2.0,
        width,
        height,
    )
}

/// How a context draws pictures.
pub(crate) struct ImageCache {
    free: Vec<(Gradient, ImageData)>,
    store: Arc<PictureStore>,
    /// Read what is missing before going on.
    wait: bool,
    /// Levels added to the best ones so that every block fits.
    coarser: usize,
    /// Something was drawn without all of its pixels.
    incomplete: bool,
    /// The arrivals of the store when the frame was started.
    arrivals: u64,
}

impl Default for ImageCache {
    fn default() -> Self {
        Self {
            free: Vec::new(),
            store: PictureStore::shared(),
            wait: true,
            coarser: 0,
            incomplete: false,
            arrivals: 0,
        }
    }
}

/// A picture on the target.
struct Placed {
    /// Its size in its own pixels.
    size: (u32, u32),
    /// The whole picture, in target pixels, before it turns.
    area: kurbo::Rect,
    /// The part in view.
    seen: kurbo::Rect,
    /// Turns it in target pixels.
    spin: Affine,
}

impl Placed {
    /// `None` when nothing of it is in view.
    fn new(
        item: &DrawItem,
        asset: &ImageAsset,
        mode: ImageScaleMode,
        view: ViewTransform,
        target: (u32, u32),
    ) -> Option<Self> {
        let on_target = |rect: Rect| {
            let (left, top) = view.to_screen(rect.x, rect.y);
            let (right, bottom) = view.to_screen(rect.x + rect.width, rect.y + rect.height);
            kurbo::Rect::new(left, top, right, bottom)
        };
        let size = (asset.width, asset.height);
        let area = on_target(placement(item.bounds, size.0, size.1, mode));
        let straight = item.turn.undo();
        let whole = {
            let (left, top) = view.to_page(0.0, 0.0);
            let (right, bottom) = view.to_page(f64::from(target.0), f64::from(target.1));
            Rect::new(left, top, right - left, bottom - top)
        };
        let spin = if item.turn.is_none() {
            Affine::IDENTITY
        } else {
            view.affine() * crate::document::affine(item.turn) * view.affine().inverse()
        };
        let seen = item
            .clips
            .iter()
            .fold(area.intersect(on_target(item.bounds)), |seen, clip| {
                let turn = straight.after(&clip.turn);
                seen.intersect(on_target(turn.around(clip.bounds)))
            })
            .intersect(on_target(straight.around(whole)));
        let shows = size.0 > 0
            && size.1 > 0
            && seen.width() > 0.0
            && seen.height() > 0.0
            && area.is_finite();
        shows.then_some(Self {
            size,
            area,
            seen,
            spin,
        })
    }

    /// The smallest level with a pixel for each one of the target.
    fn level(&self, coarser: usize) -> usize {
        let across = f64::from(self.size.0) / self.area.width();
        let down = f64::from(self.size.1) / self.area.height();
        let level = across.min(down).max(1.0).log2().floor() as usize;
        (level + coarser).min(last_level(self.size))
    }

    /// Target pixels for each pixel of a level.
    fn pixel(&self, level: usize) -> (f64, f64) {
        let side = (level as f64).exp2();
        (
            self.area.width() * side / f64::from(self.size.0),
            self.area.height() * side / f64::from(self.size.1),
        )
    }

    /// The columns and rows of blocks in view.
    fn blocks(&self, level: usize) -> (Range<u32>, Range<u32>) {
        let size = level_size(self.size, level);
        let (columns, rows) = grid(size);
        let step = f64::from(spacing(size));
        let (across, down) = self.pixel(level);
        let range = |from: f64, to: f64, side: f64, count: u32| {
            // One pixel more, as the blocks are moved to whole pixels.
            let first = ((from - 1.0) / side).floor().max(0.0) as u32;
            let end = ((to + 1.0) / side).ceil().max(0.0) as u32;
            first.min(count - 1)..end.clamp(1, count)
        };
        let (area, seen) = (self.area, self.seen);
        (
            range(seen.x0 - area.x0, seen.x1 - area.x0, step * across, columns),
            range(seen.y0 - area.y0, seen.y1 - area.y0, step * down, rows),
        )
    }

    fn count(&self, level: usize) -> u32 {
        let (columns, rows) = self.blocks(level);
        (columns.len() * rows.len()) as u32
    }
}

type Assets = std::collections::BTreeMap<AssetId, ImageAsset>;

impl ImageCache {
    pub(crate) fn read_in_background(&mut self) {
        self.wait = false;
    }

    /// Whether something was drawn that will look better later.
    pub(crate) fn is_incomplete(&self) -> bool {
        self.incomplete
    }

    /// Whether it would look better now.
    pub(crate) fn has_news(&self) -> bool {
        self.incomplete && self.store.arrivals() != self.arrivals
    }

    pub(crate) fn start_frame(&mut self) {
        let arrivals = self.store.arrivals();
        if arrivals != self.arrivals {
            self.arrivals = arrivals;
            self.incomplete = false;
        }
    }

    /// Whether what `draw` paints waits for pictures, and what it gives.
    pub(crate) fn watch<T>(
        context: &mut crate::RenderContext,
        draw: impl FnOnce(&mut crate::RenderContext) -> T,
    ) -> (T, Option<u64>) {
        let before = std::mem::take(&mut context.images.incomplete);
        let result = draw(context);
        let images = &mut context.images;
        let waits = images.incomplete.then_some(images.arrivals);
        images.incomplete |= before;
        (result, waits)
    }

    /// Whether something made while it waited is still the best there can be.
    pub(crate) fn still_best(&mut self, waits: Option<u64>) -> bool {
        self.incomplete |= waits.is_some();
        waits.is_none_or(|arrivals| arrivals == self.arrivals)
    }

    /// Choose the levels for the pictures of a scene.
    pub(crate) fn start_scene(
        &mut self,
        items: &[DrawItem],
        view: ViewTransform,
        target: (u32, u32),
        assets: &Assets,
    ) {
        self.store.start_scene();
        let placed: Vec<Placed> = items
            .iter()
            .filter_map(|item| {
                let Shape::Image {
                    asset, scale_mode, ..
                } = &item.shape
                else {
                    return None;
                };
                Placed::new(item, assets.get(asset)?, *scale_mode, view, target)
            })
            .collect();
        self.coarser = (0..8)
            .find(|coarser| {
                let blocks = placed
                    .iter()
                    .map(|picture| picture.count(picture.level(*coarser)));
                blocks.sum::<u32>() <= MAX_BLOCKS
            })
            .unwrap_or(8);
    }

    /// Draw a picture, which has to be limited to its item. Returns false when
    /// it is damaged.
    pub(crate) fn draw(
        &mut self,
        scene: &mut Scene,
        item: &DrawItem,
        view: ViewTransform,
        target: (u32, u32),
        assets: &Assets,
    ) -> bool {
        let Shape::Image {
            asset: id,
            scale_mode,
            ..
        } = &item.shape
        else {
            return true;
        };
        let Some(asset) = assets.get(id) else {
            return false;
        };
        let Some(placed) = Placed::new(item, asset, *scale_mode, view, target) else {
            return true;
        };
        let level = placed.level(self.coarser);
        let (found, right) = self.store.find(id, asset, level, self.wait);
        self.incomplete |= !right;
        let (at, level) = match found {
            Found::Damaged => return false,
            Found::Reading => {
                let waiting = Color::from_rgba8(128, 128, 128, 48);
                let fill = Fill::NonZero;
                scene.fill(fill, placed.spin, waiting, None, &placed.seen);
                return true;
            }
            Found::Level(at, level) => (at, level),
        };
        let area = placed.area;
        let (across, down) = placed.pixel(at);
        // Between two blocks there is a whole pixel, or what is behind would
        // show through their soft edges.
        let edge = |start: f64, at: u32, length: u32, side: f64, end: f64| {
            if at == 0 {
                start
            } else if at == length {
                end
            } else {
                (start + f64::from(at) * side).round()
            }
        };
        let (width, height) = level.size();
        let (columns, rows) = placed.blocks(at);
        for (column, row) in rows.flat_map(|row| columns.clone().map(move |at| (at, row))) {
            let Some(block) = level.block(column, row) else {
                continue;
            };
            let [left, top, right, bottom] = block.area;
            let mut shown = kurbo::Rect::new(
                edge(area.x0, left, width, across, area.x1),
                edge(area.y0, top, height, down, area.y1),
                edge(area.x0, right, width, across, area.x1),
                edge(area.y0, bottom, height, down, area.y1),
            );
            if placed.spin != Affine::IDENTITY {
                // There are no whole pixels between turned blocks: the next
                // ones go over the soft edges of this one.
                shown.x1 = (shown.x1 + 1.0).min(area.x1);
                shown.y1 = (shown.y1 + 1.0).min(area.y1);
            }
            if shown.width() <= 0.0 || shown.height() <= 0.0 {
                continue;
            }
            let place = Affine::translate((
                area.x0 + f64::from(block.origin.0) * across,
                area.y0 + f64::from(block.origin.1) * down,
            )) * Affine::scale_non_uniform(across, down);
            scene.fill(
                Fill::NonZero,
                placed.spin,
                &ImageBrush::new(block.image.clone()),
                Some(place),
                &shown,
            );
        }
        true
    }

    /// The picture of a free gradient, the same one until its colors change.
    pub(crate) fn free_gradient(&mut self, gradient: &Gradient) -> ImageData {
        if let Some((_, image)) = self.free.iter().find(|(known, _)| known == gradient) {
            return image.clone();
        }
        let side = FREE_GRADIENT_SIDE;
        let place = |pixel: u32| (f64::from(pixel) + 0.5) / f64::from(side);
        let mut pixels = Vec::with_capacity((side * side * 4) as usize);
        for y in 0..side {
            for x in 0..side {
                let color = gradient.free_color(place(x), place(y));
                pixels.extend([color.r, color.g, color.b, color.a]);
            }
        }
        let image = ImageData {
            width: side,
            height: side,
            data: Blob::new(Arc::new(pixels)),
            format: ImageFormat::Rgba8,
            alpha_type: ImageAlphaType::Alpha,
        };
        if self.free.len() >= MAX_FREE_GRADIENTS {
            self.free.remove(0);
        }
        self.free.push((gradient.clone(), image.clone()));
        image
    }
}

/// Pixels of a small copy of an image, for miniatures: width, height and
/// straight RGBA8. Neither side is longer than `side`.
pub fn small_copy(asset: &ImageAsset, side: u32) -> Option<(u32, u32, Vec<u8>)> {
    let mut decoded = pixels(asset)?;
    if decoded.width() > side || decoded.height() > side {
        decoded = decoded.thumbnail(side, side);
    }
    let rgba = decoded.into_rgba8();
    Some((rgba.width(), rgba.height(), rgba.into_raw()))
}

pub(crate) fn pixels(asset: &ImageAsset) -> Option<image::DynamicImage> {
    let format = match asset.format {
        designer_core::ImageFormat::Png => image::ImageFormat::Png,
        designer_core::ImageFormat::Jpeg => image::ImageFormat::Jpeg,
    };
    let mut reader = image::ImageReader::with_format(Cursor::new(&asset.data), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(designer_core::images::MAX_IMAGE_SIDE);
    limits.max_image_height = Some(designer_core::images::MAX_IMAGE_SIDE);
    limits.max_alloc = Some(MAX_READ_BYTES);
    reader.limits(limits);
    reader.decode().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_free_gradient_keeps_its_picture_until_it_changes() {
        use designer_core::{Color, GradientKind};
        let mut cache = ImageCache::default();
        let (red, blue) = (Color::rgb(255, 0, 0), Color::rgb(0, 0, 255));
        let mut gradient = Gradient::between(GradientKind::Free, 0.0, red, blue);
        let first = cache.free_gradient(&gradient);
        assert_eq!(first.data.id(), cache.free_gradient(&gradient).data.id());
        assert!(first.data.data()[0] > 250);
        gradient.stops[0].x = 1.0;
        assert_ne!(first.data.id(), cache.free_gradient(&gradient).data.id());
    }
    #[test]
    fn a_small_copy_keeps_the_proportions() {
        let picture = |width, height| {
            let mut bytes = Cursor::new(Vec::new());
            image::DynamicImage::new_rgb8(width, height)
                .write_to(&mut bytes, image::ImageFormat::Png)
                .unwrap();
            designer_core::images::inspect(bytes.get_ref()).unwrap().1
        };
        let (width, height, pixels) = small_copy(&picture(200, 100), 40).unwrap();
        assert_eq!((width, height, pixels.len()), (40, 20, 40 * 20 * 4));
        // One that is already small stays as it is.
        let (width, height, _) = small_copy(&picture(8, 6), 40).unwrap();
        assert_eq!((width, height), (8, 6));
        let mut damaged = picture(8, 6);
        damaged.data = damaged.data[..40].into();
        assert!(small_copy(&damaged, 40).is_none());
    }
    #[test]
    fn wide_and_tall_placement() {
        let b = Rect::new(10.0, 20.0, 100.0, 100.0);
        for (w, h, cover, contain) in [
            (
                200,
                100,
                Rect::new(-40.0, 20.0, 200.0, 100.0),
                Rect::new(10.0, 45.0, 100.0, 50.0),
            ),
            (
                100,
                200,
                Rect::new(10.0, -30.0, 100.0, 200.0),
                Rect::new(35.0, 20.0, 50.0, 100.0),
            ),
        ] {
            assert_eq!(placement(b, w, h, ImageScaleMode::Fill), cover);
            assert_eq!(placement(b, w, h, ImageScaleMode::Fit), contain);
            assert_eq!(placement(b, w, h, ImageScaleMode::Stretch), b);
        }
    }
    #[test]
    fn each_zoom_takes_the_blocks_it_needs() {
        let placed = |scale: f64| Placed {
            size: (6000, 4000),
            spin: Affine::IDENTITY,
            area: kurbo::Rect::new(0.0, 0.0, 6000.0 * scale, 4000.0 * scale),
            seen: kurbo::Rect::new(0.0, 0.0, 6000.0 * scale, 4000.0 * scale)
                .intersect(kurbo::Rect::new(0.0, 0.0, 1200.0, 800.0)),
        };
        // Never fewer pixels than the target has.
        for (scale, level) in [(4.0, 0), (1.0, 0), (0.6, 0), (0.5, 1), (0.2, 2), (0.001, 8)] {
            assert_eq!(placed(scale).level(0), level, "{scale}");
        }
        assert_eq!(placed(1.0).level(3), 3);
        assert_eq!(placed(1.0).blocks(0), (0..3, 0..2));
        assert_eq!(placed(8.0).blocks(0), (0..1, 0..1));
        assert_eq!(placed(0.2).count(2), 6);
        let mut corner = placed(1.0);
        corner.seen = kurbo::Rect::new(5990.0, 3990.0, 6000.0, 4000.0);
        assert_eq!(corner.blocks(0), (11..12, 7..8));
    }
}
