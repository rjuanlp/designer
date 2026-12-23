//! Miniatures of documents, drawn with the interface's own shapes from the
//! first page, so opening the list never waits for the canvas.

use std::sync::Arc;

use super::*;
use designer_core::{
    AssetId, ImageAsset, ImageScaleMode, LineHeight, PathSegment, TextAlign, Turn,
};
use designer_render::document::{DrawItem, ShadowPlace, Shape, content_bounds, display_list};
use designer_ui::{ContentMask, Corners, PathBuilder, RenderImage, TextRun, point, size};

/// Shapes drawn at most; the smallest ones are left out first.
const MAX_ITEMS: usize = 700;
/// Text smaller than this, in pixels, is drawn as a line.
const MIN_TEXT: f32 = 3.5;

/// Longest side of the pictures of a miniature, in pixels.
const PICTURE_SIDE: u32 = 640;
/// Pixels decoded at most for one miniature; later pictures are left out. A
/// small file can hold enormous ones, and recent documents are read at start.
const MAX_DECODED: u64 = 256 * 1024 * 1024;

/// Pictures ready to be painted.
pub(super) type Pictures = HashMap<AssetId, Arc<RenderImage>>;

/// What a miniature draws.
#[derive(Clone)]
pub(super) struct Thumbnail {
    items: Vec<DrawItem>,
    /// Part of the page shown, in page coordinates.
    region: Rect,
    background: Color,
    images: Pictures,
}

/// A recent document as far as it is known.
#[derive(Clone)]
pub(super) enum Recent {
    /// Being read.
    Loading,
    /// Not where it was.
    Missing,
    /// There, but not a document this version can read.
    Unreadable,
    /// Ready to draw, with the time of the file.
    Ready(Arc<Thumbnail>, Option<std::time::SystemTime>),
}

/// The part of a page that stands for it: its largest top-level layer.
pub(super) fn region(page: &Page) -> Option<Rect> {
    let area = |rect: Rect| rect.width * rect.height;
    page.nodes
        .iter()
        .filter(|node| node.visible)
        .map(|node| node.bounds)
        .filter(|bounds| bounds.width >= 1.0 && bounds.height >= 1.0)
        // The first of equal frames, as pages are read.
        .reduce(|best, bounds| {
            if area(bounds) > area(best) {
                bounds
            } else {
                best
            }
        })
        .or_else(|| content_bounds(page))
}

fn touches(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

/// A part of a page with these proportions, width over height, that holds
/// `rect` whole, with some room around it.
pub(super) fn framed(rect: Rect, aspect: f64, margin: f64) -> Rect {
    let room = rect.width.max(rect.height).max(1.0) * margin;
    let (mut width, mut height) = (rect.width + 2.0 * room, rect.height + 2.0 * room);
    if width / height < aspect {
        width = height * aspect;
    } else {
        height = width / aspect;
    }
    Rect::new(
        rect.x + (rect.width - width) / 2.0,
        rect.y + (rect.height - height) / 2.0,
        width,
        height,
    )
}

/// Decode small copies of some pictures. It takes a while.
fn decode(wanted: Vec<(AssetId, ImageAsset)>) -> Pictures {
    decode_to(PICTURE_SIDE, wanted)
}

/// The same, with this as their longest side.
pub(super) fn decode_to(side: u32, wanted: Vec<(AssetId, ImageAsset)>) -> Pictures {
    let mut room = MAX_DECODED;
    wanted
        .into_iter()
        .filter_map(|(id, asset)| {
            room = room.checked_sub(u64::from(asset.width) * u64::from(asset.height))?;
            let (width, height, mut pixels) = designer_render::images::small_copy(&asset, side)?;
            // The interface paints BGRA.
            for pixel in pixels.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            let buffer = image::RgbaImage::from_raw(width, height, pixels)?;
            let picture = RenderImage::new(vec![image::Frame::new(buffer)]);
            Some((id, Arc::new(picture)))
        })
        .collect()
}

/// Free the graphics memory of pictures that are not shown any more.
pub(super) fn release(pictures: impl IntoIterator<Item = Arc<RenderImage>>, cx: &mut App) {
    let pictures: Vec<_> = pictures.into_iter().collect();
    if !pictures.is_empty() {
        // Later, because the window being updated cannot be reached now.
        cx.defer(move |cx| {
            for picture in pictures {
                cx.drop_image(picture, None);
            }
        });
    }
}

impl Recent {
    fn release(self, cx: &mut App) {
        if let Self::Ready(thumbnail, _) = self {
            release(thumbnail.images.values().cloned(), cx);
        }
    }
}

impl Thumbnail {
    /// The miniature, still without its pictures.
    pub(super) fn new(document: &Document) -> Self {
        let page = document.pages.first();
        let region = page
            .and_then(|page| region(page))
            .unwrap_or(Rect::new(0.0, 0.0, 1440.0, 900.0));
        let background = page.map_or(Color::rgb(255, 255, 255), |page| page.background);
        Self::of(page.map(|page| &**page), region, background)
    }

    /// This part of a page, still without its pictures.
    pub(super) fn of(page: Option<&Page>, region: Rect, background: Color) -> Self {
        let mut items: Vec<DrawItem> = page
            .map(|page| designer_render::effects::plain(&display_list(page)))
            .unwrap_or_default();
        items.retain(|item| touches(item.turn.around(item.bounds), region));
        if items.len() > MAX_ITEMS {
            let area = |item: &DrawItem| item.bounds.width * item.bounds.height;
            let mut areas: Vec<f64> = items.iter().map(area).collect();
            areas.sort_by(|a, b| b.total_cmp(a));
            let smallest = areas[MAX_ITEMS - 1];
            items.retain(|item| area(item) >= smallest);
            items.truncate(MAX_ITEMS);
        }
        Self {
            items,
            region,
            background,
            images: HashMap::new(),
        }
    }

    /// With the pictures that are already decoded.
    pub(super) fn with_pictures(mut self, pictures: &Pictures) -> Self {
        for item in &self.items {
            if let Shape::Image { asset, .. } = &item.shape
                && let Some(picture) = pictures.get(asset)
            {
                self.images.insert(asset.clone(), picture.clone());
            }
        }
        self
    }

    /// The pictures it shows and does not have yet.
    fn missing(&self, document: &Document) -> Vec<(AssetId, ImageAsset)> {
        let mut seen = std::collections::HashSet::new();
        self.items
            .iter()
            .filter_map(|item| match &item.shape {
                Shape::Image { asset, .. } => Some(asset),
                _ => None,
            })
            .filter(|id| !self.images.contains_key(*id) && seen.insert(*id))
            .filter_map(|id| Some((id.clone(), document.assets.get(id)?.clone())))
            .collect()
    }

    /// Read a document file for its miniature. Runs in the background.
    fn read(path: &Path) -> Recent {
        if !path.exists() {
            return Recent::Missing;
        }
        let changed = std::fs::metadata(path)
            .and_then(|data| data.modified())
            .ok();
        match dsg::open(path) {
            Ok(document) => {
                let mut thumbnail = Self::new(&document);
                thumbnail.images = decode(thumbnail.missing(&document));
                Recent::Ready(Arc::new(thumbnail), changed)
            }
            Err(_) => Recent::Unreadable,
        }
    }

    /// Fill `bounds`, keeping the proportions and the top of the page.
    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let (width, height) = (
            f64::from(f32::from(bounds.size.width)),
            f64::from(f32::from(bounds.size.height)),
        );
        let scale = (width / self.region.width).max(height / self.region.height);
        let left = f64::from(f32::from(bounds.origin.x))
            + (width - self.region.width * scale) / 2.0
            - self.region.x * scale;
        let top = f64::from(f32::from(bounds.origin.y)) - self.region.y * scale;
        let place = |rect: Rect| {
            Bounds::new(
                point(
                    px((left + rect.x * scale) as f32),
                    px((top + rect.y * scale) as f32),
                ),
                size(
                    px((rect.width * scale) as f32),
                    px((rect.height * scale) as f32),
                ),
            )
        };
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            window.paint_quad(designer_ui::fill(bounds, hsla(self.background)));
            for item in &self.items {
                let mask = (item.clips.iter())
                    .filter(|clip| clip.turn.is_none())
                    .fold(bounds, |mask, clip| mask.intersect(&place(clip.bounds)));
                let turned: Vec<_> = (item.clips.iter())
                    .filter(|clip| !clip.turn.is_none())
                    .map(|clip| (clip.turn, place(clip.bounds)))
                    .collect();
                // From the page to here, and what turns there.
                let matrix = |turn: Turn| {
                    let [a, b, c, d, x, y] = turn.matrix();
                    let x = x * scale + left - a * left - c * top;
                    let y = y * scale + top - b * left - d * top;
                    [a, b, c, d, x, y]
                };
                window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
                    cut(window, &turned, &matrix, &mut |window| {
                        let at = place(item.bounds);
                        if item.turn.is_none() {
                            return self.paint_item(item, at, scale, window, cx);
                        }
                        window.with_matrix(matrix(item.turn), |window| {
                            self.paint_item(item, at, scale, window, cx);
                        });
                    });
                });
            }
        });
    }

    fn paint_item(
        &self,
        item: &DrawItem,
        at: Bounds<Pixels>,
        scale: f64,
        window: &mut Window,
        cx: &mut App,
    ) {
        let color = hsla(item.fill);
        // A miniature is too small to need more than the two ends.
        let paint: designer_ui::Background = match &item.gradient {
            Some(gradient) => designer_ui::linear_gradient(
                gradient.angle as f32 + 90.0,
                designer_ui::linear_color_stop(color, 0.0),
                designer_ui::linear_color_stop(hsla(gradient.color_at(1.0)), 1.0),
            ),
            None => color.into(),
        };
        let stroke = item
            .stroke_width
            .map(|width| px(((width * scale) as f32).max(0.5)));
        let side = |shown: bool| stroke.filter(|_| shown).unwrap_or(px(0.0));
        let round = |window: &mut Window, radius: Pixels| match stroke {
            Some(width) => window.paint_quad(designer_ui::quad(
                at.dilate(width / 2.0),
                Corners::all(radius + width / 2.0),
                transparent_black(),
                designer_ui::Edges {
                    top: side(item.stroke_sides.top),
                    right: side(item.stroke_sides.right),
                    bottom: side(item.stroke_sides.bottom),
                    left: side(item.stroke_sides.left),
                },
                color,
                designer_ui::BorderStyle::Solid,
            )),
            None => {
                window.paint_quad(designer_ui::fill(at, paint).corner_radii(Corners::all(radius)))
            }
        };
        match &item.shape {
            Shape::BoxShadow {
                corner_radius,
                deviation,
                place: ShadowPlace::Behind,
                ..
            } => window.paint_shadows(
                at,
                Corners::all(px((*corner_radius * scale) as f32)),
                &[designer_ui::BoxShadow {
                    color,
                    offset: point(px(0.0), px(0.0)),
                    blur_radius: px((*deviation * scale) as f32),
                    spread_radius: px(0.0),
                }],
            ),
            // Too small to miss them.
            Shape::BoxShadow { .. } | Shape::Effect { .. } => {}
            Shape::Rectangle { corner_radius } => {
                let most = at.size.width.min(at.size.height) / 2.0;
                round(window, px((*corner_radius * scale) as f32).min(most));
            }
            Shape::Ellipse if (at.size.width - at.size.height).abs() < px(0.5) => {
                round(window, at.size.width.min(at.size.height) / 2.0);
            }
            Shape::Ellipse => {
                let radii = point(at.size.width / 2.0, at.size.height / 2.0);
                let (start, end) = (
                    point(at.left(), at.center().y),
                    point(at.right(), at.center().y),
                );
                let mut path = builder(stroke);
                path.move_to(start);
                path.arc_to(radii, px(0.0), false, true, end);
                path.arc_to(radii, px(0.0), false, true, start);
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            }
            Shape::Path(data) => {
                let to = |p: designer_core::PathPoint| {
                    point(
                        at.left() + at.size.width * p.x as f32,
                        at.top() + at.size.height * p.y as f32,
                    )
                };
                let mut path = builder(stroke);
                for (start, segments, closed) in data.contours() {
                    path.move_to(to(start));
                    for segment in segments {
                        match *segment {
                            PathSegment::LineTo { end } => path.line_to(to(end)),
                            PathSegment::CubicTo {
                                control1,
                                control2,
                                end,
                            } => path.cubic_bezier_to(to(end), to(control1), to(control2)),
                        }
                    }
                    if closed {
                        path.close();
                    }
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            }
            Shape::Image {
                asset, scale_mode, ..
            } => {
                if let Some(image) = self.images.get(asset).cloned() {
                    let pixels = image.size(0);
                    let (w, h) = (pixels.width.0 as f32, pixels.height.0 as f32);
                    let across = f32::from(at.size.width) / w.max(1.0);
                    let down = f32::from(at.size.height) / h.max(1.0);
                    let factors = match scale_mode {
                        ImageScaleMode::Fill => (across.max(down), across.max(down)),
                        ImageScaleMode::Fit => (across.min(down), across.min(down)),
                        ImageScaleMode::Stretch => (across, down),
                    };
                    let shown = size(px(w * factors.0), px(h * factors.1));
                    let corner = point(
                        at.left() + (at.size.width - shown.width) / 2.0,
                        at.top() + (at.size.height - shown.height) / 2.0,
                    );
                    window.with_content_mask(Some(ContentMask { bounds: at }), |window| {
                        let bounds = Bounds::new(corner, shown);
                        let _ = window.paint_image(bounds, Corners::default(), image, 0, false);
                    });
                }
            }
            Shape::Text { content, style } => {
                let text_size = (style.size * scale) as f32;
                if text_size < MIN_TEXT {
                    let length = content.lines().next().unwrap_or_default().chars().count();
                    let line = size(
                        px(length as f32 * text_size * 0.5).min(at.size.width),
                        px((text_size * 0.5).max(0.5)),
                    );
                    let start = point(at.left(), at.top() + px(text_size * 0.4));
                    window.paint_quad(designer_ui::fill(
                        Bounds::new(start, line),
                        color.opacity(0.6),
                    ));
                    return;
                }
                let line_height = px(match style.line_height {
                    LineHeight::Auto => text_size * 1.25,
                    LineHeight::Percent(percent) => text_size * percent as f32 / 100.0,
                    LineHeight::Pixels(height) => (height * scale) as f32,
                });
                let run = TextRun {
                    len: content.len(),
                    font: designer_ui::Font {
                        family: style.family.clone().into(),
                        features: Default::default(),
                        fallbacks: None,
                        weight: designer_ui::FontWeight(f32::from(style.weight)),
                        style: if style.italic {
                            designer_ui::FontStyle::Italic
                        } else {
                            designer_ui::FontStyle::Normal
                        },
                    },
                    color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let align = match style.align {
                    TextAlign::Center => designer_ui::TextAlign::Center,
                    TextAlign::Right => designer_ui::TextAlign::Right,
                    _ => designer_ui::TextAlign::Left,
                };
                let wrap = (style.sizing != designer_core::TextSizing::AutoWidth)
                    .then_some(at.size.width + px(1.0));
                let Ok(lines) = window.text_system().shape_text(
                    content.clone().into(),
                    px(text_size),
                    &[run],
                    wrap,
                    None,
                ) else {
                    return;
                };
                let mut origin = at.origin;
                for line in lines {
                    let _ = line.paint(origin, line_height, align, Some(at), window, cx);
                    origin.y += line.size(line_height).height;
                }
            }
        }
    }
}

/// Draw inside the frames that are turned, the outermost first.
fn cut(
    window: &mut Window,
    clips: &[(Turn, Bounds<Pixels>)],
    matrix: &dyn Fn(Turn) -> [f64; 6],
    draw: &mut dyn FnMut(&mut Window),
) {
    let Some(((turn, bounds), rest)) = clips.split_first() else {
        return draw(window);
    };
    let mask = ContentMask { bounds: *bounds };
    window.with_matrix(matrix(*turn), |window| {
        window.with_content_mask(Some(mask), |window| {
            window.with_matrix(matrix(turn.undo()), |window| {
                cut(window, rest, matrix, draw);
            });
        });
    });
}

fn builder(stroke: Option<Pixels>) -> PathBuilder {
    stroke.map_or_else(PathBuilder::fill, PathBuilder::stroke)
}

pub(super) fn hsla(color: Color) -> designer_ui::Hsla {
    designer_ui::rgba(u32::from_be_bytes([color.r, color.g, color.b, color.a])).into()
}

/// The miniature, filling its parent.
pub(super) fn view(thumbnail: Arc<Thumbnail>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| thumbnail.paint(bounds, window, cx),
    )
    .absolute()
    .size_full()
}

impl Shell {
    /// Forget the miniature of the open document.
    pub(super) fn drop_current_thumbnail(&mut self, cx: &mut Context<Self>) {
        if let Some(old) = self.current_thumbnail.take() {
            release(old.images.values().cloned(), cx);
        }
    }

    /// Show the open document at once, with the pictures it already had, and
    /// add the new ones when they are decoded.
    fn load_current_thumbnail(&mut self, cx: &mut Context<Self>) {
        if self.home {
            return self.drop_current_thumbnail(cx);
        }
        let document = self.session.document();
        let mut thumbnail = Thumbnail::new(document);
        let mut before = self
            .current_thumbnail
            .take()
            .map(|old| old.images.clone())
            .unwrap_or_default();
        for item in &thumbnail.items {
            if let Shape::Image { asset, .. } = &item.shape
                && let Some(picture) = before.remove(asset)
            {
                thumbnail.images.insert(asset.clone(), picture);
            }
        }
        release(before.into_values(), cx);
        let missing = thumbnail.missing(document);
        let thumbnail = Arc::new(thumbnail);
        self.current_thumbnail = Some(thumbnail.clone());
        if missing.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let pictures = cx.background_spawn(async move { decode(missing) }).await;
            this.update(cx, |this, cx| match &mut this.current_thumbnail {
                Some(current) if Arc::ptr_eq(current, &thumbnail) => {
                    Arc::make_mut(current).images.extend(pictures);
                    cx.notify();
                }
                // Replaced meanwhile. These were never painted.
                _ => {}
            })
            .ok();
        })
        .detach();
    }

    /// Prepare the miniatures: the open document now, the recent ones in the
    /// background, one after another.
    pub(super) fn load_thumbnails(&mut self, cx: &mut Context<Self>) {
        self.load_current_thumbnail(cx);
        let recent = self.recent_documents.clone();
        for (_, gone) in self.thumbnails.extract_if(|path, _| !recent.contains(path)) {
            gone.release(cx);
        }
        let pending: Vec<PathBuf> = recent
            .into_iter()
            .filter(|path| self.session.path() != Some(path.as_path()))
            .filter(|path| match self.thumbnails.get(path) {
                Some(Recent::Loading) => false,
                Some(Recent::Ready(_, time)) => {
                    let now = std::fs::metadata(path).and_then(|data| data.modified());
                    now.ok() != *time
                }
                _ => true,
            })
            .collect();
        for path in &pending {
            self.thumbnails
                .entry(path.clone())
                .or_insert(Recent::Loading);
        }
        cx.spawn(async move |this, cx| {
            for path in pending {
                let read = path.clone();
                let result = cx
                    .background_spawn(async move { Thumbnail::read(&read) })
                    .await;
                let shown = this.update(cx, |this, cx| {
                    if let Some(old) = this.thumbnails.insert(path, result) {
                        old.release(cx);
                    }
                    cx.notify();
                });
                if shown.is_err() {
                    break;
                }
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_miniature_shows_the_largest_layer_of_the_first_page() {
        let document = sample_document();
        let thumbnail = Thumbnail::new(&document);
        let largest = document.pages[0]
            .nodes
            .iter()
            .map(|node| node.bounds.width * node.bounds.height)
            .fold(0.0, f64::max);
        assert_eq!(thumbnail.region.width * thumbnail.region.height, largest);
        assert!(!thumbnail.items.is_empty() && thumbnail.items.len() <= MAX_ITEMS);
        // An empty document still has something to show: its background.
        let empty = Thumbnail::new(&Document::empty("x"));
        assert!(empty.items.is_empty() && empty.region.width > 0.0);
    }

    #[test]
    fn many_shapes_keep_the_largest_in_paint_order() {
        let mut document = sample_document();
        let model = document.pages[0].nodes[0].clone();
        document.pages[0].nodes = (0..2000_u32)
            .map(|index| {
                let side = 1.0 + f64::from(index % 1000);
                SharedNode::from(Node {
                    id: NodeId(10_000 + u64::from(index)),
                    kind: NodeKind::Rectangle { corner_radius: 0.0 },
                    bounds: Rect::new(0.0, 0.0, side, side),
                    fill: Some(Color::rgb(1, 2, 3)),
                    stroke: None,
                    visible: true,
                    children: Vec::new(),
                    ..Node::clone(&model)
                })
            })
            .collect();
        let items = Thumbnail::new(&document).items;
        assert!(items.len() <= MAX_ITEMS);
        assert!(items.iter().all(|item| item.bounds.width > 600.0));
        assert!(items.windows(2).all(|pair| pair[0].node.0 < pair[1].node.0));
    }

    #[test]
    fn files_that_cannot_be_read_are_told_apart() {
        let missing = std::env::temp_dir().join("designer-no-such-file.dsg");
        assert!(matches!(Thumbnail::read(&missing), Recent::Missing));
        let broken =
            std::env::temp_dir().join(format!("designer-broken-{}.dsg", std::process::id()));
        std::fs::write(&broken, b"not a document").expect("a temporary file");
        assert!(matches!(Thumbnail::read(&broken), Recent::Unreadable));
        std::fs::remove_file(broken).expect("removable");
    }
}
