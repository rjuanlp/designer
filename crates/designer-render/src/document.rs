//! Turns a document page into a flat display list and a Vello scene.
//!
//! The display list is pure data, so paint order, visibility and transforms
//! can be tested without a GPU.

use crate::effects::{Effects, Picture};
use designer_core::{
    Color, Gradient, GradientKind, Node, NodeId, NodeKind, Page, PathData, PathSegment, Placement,
    Rect, StrokeSides, Turn,
};
use vello::{
    Scene,
    kurbo::{
        Affine, BezPath, Cap, Ellipse, Join, PathEl, Point, RoundedRect, Shape as KurboShape,
        Stroke,
    },
    peniko::{self, Fill},
};

/// Covers everything but one node, to look at it alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Veil {
    /// The node that is left uncovered.
    pub node: NodeId,
    /// Color that covers the rest.
    pub color: designer_core::Color,
}

/// Canvas adornments in document coordinates.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CanvasOverlay {
    /// What dims the page around a node.
    pub veil: Option<Veil>,
    /// Selected node.
    pub selection: Option<NodeId>,
    /// The other nodes selected with it.
    pub others: Vec<NodeId>,
    /// Rectangle with handles at its corners.
    pub handles: Option<Placement>,
    /// How far something is being turned.
    pub dial: Option<Dial>,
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
    /// Curves a layer follows, each with its ends and handles, in page
    /// coordinates.
    pub route: Vec<[(f64, f64); 4]>,
    /// Points in the middle of them, to bend them.
    pub route_middles: Vec<(f64, f64)>,
    /// Draft geometry and its document bounds.
    pub pen: Option<(PathData, Rect)>,
    /// Highlight the first anchor as a closing target.
    pub closing: bool,
    /// Caret of the text being edited, in page coordinates.
    pub text_caret: Option<Rect>,
    /// Selected ranges of the text being edited, in page coordinates.
    pub text_selection: Vec<Rect>,
    /// Takes the anchors, the draft, the caret and the selected text to where
    /// they are seen, when the layer being edited is turned.
    pub turn: Turn,
}

/// A circle with marks that tells how turned something is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dial {
    /// What it turns around, in page coordinates.
    pub center: (f64, f64),
    /// Degrees from straight up, clockwise.
    pub angle: f64,
    /// Radius in units of the page.
    pub radius: f64,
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
        /// Corner radius.
        corner_radius: f64,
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
    /// The shadow of a box: the item bounds, blurred.
    BoxShadow {
        /// Corner radius of the bounds.
        corner_radius: f64,
        /// Standard deviation of the blur.
        deviation: f64,
        /// The box that casts it, and its corner radius.
        caster: Rect,
        /// Corner radius of the box that casts it.
        caster_radius: f64,
        /// Where it shows around that box.
        place: ShadowPlace,
    },
    /// A shadow or blur worked out from other items.
    Effect {
        /// What it is made of.
        picture: std::sync::Arc<Picture>,
        /// Shape and bounds it is limited to.
        within: Option<Box<(Shape, Rect)>>,
    },
}

/// Where a shadow shows around the box that casts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShadowPlace {
    /// Everywhere, as the box covers its part.
    Behind,
    /// Only out of the box, which is see-through.
    Around,
    /// In the box, coming from its edges.
    Inside,
}

/// The area a clipping frame lets through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clip {
    /// Bounds in page coordinates, before it turns.
    pub bounds: Rect,
    /// Corner radius.
    pub corner_radius: f64,
    /// Takes it to where it is seen.
    pub turn: Turn,
}

/// One filled shape in page coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawItem {
    /// Ancestor frame clips in page coordinates, outermost first.
    pub clips: Vec<Clip>,
    /// The node that produced the item.
    pub node: NodeId,
    /// Bounds in page coordinates, before it turns.
    pub bounds: Rect,
    /// Takes the item, straight, to where it is seen.
    pub turn: Turn,
    /// Geometry.
    pub shape: Shape,
    /// Fill color; the first one of a gradient.
    pub fill: Color,
    /// Gradient painted instead of the color.
    pub gradient: Option<Gradient>,
    /// Outline width when this item paints a stroke instead of a fill.
    pub stroke_width: Option<f64>,
    /// Sides that have the stroke, of a rectangle.
    pub stroke_sides: StrokeSides,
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
        // The limits of each program are narrower; these keep it a number.
        self.scale = scale.clamp(1.0e-4, 4096.0);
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

    pub(crate) fn affine(&self) -> Affine {
        Affine::translate((self.offset_x, self.offset_y)) * Affine::scale(self.scale)
    }
}

impl Clip {
    /// The straight rectangle around what it lets through.
    pub fn around(&self) -> Rect {
        self.turn.around(self.bounds)
    }

    /// Its outline, where it is seen.
    pub(crate) fn outline(&self) -> BezPath {
        let shape = Shape::Rectangle {
            corner_radius: self.corner_radius,
        };
        turned(self.turn, outline(&shape, self.bounds))
    }
}

pub(crate) fn affine(turn: Turn) -> Affine {
    Affine::new(turn.matrix())
}

pub(crate) fn turned(turn: Turn, path: BezPath) -> BezPath {
    if turn.is_none() {
        path
    } else {
        affine(turn) * path
    }
}

impl DrawItem {
    /// The same item once all of it, with its clips, turns.
    pub(crate) fn turned(mut self, turn: &Turn) -> Self {
        if !turn.is_none() {
            self.turn = turn.after(&self.turn);
            for clip in &mut self.clips {
                clip.turn = turn.after(&clip.turn);
            }
        }
        self
    }

    /// The same item in another place.
    pub(crate) fn translated(&self, x: f64, y: f64) -> Self {
        let mut item = self.clone();
        item.bounds = item.bounds.translated(x, y);
        item.turn = item.turn.translated(x, y);
        for clip in &mut item.clips {
            clip.bounds = clip.bounds.translated(x, y);
            clip.turn = clip.turn.translated(x, y);
        }
        match &mut item.shape {
            Shape::BoxShadow { caster, .. } => *caster = caster.translated(x, y),
            Shape::Effect {
                within: Some(within),
                ..
            } => within.1 = within.1.translated(x, y),
            _ => {}
        }
        item
    }
}

pub(crate) fn shape_of(node: &Node) -> Option<Shape> {
    match &node.kind {
        NodeKind::Frame { corner_radius, .. } | NodeKind::Rectangle { corner_radius } => {
            Some(Shape::Rectangle {
                corner_radius: *corner_radius,
            })
        }
        NodeKind::Ellipse => Some(Shape::Ellipse),
        NodeKind::Path { path } => Some(Shape::Path(path.clone())),
        NodeKind::Image {
            asset,
            scale_mode,
            corner_radius,
        } => Some(Shape::Image {
            asset: asset.clone(),
            scale_mode: *scale_mode,
            corner_radius: *corner_radius,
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
pub(crate) fn paint_with_opacity(node: &Node, opacity: f64) -> Option<(Color, Option<Gradient>)> {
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

/// Add what a node and its descendants paint. `base` is the color behind
/// everything, if there is any. With `seen`, what paints nothing in that part
/// of the page may be left out.
#[allow(clippy::too_many_arguments)]
pub(crate) fn collect(
    node: &Node,
    parent: Placement,
    inherited_opacity: f64,
    base: Option<Color>,
    seen: Option<Rect>,
    clips: &mut Vec<Clip>,
    items: &mut Vec<DrawItem>,
) {
    if !node.visible {
        return;
    }
    let opacity = inherited_opacity * node.opacity;
    if opacity == 0.0 {
        return;
    }
    let place = parent.child(node);
    let (bounds, turn) = (place.area, place.turn());
    // Most layers have none, and this runs for every one.
    let effects = (!node.effects.is_empty()).then(|| Effects::new(node, bounds, turn, opacity));
    if let Some(effects) = &effects {
        if let Some(item) = effects.blurred(clips) {
            items.push(item);
            return;
        }
        effects.behind(base, clips, items);
    }
    let shown =
        seen.is_none_or(|seen| crate::visible::may_show(node, bounds, turn.undo().around(seen)));
    let paint = if !shown {
        None
    } else if matches!(node.kind, NodeKind::Image { .. }) {
        fill_with_opacity(Color::rgb(255, 255, 255), opacity).map(|fill| (fill, None))
    } else {
        paint_with_opacity(node, opacity)
    };
    if let Some((fill, gradient)) = paint
        && let Some(shape) = shape_of(node)
    {
        items.push(DrawItem {
            clips: clips.clone(),
            node: node.id,
            bounds,
            turn,
            shape,
            fill,
            gradient,
            stroke_width: None,
            stroke_sides: StrokeSides::default(),
        });
    }
    if let Some(effects) = &effects {
        effects.over(true, clips, items);
    }
    let clipping = matches!(
        node.kind,
        NodeKind::Frame {
            clips_content: true,
            ..
        }
    );
    if clipping {
        clips.push(Clip {
            bounds,
            corner_radius: node.kind.corner_radius().unwrap_or(0.0),
            turn,
        });
    }
    // A frame that clips shows nothing out of its box.
    let within = match seen {
        Some(seen) if clipping => crate::effects::common(seen, turn.around(bounds)).map(Some),
        seen => Some(seen),
    };
    if let Some(seen) = within {
        for child in &node.children {
            collect(child, place, opacity, base, seen, clips, items);
        }
    }
    if clipping {
        clips.pop();
    }
    if let Some(effects) = &effects {
        effects.over(false, clips, items);
    }
    // Borders follow children and use only ancestor clips.
    if shown
        && let (Some(shape), Some(stroke)) = (shape_of(node), node.stroke)
        && !matches!(shape, Shape::Text { .. })
        && let Some(fill) = fill_with_opacity(stroke.color, opacity)
    {
        let (shape, bounds) = stroked(shape, bounds, &stroke);
        items.push(DrawItem {
            clips: clips.clone(),
            node: node.id,
            bounds,
            turn,
            shape,
            fill,
            gradient: None,
            stroke_width: Some(stroke.width),
            stroke_sides: stroke.sides,
        });
    }
}

/// The outline a stroke follows: the shape's, moved in or out by the alignment.
fn stroked(shape: Shape, bounds: Rect, stroke: &designer_core::Stroke) -> (Shape, Rect) {
    let shape = match shape {
        Shape::Image { corner_radius, .. } => Shape::Rectangle { corner_radius },
        shape => shape,
    };
    // Never past the middle of a thin shape.
    let offset = stroke
        .align
        .offset(stroke.width)
        .max(-bounds.width.min(bounds.height) / 2.0);
    if offset == 0.0 || matches!(shape, Shape::Path(_)) {
        return (shape, bounds);
    }
    let bounds = Rect::new(
        bounds.x - offset,
        bounds.y - offset,
        bounds.width + 2.0 * offset,
        bounds.height + 2.0 * offset,
    );
    let shape = match shape {
        Shape::Rectangle { corner_radius } if corner_radius > 0.0 => Shape::Rectangle {
            corner_radius: (corner_radius + offset).max(0.0),
        },
        shape => shape,
    };
    (shape, bounds)
}

/// The lines of a rectangle's stroke on only some of its sides. A rounded
/// corner is drawn when both of its sides are.
fn side_lines(bounds: Rect, radius: f64, sides: StrokeSides) -> BezPath {
    /// Distance of the control points that make a quarter of a circle.
    const ROUND: f64 = 0.552_284_749_830_793_6;
    let (x0, y0) = (bounds.x, bounds.y);
    let (x1, y1) = (x0 + bounds.width, y0 + bounds.height);
    let r = radius.min(bounds.width.min(bounds.height) / 2.0).max(0.0);
    // Clockwise from the top: whether it shows, its ends and the corner after.
    let ring = [
        (sides.top, (x0 + r, y0), (x1 - r, y0), (x1, y0)),
        (sides.right, (x1, y0 + r), (x1, y1 - r), (x1, y1)),
        (sides.bottom, (x1 - r, y1), (x0 + r, y1), (x0, y1)),
        (sides.left, (x0, y1 - r), (x0, y0 + r), (x0, y0)),
    ];
    let mut path = BezPath::new();
    for (index, (shown, from, to, corner)) in ring.iter().enumerate() {
        if !shown {
            continue;
        }
        path.move_to(*from);
        path.line_to(*to);
        let (next_shown, next, ..) = ring[(index + 1) % 4];
        if next_shown && r > 0.0 {
            let toward = |end: (f64, f64)| {
                (
                    end.0 + (corner.0 - end.0) * ROUND,
                    end.1 + (corner.1 - end.1) * ROUND,
                )
            };
            path.curve_to(toward(*to), toward(next), next);
        }
    }
    path
}

/// Visible, filled shapes of a page in paint order (later items on top).
///
/// Hidden nodes hide their whole subtree. Child bounds are relative to the
/// parent's origin.
pub fn display_list(page: &Page) -> Vec<DrawItem> {
    let mut items = Vec::new();
    let base = Some(page.background);
    for node in &page.nodes {
        let clips = &mut Vec::new();
        collect(node, Placement::PAGE, 1.0, base, None, clips, &mut items);
    }
    items
}

/// How far a veil reaches around its node, in target pixels.
const VEIL_REACH: f64 = 60_000.0;

/// The straight rectangle around a node in page coordinates, whether or not it
/// is visible. [`Page::placement`] says how turned it is.
pub fn absolute_bounds(page: &Page, id: NodeId) -> Option<Rect> {
    Some(page.placement(id)?.around())
}

fn vello_path(path: &PathData, bounds: Rect) -> BezPath {
    let point = |point: designer_core::PathPoint| {
        (
            bounds.x + point.x * bounds.width,
            bounds.y + point.y * bounds.height,
        )
    };
    let mut result = BezPath::new();
    for (start, segments, closed) in path.contours() {
        result.move_to(point(start));
        for segment in segments {
            match *segment {
                PathSegment::LineTo { end } => result.line_to(point(end)),
                PathSegment::CubicTo {
                    control1,
                    control2,
                    end,
                } => result.curve_to(point(control1), point(control2), point(end)),
            }
        }
        if closed {
            result.close_path();
        }
    }
    result
}

pub(crate) fn outline(shape: &Shape, bounds: Rect) -> BezPath {
    let Rect {
        x,
        y,
        width,
        height,
    } = bounds;
    match shape {
        Shape::Text { .. } | Shape::BoxShadow { .. } | Shape::Effect { .. } => {
            vello::kurbo::Rect::new(x, y, x + width, y + height).to_path(0.01)
        }
        Shape::Rectangle { corner_radius } | Shape::Image { corner_radius, .. }
            if *corner_radius == 0.0 =>
        {
            vello::kurbo::Rect::new(x, y, x + width, y + height).to_path(0.01)
        }
        Shape::Rectangle { corner_radius } | Shape::Image { corner_radius, .. } => {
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

/// The outline a stroke is drawn on, already moved by its alignment.
pub(crate) fn stroke_outline(shape: &Shape, bounds: Rect, sides: StrokeSides) -> BezPath {
    match shape {
        Shape::Rectangle { corner_radius } if !sides.is_all() => {
            side_lines(bounds, *corner_radius, sides)
        }
        _ => outline(shape, bounds),
    }
}

pub(crate) fn shape_rule(shape: &Shape) -> Fill {
    match shape {
        Shape::Path(path) if path.even_odd => Fill::EvenOdd,
        _ => Fill::NonZero,
    }
}

fn outline_hit(path: &BezPath, x: f64, y: f64, radius: f64) -> bool {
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
        Shape::Rectangle { .. }
        | Shape::Image { .. }
        | Shape::Text { .. }
        | Shape::BoxShadow { .. }
        | Shape::Effect { .. } => inside,
        Shape::Ellipse => {
            let (radius_x, radius_y) = (bounds.width / 2.0, bounds.height / 2.0);
            if !inside || radius_x <= 0.0 || radius_y <= 0.0 {
                return false;
            }
            let dx = (x - bounds.x - radius_x) / radius_x;
            let dy = (y - bounds.y - radius_y) / radius_y;
            dx * dx + dy * dy <= 1.0
        }
        Shape::Path(path) => {
            let point = Point::new(x, y);
            let path = vello_path(path, bounds);
            match shape_rule(shape) {
                Fill::EvenOdd => path.winding(point) % 2 != 0,
                Fill::NonZero => path.winding(point) != 0,
            }
        }
    }
}

fn hit(
    node: &Node,
    parent: Placement,
    inherited_opacity: f64,
    point: (f64, f64),
    reach: f64,
) -> Option<NodeId> {
    if !node.visible || node.locked {
        return None;
    }
    let opacity = inherited_opacity * node.opacity;
    if opacity == 0.0 {
        return None;
    }
    let place = parent.child(node);
    let bounds = place.area;
    // Where the point is for the layer as if it were straight.
    let (x, y) = place.turn().undo().apply(point);
    let stroke_hit = shape_of(node).is_some_and(|shape| {
        !matches!(shape, Shape::Text { .. })
            && node.stroke.is_some_and(|stroke| {
                fill_with_opacity(stroke.color, opacity).is_some() && {
                    let (shape, bounds) = stroked(shape, bounds, &stroke);
                    let outline = stroke_outline(&shape, bounds, stroke.sides);
                    // A line is hard to press; the border of what is filled
                    // would take what is inside it.
                    let line = paint_with_opacity(node, opacity).is_none();
                    let reach = if line { reach } else { 0.0 };
                    outline_hit(&outline, x, y, (stroke.width / 2.0).max(reach))
                }
            })
    });
    // The border is painted over children and outside the frame's own clip.
    if stroke_hit {
        return Some(node.id);
    }
    let clipped = matches!(
        node.kind,
        NodeKind::Frame {
            clips_content: true,
            ..
        }
    ) && !contains(&Shape::Rectangle { corner_radius: 0.0 }, bounds, x, y);
    let child = if clipped {
        None
    } else {
        node.children
            .iter()
            .rev()
            .find_map(|child| hit(child, place, opacity, point, reach))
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
    hit_near(page, x, y, 0.0)
}

/// Like [`hit_test`], but a line with nothing inside it is also hit from this
/// far away, in page units.
pub fn hit_near(page: &Page, x: f64, y: f64, reach: f64) -> Option<NodeId> {
    page.nodes
        .iter()
        .rev()
        .find_map(|node| hit(node, Placement::PAGE, 1.0, (x, y), reach))
}

/// Smallest rectangle containing every top-level node, if the page has any.
pub fn content_bounds(page: &Page) -> Option<Rect> {
    let mut nodes = (page.nodes.iter()).map(|node| Placement::PAGE.child(node).around());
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

pub(crate) fn color(color: Color) -> peniko::Color {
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
    // Vello takes the first color as if it were at the start.
    let start = gradient.stops.first().filter(|stop| stop.position > 0.0);
    let start = start.map(|stop| (0.0, color(stop.color)).into());
    let stops =
        (gradient.stops.iter()).map(|stop| (stop.position as f32, color(stop.color)).into());
    let stops: Vec<peniko::ColorStop> = start.into_iter().chain(stops).collect();
    let brush = (shape.with_stops(stops.as_slice()))
        // As SVG and Figma do, a color does not darken towards a clear one.
        .with_interpolation_alpha_space(peniko::InterpolationAlphaSpace::Unpremultiplied);
    (brush.into(), transform)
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
    let everywhere = (u32::MAX, u32::MAX);
    let mut scene = items_scene(&display_list(page), view, everywhere, assets, context);
    draw_overlay(&mut scene, page, view, overlay);
    scene
}

/// An empty scene. Every one the canvas draws has to start here.
///
/// Vello 0.12 drops the texture with the pictures when it draws a scene of
/// only plain colors, but still takes them as uploaded, so no picture shows
/// from then on. A gradient with no size prevents it.
pub(crate) fn new_scene() -> Scene {
    let mut scene = Scene::new();
    let gradient = peniko::Gradient::new_linear((0.0, 0.0), (1.0, 0.0))
        .with_stops([peniko::Color::BLACK, peniko::Color::WHITE]);
    let nowhere = vello::kurbo::Rect::new(-2.0, -2.0, -2.0, -1.0);
    let place = Affine::IDENTITY;
    scene.fill(Fill::NonZero, place, &gradient, None, &nowhere);
    scene
}

fn box_shadow(scene: &mut Scene, item: &DrawItem, transform: Affine) {
    let Shape::BoxShadow {
        corner_radius,
        deviation,
        caster,
        caster_radius,
        place,
    } = &item.shape
    else {
        return;
    };
    let b = item.bounds;
    // Vello looks at the corner of each pixel here, instead of its center.
    let half = {
        let undo = transform.inverse();
        undo * Point::new(0.5, 0.5) - undo * Point::ZERO
    };
    let shadow = vello::kurbo::Rect::new(b.x, b.y, b.x + b.width, b.y + b.height) - half;
    let ink = color(item.fill);
    let caster = outline(
        &Shape::Rectangle {
            corner_radius: *caster_radius,
        },
        *caster,
    );
    let reach = 3.0 * deviation;
    // Vello 0.12 blurs less than it is asked to, by the square root of two,
    // and does not support no blur at all.
    let deviation = deviation.max(0.05) * std::f64::consts::SQRT_2;
    match place {
        ShadowPlace::Behind => {
            let area = shadow.inflate(reach, reach);
            scene.draw_blurred_rounded_rect_in(
                &area,
                transform,
                shadow,
                ink,
                *corner_radius,
                deviation,
                false,
            );
        }
        ShadowPlace::Around => {
            let area = shadow.inflate(reach, reach);
            let mut around = area
                .union(vello::kurbo::Shape::bounding_box(&caster))
                .to_path(0.01);
            around.extend(caster.reverse_subpaths());
            scene.push_clip_layer(Fill::NonZero, transform, &around);
            scene.draw_blurred_rounded_rect_in(
                &area,
                transform,
                shadow,
                ink,
                *corner_radius,
                deviation,
                false,
            );
            scene.pop_layer();
        }
        ShadowPlace::Inside if b.width > 0.0 && b.height > 0.0 => {
            scene.draw_blurred_rounded_rect_in(
                &caster,
                transform,
                shadow,
                ink,
                *corner_radius,
                deviation,
                true,
            );
        }
        // The shadow of every side covers the whole box.
        ShadowPlace::Inside => scene.fill(Fill::NonZero, transform, ink, None, &caster),
    }
}

/// The Vello scene of some consecutive items of a display list, for a target
/// of a size in pixels.
pub fn items_scene(
    items: &[DrawItem],
    view: ViewTransform,
    size: (u32, u32),
    assets: &std::collections::BTreeMap<designer_core::AssetId, designer_core::ImageAsset>,
    context: &mut crate::RenderContext,
) -> Scene {
    let mut scene = new_scene();
    context.images.start_scene(items, view, size, assets);
    add_items(&mut scene, items, view, size, assets, context);
    scene
}

fn add_items(
    scene: &mut Scene,
    items: &[DrawItem],
    view: ViewTransform,
    size: (u32, u32),
    assets: &std::collections::BTreeMap<designer_core::AssetId, designer_core::ImageAsset>,
    context: &mut crate::RenderContext,
) {
    let straight = view.affine();
    // Consecutive items share their open clips. Opening every ancestor again for
    // each item overflowed the GPU buffers and left large pages blank.
    let mut open: Vec<Clip> = Vec::new();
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
            scene.push_clip_layer(Fill::NonZero, straight, &clip.outline());
            open.push(*clip);
        }
        let transform = straight * affine(item.turn);
        match &item.shape {
            Shape::BoxShadow { .. } => {
                box_shadow(scene, item, transform);
                continue;
            }
            Shape::Effect { picture, within } => {
                match context.effects.image(picture) {
                    Some((image, scale)) => {
                        let limit = within
                            .as_deref()
                            .unwrap_or(&(item.shape.clone(), item.bounds))
                            .clone();
                        scene.push_layer(
                            shape_rule(&limit.0),
                            peniko::BlendMode::default(),
                            f32::from(item.fill.a) / 255.0,
                            transform,
                            &outline(&limit.0, limit.1),
                        );
                        let place = Affine::translate((item.bounds.x, item.bounds.y))
                            * Affine::scale(1.0 / scale);
                        scene.draw_image(&image, transform * place);
                        scene.pop_layer();
                    }
                    // Without a GPU the layer is shown in focus.
                    None => {
                        let plain = crate::effects::plain(std::slice::from_ref(item));
                        add_items(scene, &plain, view, size, assets, context);
                    }
                }
                continue;
            }
            _ => {}
        }
        let outline = if item.stroke_width.is_some() {
            stroke_outline(&item.shape, item.bounds, item.stroke_sides)
        } else {
            outline(&item.shape, item.bounds)
        };
        if let Some(width) = item.stroke_width {
            // Round joins everywhere and round caps on open paths.
            let mut stroke = Stroke::new(width).with_join(Join::Round);
            match &item.shape {
                Shape::Path(path) if path.contours().any(|(.., closed)| !closed) => {
                    stroke = stroke.with_caps(Cap::Round);
                }
                // Sharp corners where two of the sides meet.
                Shape::Rectangle { corner_radius } if *corner_radius == 0.0 => {
                    stroke = stroke.with_caps(Cap::Square);
                }
                _ => {}
            }
            scene.stroke(&stroke, transform, color(item.fill), None, &outline);
        } else if let Shape::Image { .. } = &item.shape {
            scene.push_layer(
                Fill::NonZero,
                peniko::BlendMode::default(),
                f32::from(item.fill.a) / 255.0,
                transform,
                &outline,
            );
            if !context.images.draw(scene, item, view, size, assets) {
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
                scene,
                context,
                content,
                style,
                item.bounds,
                transform,
                (&brush, brush_transform),
            );
        } else {
            let (brush, brush_transform) = brush(item, item.bounds, context);
            let rule = shape_rule(&item.shape);
            scene.fill(rule, transform, &brush, brush_transform, &outline);
        }
    }
    for _ in open {
        scene.pop_layer();
    }
}

/// A scene with only the selection and the other marks.
pub fn overlay_scene(page: &Page, view: ViewTransform, overlay: &CanvasOverlay) -> Scene {
    let mut scene = new_scene();
    draw_overlay(&mut scene, page, view, overlay);
    scene
}

/// Degrees between two marks of a dial.
pub const DIAL_STEP: f64 = 15.0;

fn draw_dial(scene: &mut Scene, view: ViewTransform, dial: &Dial, ink: peniko::Color) {
    let center = Point::from(view.to_screen(dial.center.0, dial.center.1));
    let place = Affine::translate(center.to_vec2());
    let line = |width: f64| Stroke::new(width).with_caps(Cap::Round);
    let up = -std::f64::consts::FRAC_PI_2;
    let at = |degrees: f64, radius: f64| {
        Point::ZERO + vello::kurbo::Vec2::from_angle(degrees.to_radians() + up) * radius
    };
    let radius = dial.radius * view.scale;
    // From straight to where it is.
    if dial.angle != 0.0 {
        let sweep = dial.angle.to_radians();
        let arc = vello::kurbo::Arc::new(Point::ZERO, (radius, radius), up, sweep, 0.0);
        let mut piece = BezPath::new();
        piece.move_to(Point::ZERO);
        piece.line_to(at(0.0, radius));
        piece.extend(arc.append_iter(0.1));
        piece.close_path();
        scene.fill(Fill::NonZero, place, ink.multiply_alpha(0.14), None, &piece);
        scene.stroke(&line(3.0), place, ink, None, &arc.to_path(0.1));
    }
    let faint = ink.multiply_alpha(0.45);
    let circle = vello::kurbo::Circle::new(Point::ZERO, radius);
    scene.stroke(&line(1.0), place, faint, None, &circle);
    for mark in 0..(360.0 / DIAL_STEP) as u32 {
        let length = match mark {
            mark if mark % 6 == 0 => 9.0,
            mark if mark % 3 == 0 => 6.0,
            _ => 3.5,
        };
        let degrees = f64::from(mark) * DIAL_STEP;
        // The mark it stops at stands out.
        let here = (degrees - dial.angle).rem_euclid(360.0) == 0.0;
        let (width, color) = if here { (2.5, ink) } else { (1.25, faint) };
        let mark = vello::kurbo::Line::new(at(degrees, radius - length), at(degrees, radius));
        scene.stroke(&line(width), place, color, None, &mark);
    }
    for mark in [
        vello::kurbo::Line::new((-5.0, 0.0), (5.0, 0.0)),
        vello::kurbo::Line::new((0.0, -5.0), (0.0, 5.0)),
    ] {
        scene.stroke(&line(1.5), place, ink, None, &mark);
    }
    let stops = dial.angle.rem_euclid(DIAL_STEP) == 0.0;
    let knob = vello::kurbo::Circle::new(at(dial.angle, radius), if stops { 6.5 } else { 5.0 });
    let white = peniko::Color::WHITE;
    scene.fill(Fill::NonZero, place, white, None, &knob);
    scene.stroke(&line(2.5), place, ink, None, &knob);
}

/// Add the selection and the other marks that are not part of the page.
pub fn draw_overlay(scene: &mut Scene, page: &Page, view: ViewTransform, overlay: &CanvasOverlay) {
    let transform = view.affine() * affine(overlay.turn);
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
    // Turns what is drawn in target pixels.
    let spin = |turn: Turn| view.affine() * affine(turn) * view.affine().inverse();
    if let Some(veil) = overlay.veil
        && let Some(place) = page.placement(veil.node)
        && let Some(node) = page.node(veil.node)
    {
        let hole = screen_rect(place.area);
        let everything = hole.inflate(VEIL_REACH, VEIL_REACH);
        let mut path = everything.to_path(0.1);
        let radius = match node.kind {
            NodeKind::Frame { corner_radius, .. }
            | NodeKind::Rectangle { corner_radius }
            | NodeKind::Image { corner_radius, .. } => corner_radius * view.scale,
            _ => 0.0,
        };
        if matches!(node.kind, NodeKind::Ellipse) {
            path.extend(vello::kurbo::Ellipse::from_rect(hole).path_elements(0.1));
        } else {
            path.extend(hole.to_rounded_rect(radius).path_elements(0.1));
        }
        let color = veil.color;
        scene.fill(
            Fill::EvenOdd,
            spin(place.turn()),
            peniko::Color::from_rgba8(color.r, color.g, color.b, color.a),
            None,
            &path,
        );
    }
    let [r, g, b] = overlay_tokens::SELECTION;
    for place in overlay
        .selection
        .iter()
        .chain(&overlay.others)
        .filter_map(|id| page.placement(*id))
    {
        scene.stroke(
            &Stroke::new(overlay_tokens::SELECTION_WIDTH),
            spin(place.turn()),
            peniko::Color::from_rgb8(r, g, b),
            None,
            &screen_rect(place.area),
        );
    }
    if let Some(place) = overlay.handles {
        let (area, turned) = (screen_rect(place.area), spin(place.turn()));
        let ink = peniko::Color::from_rgb8(r, g, b);
        if !overlay.others.is_empty() {
            let line = Stroke::new(overlay_tokens::HANDLE_WIDTH);
            scene.stroke(&line, turned, ink, None, &area);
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
            scene.fill(Fill::NonZero, turned, white, None, &square);
            let line = Stroke::new(overlay_tokens::HANDLE_WIDTH * 1.5);
            scene.stroke(&line, turned, ink, None, &square);
        }
    }
    if let Some(dial) = &overlay.dial {
        draw_dial(scene, view, dial, peniko::Color::from_rgb8(r, g, b));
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
    for [a, b, c, d] in &overlay.route {
        let at = |(x, y): (f64, f64)| view.to_screen(x, y);
        let curve = vello::kurbo::CubicBez::new(at(*a), at(*b), at(*c), at(*d));
        // Seen over any color.
        let white = peniko::Color::from_rgba8(255, 255, 255, 170);
        for (width, color) in [(3.5, white), (1.5, ink)] {
            scene.stroke(&Stroke::new(width), Affine::IDENTITY, color, None, &curve);
        }
    }
    for (x, y) in &overlay.route_middles {
        let dot = vello::kurbo::Circle::new(view.to_screen(*x, *y), overlay_tokens::HANDLE + 1.0);
        let white = peniko::Color::WHITE;
        scene.fill(Fill::NonZero, Affine::IDENTITY, white, None, &dot);
        scene.stroke(&Stroke::new(1.5), Affine::IDENTITY, ink, None, &dot);
    }
    for (i, (anchor, incoming, outgoing)) in overlay.anchors.iter().enumerate() {
        let shown = |point: &designer_core::PathPoint| {
            let (x, y) = overlay.turn.apply((point.x, point.y));
            view.to_screen(x, y)
        };
        let p = shown(anchor);
        for h in [incoming, outgoing].into_iter().flatten() {
            let h = shown(h);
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
