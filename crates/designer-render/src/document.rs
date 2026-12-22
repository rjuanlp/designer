//! Turns a document page into a flat display list and a Vello scene.
//!
//! The display list is pure data, so paint order, visibility and transforms
//! can be tested without a GPU.

use designer_core::{
    Color, Gradient, GradientKind, Node, NodeId, NodeKind, Page, PathData, PathSegment, Rect,
};
use vello::{
    Scene,
    kurbo::{
        Affine, BezPath, Cap, Ellipse, Join, PathEl, Point, RoundedRect, Shape as KurboShape,
        Stroke,
    },
    peniko::{self, Fill},
};

/// Visual constants of the canvas overlay, in target pixels.
/// Canvas adornments in document coordinates.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CanvasOverlay {
    /// Selected node.
    pub selection: Option<NodeId>,
    /// The other nodes selected with it.
    pub others: Vec<NodeId>,
    /// Rectangle with handles at its corners, in page coordinates.
    pub handles: Option<Rect>,
    /// Lines that show what is lined up, in page coordinates.
    pub guides: Vec<((f64, f64), (f64, f64))>,
    /// The selection box being drawn, in page coordinates.
    pub selection_box: Option<Rect>,
    /// Editable anchors with incoming and outgoing handles.
    pub anchors: Vec<(
        designer_core::PathPoint,
        Option<designer_core::PathPoint>,
        Option<designer_core::PathPoint>,
    )>,
    /// Draft geometry and its document bounds.
    pub pen: Option<(PathData, Rect)>,
    /// Highlight the first anchor as a closing target.
    pub closing: bool,
    /// Caret of the text being edited, in page coordinates.
    pub text_caret: Option<Rect>,
    /// Selected ranges of the text being edited, in page coordinates.
    pub text_selection: Vec<Rect>,
}

/// Fixed screen-pixel overlay dimensions.
pub mod overlay_tokens {
    /// Anchor half size in screen pixels.
    pub const ANCHOR: f64 = 4.0;
    /// Handle radius in screen pixels.
    pub const HANDLE: f64 = 3.0;
    /// Handle line width in screen pixels.
    pub const HANDLE_WIDTH: f64 = 1.0;
    /// Selection outline color, in sRGB.
    pub const SELECTION: [u8; 3] = [64, 156, 255];
    /// Lines that show what is lined up, in sRGB.
    pub const GUIDE: [u8; 3] = [255, 64, 129];
    /// Side of a resize handle in screen pixels.
    pub const RESIZE: f64 = 8.0;
    /// Selection outline width.
    pub const SELECTION_WIDTH: f64 = 2.0;
}

/// Geometry of one painted item.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// Text laid out in the item bounds; color comes from the item fill.
    Text {
        /// UTF-8 text.
        content: String,
        /// Document-space typography.
        style: designer_core::TextStyle,
    },
    /// An image asset placed inside the item bounds.
    Image {
        /// Content-addressed encoded image.
        asset: designer_core::AssetId,
        /// Cover, contain, or stretch.
        scale_mode: designer_core::ImageScaleMode,
    },
    /// A rectangle with one corner radius, in document units.
    Rectangle {
        /// Corner radius.
        corner_radius: f64,
    },
    /// An ellipse inscribed in the item bounds.
    Ellipse,
    /// A path in normalized item coordinates.
    Path(PathData),
}

/// One filled shape in page coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawItem {
    /// Ancestor frame clips in page coordinates, outermost first.
    pub clips: Vec<Rect>,
    /// The node that produced the item.
    pub node: NodeId,
    /// Bounds in page coordinates.
    pub bounds: Rect,
    /// Geometry.
    pub shape: Shape,
    /// Fill color; the first one of a gradient.
    pub fill: Color,
    /// Gradient painted instead of the color.
    pub gradient: Option<Gradient>,
    /// Outline width when this item paints a stroke instead of a fill.
    pub stroke_width: Option<f64>,
}

/// Maps page coordinates to target pixels: `pixel = point * scale + offset`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewTransform {
    /// Target pixels per document unit. Always finite and positive.
    pub scale: f64,
    /// Horizontal offset in target pixels.
    pub offset_x: f64,
    /// Vertical offset in target pixels.
    pub offset_y: f64,
}

impl ViewTransform {
    /// Map a document point to screen coordinates.
    pub fn to_screen(&self, x: f64, y: f64) -> (f64, f64) {
        (
            x * self.scale + self.offset_x,
            y * self.scale + self.offset_y,
        )
    }

    /// Zoom about a screen point, preserving the document point below it.
    pub fn zoom_about(&mut self, scale: f64, x: f64, y: f64) {
        if !scale.is_finite() || !x.is_finite() || !y.is_finite() {
            return;
        }
        let point = self.to_page(x, y);
        self.scale = scale.clamp(0.05, 64.0);
        self.offset_x = x - point.0 * self.scale;
        self.offset_y = y - point.1 * self.scale;
    }
    /// The identity view.
    pub const IDENTITY: Self = Self {
        scale: 1.0,
        offset_x: 0.0,
        offset_y: 0.0,
    };

    /// The page point shown at a target pixel.
    pub fn to_page(&self, pixel_x: f64, pixel_y: f64) -> (f64, f64) {
        (
            (pixel_x - self.offset_x) / self.scale,
            (pixel_y - self.offset_y) / self.scale,
        )
    }

    fn affine(&self) -> Affine {
        Affine::translate((self.offset_x, self.offset_y)) * Affine::scale(self.scale)
    }
}

fn shape_of(node: &Node) -> Option<Shape> {
    match &node.kind {
        NodeKind::Frame { .. } => Some(Shape::Rectangle { corner_radius: 0.0 }),
        NodeKind::Rectangle { corner_radius } => Some(Shape::Rectangle {
            corner_radius: *corner_radius,
        }),
        NodeKind::Ellipse => Some(Shape::Ellipse),
        NodeKind::Path { path } => Some(Shape::Path(path.clone())),
        NodeKind::Image { asset, scale_mode } => Some(Shape::Image {
            asset: asset.clone(),
            scale_mode: *scale_mode,
        }),
        NodeKind::Text { content, style } => Some(Shape::Text {
            content: content.clone(),
            style: style.clone(),
        }),
        NodeKind::Group => None,
    }
}

fn fill_with_opacity(mut fill: Color, opacity: f64) -> Option<Color> {
    fill.a = (f64::from(fill.a) * opacity).round() as u8;
    (fill.a != 0).then_some(fill)
}

/// What a node is filled with at an opacity, if any of it shows.
fn paint_with_opacity(node: &Node, opacity: f64) -> Option<(Color, Option<Gradient>)> {
    let Some(gradient) = &node.gradient else {
        return Some((fill_with_opacity(node.fill?, opacity)?, None));
    };
    let faded = gradient.map_colors(|color| Color {
        a: (f64::from(color.a) * opacity).round() as u8,
        ..color
    });
    faded
        .stops
        .iter()
        .any(|stop| stop.color.a != 0)
        .then(|| (faded.first_color(), Some(faded)))
}

fn collect(
    node: &Node,
    origin: (f64, f64),
    inherited_opacity: f64,
    clips: &mut Vec<Rect>,
    items: &mut Vec<DrawItem>,
) {
    if !node.visible {
        return;
    }
    let opacity = inherited_opacity * node.opacity;
    if opacity == 0.0 {
        return;
    }
    let bounds = node.bounds.translated(origin.0, origin.1);
    let paint = if matches!(node.kind, NodeKind::Image { .. }) {
        fill_with_opacity(Color::rgb(255, 255, 255), opacity).map(|fill| (fill, None))
    } else {
        paint_with_opacity(node, opacity)
    };
    if let (Some(shape), Some((fill, gradient))) = (shape_of(node), paint) {
        items.push(DrawItem {
            clips: clips.clone(),
            node: node.id,
            bounds,
            shape,
            fill,
            gradient,
            stroke_width: None,
        });
    }
    let clipping = matches!(
        node.kind,
        NodeKind::Frame {
            clips_content: true
        }
    );
    if clipping {
        clips.push(bounds);
    }
    for child in &node.children {
        collect(child, (bounds.x, bounds.y), opacity, clips, items);
    }
    if clipping {
        clips.pop();
    }
    // Borders follow children and use only ancestor clips.
    if let (Some(shape), Some(stroke)) = (shape_of(node), node.stroke)
        && !matches!(shape, Shape::Text { .. })
        && let Some(fill) = fill_with_opacity(stroke.color, opacity)
    {
        items.push(DrawItem {
            clips: clips.clone(),
            node: node.id,
            bounds,
            shape: if matches!(shape, Shape::Image { .. }) {
                Shape::Rectangle { corner_radius: 0.0 }
            } else {
                shape
            },
            fill,
            gradient: None,
            stroke_width: Some(stroke.width),
        });
    }
}

/// Visible, filled shapes of a page in paint order (later items on top).
///
/// Hidden nodes hide their whole subtree. Child bounds are relative to the
/// parent's origin.
pub fn display_list(page: &Page) -> Vec<DrawItem> {
    let mut items = Vec::new();
    for node in &page.nodes {
        collect(node, (0.0, 0.0), 1.0, &mut Vec::new(), &mut items);
    }
    items
}

fn locate(node: &Node, origin: (f64, f64), id: NodeId) -> Option<Rect> {
    let bounds = node.bounds.translated(origin.0, origin.1);
    if node.id == id {
        return Some(bounds);
    }
    node.children
        .iter()
        .find_map(|child| locate(child, (bounds.x, bounds.y), id))
}

/// Bounds of a node in page coordinates, whether or not it is visible.
pub fn absolute_bounds(page: &Page, id: NodeId) -> Option<Rect> {
    page.nodes
        .iter()
        .find_map(|node| locate(node, (0.0, 0.0), id))
}

fn vello_path(path: &PathData, bounds: Rect) -> BezPath {
    let point = |point: designer_core::PathPoint| {
        (
            bounds.x + point.x * bounds.width,
            bounds.y + point.y * bounds.height,
        )
    };
    let mut result = BezPath::new();
    result.move_to(point(path.start));
    for segment in &path.segments {
        match *segment {
            PathSegment::LineTo { end } => result.line_to(point(end)),
            PathSegment::CubicTo {
                control1,
                control2,
                end,
            } => result.curve_to(point(control1), point(control2), point(end)),
        }
    }
    if path.closed {
        result.close_path();
    }
    result
}

fn outline(shape: &Shape, bounds: Rect) -> BezPath {
    let Rect {
        x,
        y,
        width,
        height,
    } = bounds;
    match shape {
        Shape::Image { .. } | Shape::Text { .. } => {
            vello::kurbo::Rect::new(x, y, x + width, y + height).to_path(0.01)
        }
        Shape::Rectangle { corner_radius } => {
            RoundedRect::new(x, y, x + width, y + height, *corner_radius).to_path(0.01)
        }
        Shape::Ellipse => Ellipse::new(
            (x + width / 2.0, y + height / 2.0),
            (width / 2.0, height / 2.0),
            0.0,
        )
        .to_path(0.01),
        Shape::Path(path) => vello_path(path, bounds),
    }
}

fn outline_hit(shape: &Shape, bounds: Rect, x: f64, y: f64, radius: f64) -> bool {
    let path = outline(shape, bounds);
    let point = Point::new(x, y);
    let mut start = Point::ZERO;
    let mut previous = Point::ZERO;
    let mut hit = false;
    // Flatten after normalization to preserve document-unit distance under nonuniform scaling.
    vello::kurbo::flatten(path.iter(), 0.01, |element| {
        let end = match element {
            PathEl::MoveTo(p) => {
                start = p;
                previous = p;
                return;
            }
            PathEl::LineTo(p) => p,
            PathEl::ClosePath => start,
            _ => return,
        };
        let delta = end - previous;
        let t = if delta.hypot2() == 0.0 {
            0.0
        } else {
            ((point - previous).dot(delta) / delta.hypot2()).clamp(0.0, 1.0)
        };
        hit |= point.distance(previous + t * delta) <= radius;
        previous = end;
    });
    hit
}

fn contains(shape: &Shape, bounds: Rect, x: f64, y: f64) -> bool {
    let inside = x >= bounds.x
        && y >= bounds.y
        && x <= bounds.x + bounds.width
        && y <= bounds.y + bounds.height;
    match shape {
        // Rounded corners are ignored: the miss area is a few units at most.
        Shape::Rectangle { .. } | Shape::Image { .. } | Shape::Text { .. } => inside,
        Shape::Ellipse => {
            let (radius_x, radius_y) = (bounds.width / 2.0, bounds.height / 2.0);
            if !inside || radius_x <= 0.0 || radius_y <= 0.0 {
                return false;
            }
            let dx = (x - bounds.x - radius_x) / radius_x;
            let dy = (y - bounds.y - radius_y) / radius_y;
            dx * dx + dy * dy <= 1.0
        }
        Shape::Path(path) => path_contains(path, bounds, x, y),
    }
}

fn path_contains(path: &PathData, bounds: Rect, x: f64, y: f64) -> bool {
    let mut points = vec![(
        bounds.x + path.start.x * bounds.width,
        bounds.y + path.start.y * bounds.height,
    )];
    let mut current = points[0];
    for segment in &path.segments {
        match *segment {
            PathSegment::LineTo { end } => {
                current = (
                    bounds.x + end.x * bounds.width,
                    bounds.y + end.y * bounds.height,
                );
                points.push(current);
            }
            PathSegment::CubicTo {
                control1,
                control2,
                end,
            } => {
                let control1 = (
                    bounds.x + control1.x * bounds.width,
                    bounds.y + control1.y * bounds.height,
                );
                let control2 = (
                    bounds.x + control2.x * bounds.width,
                    bounds.y + control2.y * bounds.height,
                );
                let end = (
                    bounds.x + end.x * bounds.width,
                    bounds.y + end.y * bounds.height,
                );
                let start = current;
                for step in 1..=16 {
                    let t = f64::from(step) / 16.0;
                    let inverse = 1.0 - t;
                    points.push((
                        inverse.powi(3) * start.0
                            + 3.0 * inverse.powi(2) * t * control1.0
                            + 3.0 * inverse * t.powi(2) * control2.0
                            + t.powi(3) * end.0,
                        inverse.powi(3) * start.1
                            + 3.0 * inverse.powi(2) * t * control1.1
                            + 3.0 * inverse * t.powi(2) * control2.1
                            + t.powi(3) * end.1,
                    ));
                }
                current = end;
            }
        }
    }
    let mut winding = 0_i32;
    for index in 0..points.len() {
        let (x1, y1) = points[index];
        let (x2, y2) = points[(index + 1) % points.len()];
        let is_left = (x2 - x1) * (y - y1) - (x - x1) * (y2 - y1);
        if y1 <= y {
            if y2 > y && is_left > 0.0 {
                winding += 1;
            }
        } else if y2 <= y && is_left < 0.0 {
            winding -= 1;
        }
    }
    winding != 0
}

fn hit(node: &Node, origin: (f64, f64), inherited_opacity: f64, x: f64, y: f64) -> Option<NodeId> {
    if !node.visible || node.locked {
        return None;
    }
    let opacity = inherited_opacity * node.opacity;
    if opacity == 0.0 {
        return None;
    }
    let bounds = node.bounds.translated(origin.0, origin.1);
    let stroke_hit = shape_of(node).is_some_and(|shape| {
        !matches!(shape, Shape::Text { .. })
            && node.stroke.is_some_and(|stroke| {
                fill_with_opacity(stroke.color, opacity).is_some()
                    && outline_hit(&shape, bounds, x, y, stroke.width / 2.0)
            })
    });
    // The border is painted over children and outside the frame's own clip.
    if stroke_hit {
        return Some(node.id);
    }
    let clipped = matches!(
        node.kind,
        NodeKind::Frame {
            clips_content: true
        }
    ) && !contains(&Shape::Rectangle { corner_radius: 0.0 }, bounds, x, y);
    let child = if clipped {
        None
    } else {
        node.children
            .iter()
            .rev()
            .find_map(|child| hit(child, (bounds.x, bounds.y), opacity, x, y))
    };
    child.or_else(|| {
        let shape = shape_of(node)?;
        ((matches!(node.kind, NodeKind::Image { .. } | NodeKind::Text { .. })
            || paint_with_opacity(node, opacity).is_some())
            && contains(&shape, bounds, x, y))
        .then_some(node.id)
    })
}

/// The topmost painted node under a page point.
///
/// Only what is drawn can be hit: hidden nodes, nodes without a fill or stroke, groups
/// are skipped, except text and images use their bounds. A locked node protects its whole subtree.
pub fn hit_test(page: &Page, x: f64, y: f64) -> Option<NodeId> {
    page.nodes
        .iter()
        .rev()
        .find_map(|node| hit(node, (0.0, 0.0), 1.0, x, y))
}

/// Smallest rectangle containing every top-level node, if the page has any.
pub fn content_bounds(page: &Page) -> Option<Rect> {
    let mut nodes = page.nodes.iter().map(|node| node.bounds);
    let first = nodes.next()?;
    let (mut left, mut top) = (first.x, first.y);
    let (mut right, mut bottom) = (first.x + first.width, first.y + first.height);
    for bounds in nodes {
        left = left.min(bounds.x);
        top = top.min(bounds.y);
        right = right.max(bounds.x + bounds.width);
        bottom = bottom.max(bounds.y + bounds.height);
    }
    Some(Rect::new(left, top, right - left, bottom - top))
}

/// A view that centers `content` in a target, leaving `margin` pixels free on
/// every side and never enlarging beyond 100%.
///
/// Returns the identity view when the content or the target has no area.
pub fn fit_view(
    content: Rect,
    target_width: f64,
    target_height: f64,
    margin: f64,
) -> ViewTransform {
    let available_width = target_width - 2.0 * margin;
    let available_height = target_height - 2.0 * margin;
    let usable = [
        content.width,
        content.height,
        available_width,
        available_height,
    ]
    .iter()
    .all(|value| value.is_finite() && *value > 0.0);
    if !usable {
        return ViewTransform::IDENTITY;
    }
    let scale = (available_width / content.width)
        .min(available_height / content.height)
        .min(1.0);
    ViewTransform {
        scale,
        offset_x: (target_width - content.width * scale) / 2.0 - content.x * scale,
        offset_y: (target_height - content.height * scale) / 2.0 - content.y * scale,
    }
}

fn color(color: Color) -> peniko::Color {
    peniko::Color::from_rgba8(color.r, color.g, color.b, color.a)
}

/// The brush of an item in its own coordinates, and the transform that fits
/// it to the bounds.
fn brush(
    item: &DrawItem,
    bounds: Rect,
    context: &mut crate::RenderContext,
) -> (peniko::Brush, Option<Affine>) {
    let Some(gradient) = &item.gradient else {
        return (color(item.fill).into(), None);
    };
    let center = Point::new(
        bounds.x + bounds.width / 2.0,
        bounds.y + bounds.height / 2.0,
    );
    let angle = gradient.angle.to_radians();
    let (shape, transform) = match gradient.kind {
        GradientKind::Linear => {
            let direction = vello::kurbo::Vec2::from_angle(angle);
            // Long enough for the corners to get the first and last colors.
            let half = (bounds.width / 2.0 * direction.x).abs()
                + (bounds.height / 2.0 * direction.y).abs();
            let (start, end) = (center - direction * half, center + direction * half);
            (peniko::Gradient::new_linear(start, end), None)
        }
        GradientKind::Radial => (
            peniko::Gradient::new_radial(Point::ZERO, 1.0),
            Some(
                Affine::translate(center.to_vec2())
                    * Affine::scale_non_uniform(
                        (bounds.width / 2.0).max(f64::EPSILON),
                        (bounds.height / 2.0).max(f64::EPSILON),
                    ),
            ),
        ),
        GradientKind::Free => {
            let side = f64::from(crate::images::FREE_GRADIENT_SIDE);
            let place = Affine::translate((bounds.x, bounds.y))
                * Affine::scale_non_uniform(
                    (bounds.width / side).max(f64::EPSILON),
                    (bounds.height / side).max(f64::EPSILON),
                );
            let picture = peniko::ImageBrush::new(context.images.free_gradient(gradient));
            return (peniko::Brush::Image(picture), Some(place));
        }
        GradientKind::Angular => (
            peniko::Gradient::new_sweep(Point::ZERO, 0.0, std::f32::consts::TAU),
            Some(Affine::translate(center.to_vec2()) * Affine::rotate(angle)),
        ),
    };
    let stops: Vec<peniko::ColorStop> = gradient
        .stops
        .iter()
        .map(|stop| (stop.position as f32, color(stop.color)).into())
        .collect();
    (shape.with_stops(stops.as_slice()).into(), transform)
}

/// How many items at the start and at the end of two display lists are the
/// same, without counting any twice.
pub fn unchanged_ends(before: &[DrawItem], after: &[DrawItem]) -> (usize, usize) {
    let start = before.iter().zip(after).take_while(|(a, b)| a == b).count();
    let room = before.len().min(after.len()) - start;
    let end = before
        .iter()
        .rev()
        .zip(after.iter().rev())
        .take(room)
        .take_while(|(a, b)| a == b)
        .count();
    (start, end)
}

/// Build the Vello scene of a page. The page background is not included; pass
/// it as the render base color. `selection` adds an outline around one node.
pub fn page_scene(
    page: &Page,
    view: ViewTransform,
    overlay: &CanvasOverlay,
    assets: &std::collections::BTreeMap<designer_core::AssetId, designer_core::ImageAsset>,
    context: &mut crate::RenderContext,
) -> Scene {
    context.keep_images(assets);
    let mut scene = items_scene(&display_list(page), view, assets, context);
    draw_overlay(&mut scene, page, view, overlay);
    scene
}

/// The Vello scene of some consecutive items of a display list.
pub fn items_scene(
    items: &[DrawItem],
    view: ViewTransform,
    assets: &std::collections::BTreeMap<designer_core::AssetId, designer_core::ImageAsset>,
    context: &mut crate::RenderContext,
) -> Scene {
    let mut scene = Scene::new();
    let transform = view.affine();
    // Consecutive items share their open clips. Opening every ancestor again for
    // each item overflowed the GPU buffers and left large pages blank.
    let mut open: Vec<Rect> = Vec::new();
    for item in items {
        let shared = open
            .iter()
            .zip(&item.clips)
            .take_while(|(open, wanted)| open == wanted)
            .count();
        for _ in open.drain(shared..) {
            scene.pop_layer();
        }
        for clip in &item.clips[shared..] {
            scene.push_clip_layer(
                Fill::NonZero,
                transform,
                &vello::kurbo::Rect::new(clip.x, clip.y, clip.x + clip.width, clip.y + clip.height),
            );
            open.push(*clip);
        }
        let outline = outline(&item.shape, item.bounds);
        if let Some(width) = item.stroke_width {
            // Round joins everywhere and round caps on open paths.
            let mut stroke = Stroke::new(width).with_join(Join::Round);
            if matches!(&item.shape, Shape::Path(path) if !path.closed) {
                stroke = stroke.with_caps(Cap::Round);
            }
            scene.stroke(&stroke, transform, color(item.fill), None, &outline);
        } else if let Shape::Image { asset, scale_mode } = &item.shape {
            scene.push_layer(
                Fill::NonZero,
                peniko::BlendMode::default(),
                f32::from(item.fill.a) / 255.0,
                transform,
                &outline,
            );
            if let Some(image) = assets
                .get(asset)
                .and_then(|data| context.images.get(asset, data))
            {
                let rect =
                    crate::images::placement(item.bounds, image.width, image.height, *scale_mode);
                let placement = Affine::translate((rect.x, rect.y))
                    * Affine::scale_non_uniform(
                        rect.width / f64::from(image.width),
                        rect.height / f64::from(image.height),
                    );
                scene.draw_image(&image, transform * placement);
            } else {
                scene.fill(
                    Fill::NonZero,
                    transform,
                    peniko::Color::from_rgb8(225, 225, 225),
                    None,
                    &outline,
                );
                let b = item.bounds;
                for line in [
                    vello::kurbo::Line::new((b.x, b.y), (b.x + b.width, b.y + b.height)),
                    vello::kurbo::Line::new((b.x + b.width, b.y), (b.x, b.y + b.height)),
                ] {
                    scene.stroke(
                        &Stroke::new(1.0),
                        transform,
                        peniko::Color::from_rgb8(150, 150, 150),
                        None,
                        &line,
                    );
                }
            }
            scene.pop_layer();
        } else if let Shape::Text { content, style } = &item.shape {
            // Glyphs are placed from the corner of the box.
            let own = Rect::new(0.0, 0.0, item.bounds.width, item.bounds.height);
            let (brush, brush_transform) = brush(item, own, context);
            crate::text::draw(
                &mut scene,
                context,
                content,
                style,
                item.bounds,
                transform,
                (&brush, brush_transform),
            );
        } else {
            let (brush, brush_transform) = brush(item, item.bounds, context);
            scene.fill(Fill::NonZero, transform, &brush, brush_transform, &outline);
        }
    }
    for _ in open {
        scene.pop_layer();
    }
    scene
}

/// Add the selection and the other marks that are not part of the page.
pub fn draw_overlay(scene: &mut Scene, page: &Page, view: ViewTransform, overlay: &CanvasOverlay) {
    let transform = view.affine();
    // Drawn in target pixels so outlines keep their width at any zoom.
    let screen_rect = |bounds: Rect| {
        let left = bounds.x * view.scale + view.offset_x;
        let top = bounds.y * view.scale + view.offset_y;
        vello::kurbo::Rect::new(
            left,
            top,
            left + bounds.width * view.scale,
            top + bounds.height * view.scale,
        )
    };
    let [r, g, b] = overlay_tokens::SELECTION;
    for bounds in overlay
        .selection
        .iter()
        .chain(&overlay.others)
        .filter_map(|id| absolute_bounds(page, *id))
    {
        scene.stroke(
            &Stroke::new(overlay_tokens::SELECTION_WIDTH),
            Affine::IDENTITY,
            peniko::Color::from_rgb8(r, g, b),
            None,
            &screen_rect(bounds),
        );
    }
    if let Some(area) = overlay.handles {
        let area = screen_rect(area);
        let ink = peniko::Color::from_rgb8(r, g, b);
        if !overlay.others.is_empty() {
            let line = Stroke::new(overlay_tokens::HANDLE_WIDTH);
            scene.stroke(&line, Affine::IDENTITY, ink, None, &area);
        }
        for (x, y) in [
            (area.x0, area.y0),
            (area.x1, area.y0),
            (area.x0, area.y1),
            (area.x1, area.y1),
        ] {
            let half = overlay_tokens::RESIZE / 2.0;
            let square = vello::kurbo::Rect::new(x - half, y - half, x + half, y + half);
            let white = peniko::Color::WHITE;
            scene.fill(Fill::NonZero, Affine::IDENTITY, white, None, &square);
            let line = Stroke::new(overlay_tokens::HANDLE_WIDTH * 1.5);
            scene.stroke(&line, Affine::IDENTITY, ink, None, &square);
        }
    }
    let [guide_r, guide_g, guide_b] = overlay_tokens::GUIDE;
    for (from, to) in &overlay.guides {
        scene.stroke(
            &Stroke::new(overlay_tokens::HANDLE_WIDTH),
            Affine::IDENTITY,
            peniko::Color::from_rgb8(guide_r, guide_g, guide_b),
            None,
            &vello::kurbo::Line::new(view.to_screen(from.0, from.1), view.to_screen(to.0, to.1)),
        );
    }
    if let Some(area) = overlay.selection_box {
        let area = screen_rect(area);
        scene.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            peniko::Color::from_rgba8(r, g, b, 40),
            None,
            &area,
        );
        scene.stroke(
            &Stroke::new(overlay_tokens::HANDLE_WIDTH),
            Affine::IDENTITY,
            peniko::Color::from_rgb8(r, g, b),
            None,
            &area,
        );
    }
    let ink = peniko::Color::from_rgb8(r, g, b);
    let page_rect = |r: &Rect| vello::kurbo::Rect::new(r.x, r.y, r.x + r.width, r.y + r.height);
    for selected in &overlay.text_selection {
        scene.fill(
            Fill::NonZero,
            transform,
            peniko::Color::from_rgba8(r, g, b, 90),
            None,
            &page_rect(selected),
        );
    }
    if let Some(caret) = &overlay.text_caret {
        // At least one target pixel wide at any zoom.
        let mut caret = *caret;
        caret.width = caret.width.max(1.5 / view.scale);
        scene.fill(Fill::NonZero, transform, ink, None, &page_rect(&caret));
    }
    if let Some((path, bounds)) = &overlay.pen {
        scene.stroke(
            &Stroke::new(overlay_tokens::SELECTION_WIDTH / view.scale),
            transform,
            ink,
            None,
            &vello_path(path, *bounds),
        );
    }
    for (i, (anchor, incoming, outgoing)) in overlay.anchors.iter().enumerate() {
        let p = view.to_screen(anchor.x, anchor.y);
        for h in [incoming, outgoing].into_iter().flatten() {
            let h = view.to_screen(h.x, h.y);
            scene.stroke(
                &Stroke::new(overlay_tokens::HANDLE_WIDTH),
                Affine::IDENTITY,
                ink,
                None,
                &vello::kurbo::Line::new(p, h),
            );
            scene.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                ink,
                None,
                &vello::kurbo::Circle::new(h, overlay_tokens::HANDLE),
            );
        }
        let size = overlay_tokens::ANCHOR * if i == 0 && overlay.closing { 1.5 } else { 1.0 };
        scene.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            ink,
            None,
            &vello::kurbo::Rect::new(p.0 - size, p.1 - size, p.0 + size, p.1 + size),
        );
    }
}
