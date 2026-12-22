//! Image placement and bounded decoding cache. Pixels use straight RGBA8 alpha.
use designer_core::{AssetId, Gradient, ImageAsset, ImageScaleMode, Rect};
use std::{collections::BTreeMap, io::Cursor, sync::Arc};
use vello::peniko::{Blob, ImageAlphaType, ImageData, ImageFormat};

/// Vello 0.12's maximum image atlas side (`vello_encoding::image_cache`).
pub const MAX_DECODED_SIDE: u32 = 8192;
/// Decoded pixel cache budget. Eviction clears successful entries before insertion.
pub const MAX_CACHE_BYTES: usize = 256 * 1024 * 1024;
/// Maximum cached entries, including failures. Entries absent from the asset map are pruned.
pub const MAX_CACHE_ENTRIES: usize = designer_core::images::MAX_ASSETS;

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

#[derive(Default)]
pub(crate) struct ImageCache {
    entries: BTreeMap<AssetId, Option<ImageData>>,
    bytes: usize,
    free: Vec<(Gradient, ImageData)>,
}

impl ImageCache {
    pub(crate) fn prune(&mut self, assets: &BTreeMap<AssetId, ImageAsset>) {
        self.entries.retain(|id, _| assets.contains_key(id));
        self.bytes = self.entries.values().flatten().map(|i| i.data.len()).sum();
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

    pub(crate) fn get(&mut self, id: &AssetId, asset: &ImageAsset) -> Option<ImageData> {
        if let Some(cached) = self.entries.get(id) {
            return cached.clone();
        }
        let decoded = decode(asset);
        let bytes = decoded.as_ref().map_or(0, |i| i.data.len());
        if self.bytes + bytes > MAX_CACHE_BYTES {
            // Retain failures so corrupt assets log only once while in this document.
            self.entries.retain(|_, image| image.is_none());
            self.bytes = 0;
        }
        if self.entries.len() >= MAX_CACHE_ENTRIES {
            return decoded;
        }
        if decoded.is_none() {
            eprintln!("Unable to decode image asset {id}; drawing placeholder");
        }
        self.bytes += bytes;
        self.entries.insert(id.clone(), decoded.clone());
        decoded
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

fn pixels(asset: &ImageAsset) -> Option<image::DynamicImage> {
    let format = match asset.format {
        designer_core::ImageFormat::Png => image::ImageFormat::Png,
        designer_core::ImageFormat::Jpeg => image::ImageFormat::Jpeg,
    };
    let mut reader = image::ImageReader::with_format(Cursor::new(&asset.data), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(designer_core::images::MAX_IMAGE_SIDE);
    limits.max_image_height = Some(designer_core::images::MAX_IMAGE_SIDE);
    limits.max_alloc = Some(MAX_CACHE_BYTES as u64 * 2);
    reader.limits(limits);
    reader.decode().ok()
}

fn decode(asset: &ImageAsset) -> Option<ImageData> {
    let mut decoded = pixels(asset)?;
    if decoded.width() > MAX_DECODED_SIDE || decoded.height() > MAX_DECODED_SIDE {
        decoded = decoded.resize(
            MAX_DECODED_SIDE,
            MAX_DECODED_SIDE,
            image::imageops::FilterType::Triangle,
        );
    }
    let rgba = decoded.into_rgba8();
    Some(ImageData {
        width: rgba.width(),
        height: rgba.height(),
        data: Blob::new(Arc::new(rgba.into_raw())),
        format: ImageFormat::Rgba8,
        alpha_type: ImageAlphaType::Alpha,
    })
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
    fn decodes_png_jpeg_and_reuses_pixels() {
        for format in [image::ImageFormat::Png, image::ImageFormat::Jpeg] {
            let mut bytes = Cursor::new(Vec::new());
            image::DynamicImage::new_rgb8(3, 2)
                .write_to(&mut bytes, format)
                .unwrap();
            let (id, asset) = designer_core::images::inspect(bytes.get_ref()).unwrap();
            let mut cache = ImageCache::default();
            let first = cache.get(&id, &asset).unwrap();
            let second = cache.get(&id, &asset).unwrap();
            assert_eq!((first.width, first.height), (3, 2));
            assert_eq!(first.data.id(), second.data.id());
        }
    }
    #[test]
    fn corrupt_data_is_cached_as_failure() {
        let id = AssetId::try_from("0".repeat(64)).unwrap();
        let asset = ImageAsset {
            format: designer_core::ImageFormat::Png,
            width: 1,
            height: 1,
            data: Arc::from(&b"broken"[..]),
        };
        let mut cache = ImageCache::default();
        assert!(cache.get(&id, &asset).is_none());
        assert!(cache.get(&id, &asset).is_none());
        assert_eq!(cache.entries.len(), 1);
    }
}
