//! Miniatures of documents, drawn with the interface's own shapes from the
//! first page, so opening the list never waits for the canvas.

use std::sync::Arc;

use super::*;
use designer_core::{AssetId, ImageFormat, ImageScaleMode, LineHeight, PathSegment, TextAlign};
use designer_render::document::{DrawItem, Shape, content_bounds, display_list};
use gpui::{ContentMask, Corners, PathBuilder, TextRun, point, size};

/// Shapes drawn at most; the smallest ones are left out first.
const MAX_ITEMS: usize = 700;
/// Text smaller than this, in pixels, is drawn as a line.
const MIN_TEXT: f32 = 3.5;

/// What a miniature draws.
pub(super) struct Thumbnail {
    items: Vec<DrawItem>,
    /// Part of the page shown, in page coordinates.
    region: Rect,
    background: Color,
    images: HashMap<AssetId, Arc<gpui::Image>>,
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
fn region(page: &Page) -> Option<Rect> {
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

impl Thumbnail {
    pub(super) fn new(document: &Document) -> Self {
        let page = document.pages.first();
        let region = page
            .and_then(|page| region(page))
            .unwrap_or(Rect::new(0.0, 0.0, 1440.0, 900.0));
        let mut items: Vec<DrawItem> = page.map(|page| display_list(page)).unwrap_or_default();
        items.retain(|item| touches(item.bounds, region));
        if items.len() > MAX_ITEMS {
            let area = |item: &DrawItem| item.bounds.width * item.bounds.height;
            let mut areas: Vec<f64> = items.iter().map(area).collect();
            areas.sort_by(|a, b| b.total_cmp(a));
            let smallest = areas[MAX_ITEMS - 1];
            items.retain(|item| area(item) >= smallest);
            items.truncate(MAX_ITEMS);
        }
        let mut images = HashMap::new();
        for item in &items {
            if let Shape::Image { asset, .. } = &item.shape
                && let Some(image) = document.assets.get(asset)
            {
                images.entry(asset.clone()).or_insert_with(|| {
                    let format = match image.format {
                        ImageFormat::Png => gpui::ImageFormat::Png,
                        ImageFormat::Jpeg => gpui::ImageFormat::Jpeg,
                    };
                    Arc::new(gpui::Image::from_bytes(format, image.data.to_vec()))
                });
            }
        }
        Self {
            items,
            region,
            background: page.map_or(Color::rgb(255, 255, 255), |page| page.background),
            images,
        }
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
            Ok(document) => Recent::Ready(Arc::new(Self::new(&document)), changed),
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
            window.paint_quad(gpui::fill(bounds, hsla(self.background)));
            for item in &self.items {
                let mask = item
                    .clips
                    .iter()
                    .fold(bounds, |mask, clip| mask.intersect(&place(clip.bounds)));
                window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
                    self.paint_item(item, place(item.bounds), scale, window, cx);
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
        let paint: gpui::Background = match &item.gradient {
            Some(gradient) => gpui::linear_gradient(
                gradient.angle as f32 + 90.0,
                gpui::linear_color_stop(color, 0.0),
                gpui::linear_color_stop(hsla(gradient.color_at(1.0)), 1.0),
            ),
            None => color.into(),
        };
        let stroke = item
            .stroke_width
            .map(|width| px(((width * scale) as f32).max(0.5)));
        let side = |shown: bool| stroke.filter(|_| shown).unwrap_or(px(0.0));
        let round = |window: &mut Window, radius: Pixels| match stroke {
            Some(width) => window.paint_quad(gpui::quad(
                at.dilate(width / 2.0),
                Corners::all(radius + width / 2.0),
                transparent_black(),
                gpui::Edges {
                    top: side(item.stroke_sides.top),
                    right: side(item.stroke_sides.right),
                    bottom: side(item.stroke_sides.bottom),
                    left: side(item.stroke_sides.left),
                },
                color,
                gpui::BorderStyle::Solid,
            )),
            None => window.paint_quad(gpui::fill(at, paint).corner_radii(Corners::all(radius))),
        };
        match &item.shape {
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
                let decoded = self
                    .images
                    .get(asset)
                    .and_then(|image| image.clone().use_render_image(window, cx));
                if let Some(image) = decoded {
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
                    window.paint_quad(gpui::fill(Bounds::new(start, line), color.opacity(0.6)));
                    return;
                }
                let line_height = px(match style.line_height {
                    LineHeight::Auto => text_size * 1.25,
                    LineHeight::Percent(percent) => text_size * percent as f32 / 100.0,
                    LineHeight::Pixels(height) => (height * scale) as f32,
                });
                let run = TextRun {
                    len: content.len(),
                    font: gpui::Font {
                        family: style.family.clone().into(),
                        features: Default::default(),
                        fallbacks: None,
                        weight: gpui::FontWeight(f32::from(style.weight)),
                        style: if style.italic {
                            gpui::FontStyle::Italic
                        } else {
                            gpui::FontStyle::Normal
                        },
                    },
                    color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let align = match style.align {
                    TextAlign::Center => gpui::TextAlign::Center,
                    TextAlign::Right => gpui::TextAlign::Right,
                    _ => gpui::TextAlign::Left,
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

fn builder(stroke: Option<Pixels>) -> PathBuilder {
    stroke.map_or_else(PathBuilder::fill, PathBuilder::stroke)
}

pub(super) fn hsla(color: Color) -> gpui::Hsla {
    gpui::rgba(u32::from_be_bytes([color.r, color.g, color.b, color.a])).into()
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
    /// Prepare the miniatures: the open document now, the recent ones in the
    /// background, one after another.
    pub(super) fn load_thumbnails(&mut self, cx: &mut Context<Self>) {
        self.current_thumbnail =
            (!self.home).then(|| Arc::new(Thumbnail::new(self.session.document())));
        let recent = self.recent_documents.clone();
        self.thumbnails.retain(|path, _| recent.contains(path));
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
                    this.thumbnails.insert(path, result);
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
                Node {
                    id: NodeId(10_000 + u64::from(index)),
                    kind: NodeKind::Rectangle { corner_radius: 0.0 },
                    bounds: Rect::new(0.0, 0.0, side, side),
                    fill: Some(Color::rgb(1, 2, 3)),
                    stroke: None,
                    visible: true,
                    children: Vec::new(),
                    ..model.clone()
                }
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
