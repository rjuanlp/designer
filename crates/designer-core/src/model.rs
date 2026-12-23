//! Typed document tree.

use std::{collections::HashSet, error::Error, fmt};

use crate::{AssetId, ImageAsset, ImageScaleMode, TextSizing, TextStyle};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::{animation::Animation, prototype::Prototype};

/// Maximum number of segments accepted in one path.
pub const MAX_PATH_SEGMENTS: usize = 512;

/// Identifier of a node, unique within a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NodeId(pub u64);

/// Identifier of a page, unique within a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PageId(pub u64);

/// An sRGB color with straight (non-premultiplied) alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Color {
    /// Red, 0 to 255.
    pub r: u8,
    /// Green, 0 to 255.
    pub g: u8,
    /// Blue, 0 to 255.
    pub b: u8,
    /// Opacity, 0 (transparent) to 255 (opaque).
    pub a: u8,
}

impl Color {
    /// An opaque color from its sRGB components.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Uppercase `#RRGGBB` notation, ignoring alpha.
    pub fn hex(&self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// Opacity as a whole percentage.
    pub fn opacity_percent(&self) -> u8 {
        ((u16::from(self.a) * 100 + 127) / 255) as u8
    }
}

/// An outline in document units.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    /// Outline color.
    pub color: Color,
    /// Finite width greater than zero and at most 1000.
    pub width: f64,
    /// Where the line sits on the outline of a frame, rectangle or ellipse.
    #[serde(default, skip_serializing_if = "StrokeAlign::is_center")]
    pub align: StrokeAlign,
    /// Which sides of a frame or rectangle have the line.
    #[serde(default, skip_serializing_if = "StrokeSides::is_all")]
    pub sides: StrokeSides,
}

/// Where a stroke sits relative to the outline. Paths are always centered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrokeAlign {
    /// Half on each side of the outline.
    #[default]
    Center,
    /// Entirely inside the bounds.
    Inside,
    /// Entirely outside the bounds.
    Outside,
}

impl StrokeAlign {
    fn is_center(&self) -> bool {
        *self == Self::Center
    }

    /// How far the middle of the line is moved out of the outline.
    pub fn offset(self, width: f64) -> f64 {
        match self {
            Self::Center => 0.0,
            Self::Inside => -width / 2.0,
            Self::Outside => width / 2.0,
        }
    }
}

/// Sides of a box that have a stroke.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrokeSides {
    /// Top side.
    pub top: bool,
    /// Right side.
    pub right: bool,
    /// Bottom side.
    pub bottom: bool,
    /// Left side.
    pub left: bool,
}

impl Default for StrokeSides {
    fn default() -> Self {
        Self::ALL
    }
}

impl StrokeSides {
    /// The line goes all around.
    pub const ALL: Self = Self {
        top: true,
        right: true,
        bottom: true,
        left: true,
    };

    /// Whether the line goes all around.
    pub fn is_all(&self) -> bool {
        *self == Self::ALL
    }
}

impl Stroke {
    /// Whether the stroke width is supported.
    pub fn is_valid(self) -> bool {
        self.width.is_finite()
            && self.width > 0.0
            && self.width <= 1000.0
            && (self.sides.top || self.sides.right || self.sides.bottom || self.sides.left)
    }
}

/// An axis-aligned rectangle in document units.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Width, never negative in a valid document.
    pub width: f64,
    /// Height, never negative in a valid document.
    pub height: f64,
}

impl Rect {
    /// A rectangle from its origin and size.
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// The same rectangle moved by an offset.
    pub fn translated(&self, dx: f64, dy: f64) -> Self {
        Self::new(self.x + dx, self.y + dy, self.width, self.height)
    }

    pub(crate) fn is_valid(&self) -> bool {
        [self.x, self.y, self.width, self.height]
            .iter()
            .all(|value| value.is_finite())
            && self.width >= 0.0
            && self.height >= 0.0
            && (self.x + self.width).is_finite()
            && (self.y + self.height).is_finite()
    }
}

/// A point in a path, normalized to its node's bounds.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PathPoint {
    /// Horizontal coordinate from 0 to 1.
    pub x: f64,
    /// Vertical coordinate from 0 to 1.
    pub y: f64,
}

impl PathPoint {
    fn is_valid(self) -> bool {
        (0.0..=1.0).contains(&self.x) && (0.0..=1.0).contains(&self.y)
    }

    /// Curves may bulge out of the bounds, so their control points can be
    /// outside, within reason.
    fn is_valid_control(self) -> bool {
        (-100.0..=101.0).contains(&self.x) && (-100.0..=101.0).contains(&self.y)
    }

    fn interpolate(self, other: Self, progress: f64) -> Self {
        Self {
            x: self.x + (other.x - self.x) * progress,
            y: self.y + (other.y - self.y) * progress,
        }
    }
}

/// One line or cubic segment following the path's starting point.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "segment", rename_all = "snake_case")]
pub enum PathSegment {
    /// Straight line to a point.
    LineTo {
        /// End point.
        end: PathPoint,
    },
    /// Cubic Bézier curve.
    CubicTo {
        /// First control point.
        control1: PathPoint,
        /// Second control point.
        control2: PathPoint,
        /// End point.
        end: PathPoint,
    },
}

impl PathSegment {
    fn is_valid(self) -> bool {
        match self {
            Self::LineTo { end } => end.is_valid(),
            Self::CubicTo {
                control1,
                control2,
                end,
            } => control1.is_valid_control() && control2.is_valid_control() && end.is_valid(),
        }
    }

    fn interpolate(self, other: Self, progress: f64) -> Option<Self> {
        match (self, other) {
            (Self::LineTo { end: from }, Self::LineTo { end: to }) => Some(Self::LineTo {
                end: from.interpolate(to, progress),
            }),
            (
                Self::CubicTo {
                    control1: from1,
                    control2: from2,
                    end: from_end,
                },
                Self::CubicTo {
                    control1: to1,
                    control2: to2,
                    end: to_end,
                },
            ) => Some(Self::CubicTo {
                control1: from1.interpolate(to1, progress),
                control2: from2.interpolate(to2, progress),
                end: from_end.interpolate(to_end, progress),
            }),
            _ => None,
        }
    }
}

/// Another outline of a path, such as the hole of a ring.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PathContour {
    /// Starting point.
    pub start: PathPoint,
    /// Segments in paint order.
    pub segments: Vec<PathSegment>,
    /// Close the final segment to the starting point.
    pub closed: bool,
}

/// A path in normalized node coordinates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PathData {
    /// Starting point.
    pub start: PathPoint,
    /// Segments in paint order.
    pub segments: Vec<PathSegment>,
    /// Close the final segment to the starting point.
    pub closed: bool,
    /// Outlines after the first one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<PathContour>,
    /// Fill by the even-odd rule instead of the nonzero one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub even_odd: bool,
}

impl PathData {
    /// Every outline: start, segments and whether it is closed.
    pub fn contours(&self) -> impl Iterator<Item = (PathPoint, &[PathSegment], bool)> {
        std::iter::once((self.start, self.segments.as_slice(), self.closed)).chain(
            self.more
                .iter()
                .map(|more| (more.start, more.segments.as_slice(), more.closed)),
        )
    }

    /// Whether this path has valid normalized coordinates and bounded size.
    pub fn is_valid(&self) -> bool {
        self.contours().all(|(start, segments, _)| {
            start.is_valid()
                && !segments.is_empty()
                && segments.iter().all(|segment| segment.is_valid())
        }) && self
            .contours()
            .map(|(_, segments, _)| segments.len())
            .sum::<usize>()
            <= MAX_PATH_SEGMENTS
    }

    /// Whether another path has the same segment types and closure.
    pub fn has_same_topology(&self, other: &Self) -> bool {
        // Compound paths are drawn but not morphed.
        self.more.is_empty()
            && other.more.is_empty()
            && self.closed == other.closed
            && self.segments.len() == other.segments.len()
            && self.segments.iter().zip(&other.segments).all(|(from, to)| {
                matches!(
                    (from, to),
                    (PathSegment::LineTo { .. }, PathSegment::LineTo { .. })
                        | (PathSegment::CubicTo { .. }, PathSegment::CubicTo { .. })
                )
            })
    }

    /// Interpolate between matching paths.
    pub fn interpolate(&self, other: &Self, progress: f64) -> Option<Self> {
        if !progress.is_finite()
            || !self.is_valid()
            || !other.is_valid()
            || !self.has_same_topology(other)
        {
            return None;
        }
        let progress = progress.clamp(0.0, 1.0);
        Some(Self {
            start: self.start.interpolate(other.start, progress),
            segments: self
                .segments
                .iter()
                .copied()
                .zip(other.segments.iter().copied())
                .map(|(from, to)| from.interpolate(to, progress))
                .collect::<Option<Vec<_>>>()?,
            closed: self.closed,
            more: Vec::new(),
            even_odd: self.even_odd,
        })
    }
}

/// What a node is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NodeKind {
    /// A container with optional descendant clipping and fill.
    Frame {
        /// Clip descendants to the frame bounds. Older files default to false.
        #[serde(default)]
        clips_content: bool,
        /// Radius of every corner, for the fill, the stroke and the clip.
        #[serde(default, skip_serializing_if = "is_zero")]
        corner_radius: f64,
    },
    /// A container without its own appearance.
    Group,
    /// A rectangle with one radius for all corners.
    Rectangle {
        /// Corner radius in document units.
        corner_radius: f64,
    },
    /// An ellipse inscribed in the node bounds.
    Ellipse,
    /// A filled vector path in normalized node coordinates.
    Path {
        /// Path geometry.
        path: PathData,
    },
    /// A text layer.
    Text {
        /// The text content.
        content: String,
        /// Layout style; older documents retain fixed bounds when absent.
        #[serde(default = "legacy_text_style")]
        style: TextStyle,
    },
    /// An encoded image.
    Image {
        /// Content-addressed image asset.
        asset: AssetId,
        /// Placement inside bounds.
        #[serde(default)]
        scale_mode: ImageScaleMode,
        /// Radius of every corner.
        #[serde(default, skip_serializing_if = "is_zero")]
        corner_radius: f64,
    },
}

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

impl NodeKind {
    /// Corner radius of the kinds that have one.
    pub fn corner_radius(&self) -> Option<f64> {
        match self {
            Self::Frame { corner_radius, .. }
            | Self::Rectangle { corner_radius }
            | Self::Image { corner_radius, .. } => Some(*corner_radius),
            _ => None,
        }
    }

    pub(crate) fn corner_radius_mut(&mut self) -> Option<&mut f64> {
        match self {
            Self::Frame { corner_radius, .. }
            | Self::Rectangle { corner_radius }
            | Self::Image { corner_radius, .. } => Some(corner_radius),
            _ => None,
        }
    }
}

fn legacy_text_style() -> TextStyle {
    TextStyle {
        sizing: TextSizing::Fixed,
        ..TextStyle::default()
    }
}

/// A node in the layer tree.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    /// Identity within the document.
    pub id: NodeId,
    /// Layer name shown to the user.
    pub name: String,
    /// What the node is.
    pub kind: NodeKind,
    /// Bounds relative to the parent's origin.
    pub bounds: Rect,
    /// Degrees it is turned around the center of its bounds, clockwise, with
    /// all that it holds.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotation: f64,
    /// Fill, if the node paints one.
    pub fill: Option<Color>,
    /// Gradient painted instead of the fill, which then holds its first color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gradient: Option<crate::Gradient>,
    /// Centered outline, if present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<Stroke>,
    /// Shadows and blurs. The first of several shadows is at the bottom.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<crate::Effect>,
    /// Opacity of the node and its descendants, 0 to 1.
    pub opacity: f64,
    /// Hidden nodes and their descendants are not drawn.
    pub visible: bool,
    /// Locked nodes will not be editable from the canvas.
    pub locked: bool,
    /// Color that marks the layer in the lists. What it holds does not take it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<Mark>,
    /// Auto layout, constraints and auto layout child settings.
    #[serde(default, skip_serializing_if = "crate::NodeLayout::is_default")]
    pub layout: crate::NodeLayout,
    /// Role in the component system, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<crate::ComponentRole>,
    /// Local styles the layer's fill, stroke and text are linked to.
    #[serde(default, skip_serializing_if = "crate::StyleRefs::is_empty")]
    pub styles: crate::StyleRefs,
    /// Children, painted in order (later children on top).
    pub children: Vec<SharedNode>,
}

/// A color that marks a layer in the lists, to find it. It is never drawn on
/// the canvas nor exported.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    /// Pink.
    Pink,
    /// Yellow.
    Yellow,
    /// Green.
    Green,
    /// Blue.
    Blue,
    /// Purple.
    Purple,
}

impl Mark {
    /// All of them, in the order they are offered.
    pub const ALL: [Self; 5] = [
        Self::Pink,
        Self::Yellow,
        Self::Green,
        Self::Blue,
        Self::Purple,
    ];

    /// How it looks, the same over light and dark.
    pub const fn color(self) -> Color {
        match self {
            Self::Pink => Color::rgb(0xff, 0x7a, 0xa8),
            Self::Yellow => Color::rgb(0xff, 0xc4, 0x5e),
            Self::Green => Color::rgb(0x5f, 0xd3, 0xa6),
            Self::Blue => Color::rgb(0x6d, 0xb7, 0xff),
            Self::Purple => Color::rgb(0xb7, 0x9b, 0xff),
        }
    }
}

/// A page with its own canvas background and top-level nodes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Page {
    /// Identity within the document.
    pub id: PageId,
    /// Page name shown to the user.
    pub name: String,
    /// Canvas color behind all nodes.
    pub background: Color,
    /// Top-level nodes, painted in order.
    pub nodes: Vec<SharedNode>,
    /// Keyframe animation of this page.
    pub animation: Animation,
    /// Interactive states and triggers for this page.
    #[serde(default)]
    pub prototype: Prototype,
}

/// A layer that document versions share until one of them changes it.
///
/// It reads and writes like the [`Node`] it holds, which has its layers shared
/// in turn. Copying it is free, and writing to a shared one copies that layer
/// alone, so what an edit leaves in the history is the layer it changes and
/// the ones that contain it. Writing is what copies: look before writing in a
/// walk of a whole tree.
#[derive(Clone, Debug)]
pub struct SharedNode(std::sync::Arc<Node>);

impl SharedNode {
    /// Whether both are the same untouched layer, without comparing content.
    pub fn is_same(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }

    /// The layer itself, copied only if something else shares it.
    pub fn into_node(self) -> Node {
        std::sync::Arc::unwrap_or_clone(self.0)
    }
}

impl From<Node> for SharedNode {
    fn from(node: Node) -> Self {
        Self(std::sync::Arc::new(node))
    }
}

impl std::ops::Deref for SharedNode {
    type Target = Node;
    fn deref(&self) -> &Node {
        &self.0
    }
}

impl std::ops::DerefMut for SharedNode {
    fn deref_mut(&mut self) -> &mut Node {
        std::sync::Arc::make_mut(&mut self.0)
    }
}

impl PartialEq for SharedNode {
    fn eq(&self, other: &Self) -> bool {
        self.is_same(other) || *self.0 == *other.0
    }
}

impl Serialize for SharedNode {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SharedNode {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Node::deserialize(deserializer).map(Self::from)
    }
}

/// The list that holds a layer and its place there. Only the layers that
/// contain it stop being shared.
pub(crate) fn place_mut(
    nodes: &mut Vec<SharedNode>,
    id: NodeId,
) -> Option<(&mut Vec<SharedNode>, usize)> {
    fn find(nodes: &[SharedNode], id: NodeId, path: &mut Vec<usize>) -> bool {
        nodes.iter().enumerate().any(|(index, node)| {
            path.push(index);
            let found = node.id == id || find(&node.children, id, path);
            if !found {
                path.pop();
            }
            found
        })
    }
    let mut path = Vec::new();
    find(nodes, id, &mut path);
    let index = path.pop()?;
    let mut list = nodes;
    for step in path {
        list = &mut list[step].children;
    }
    Some((list, index))
}

/// Share again with `old` the layers of `new` that came out the same, for
/// those that were copied to be changed and then were not.
pub(crate) fn share_equal(new: &mut [SharedNode], old: &[SharedNode]) {
    // Made only if the lists do not match one to one.
    let mut by_id: Option<std::collections::HashMap<NodeId, &SharedNode>> = None;
    for (index, node) in new.iter_mut().enumerate() {
        let before = match old.get(index).filter(|old| old.id == node.id) {
            Some(before) => before,
            None => {
                let by_id = by_id.get_or_insert_with(|| old.iter().map(|o| (o.id, o)).collect());
                let Some(before) = by_id.get(&node.id) else {
                    continue;
                };
                before
            }
        };
        if node.is_same(before) {
            continue;
        }
        if let Some(own) = std::sync::Arc::get_mut(&mut node.0) {
            share_equal(&mut own.children, &before.children);
        }
        if node == before {
            *node = before.clone();
        }
    }
}

/// A page that document versions share until one of them changes it.
///
/// It reads and writes like the [`Page`] it holds. Copying it is free: the
/// page itself is copied the first time a shared one is modified, so an edit
/// costs what its own page costs, however many pages the document has.
#[derive(Clone, Debug)]
pub struct SharedPage(std::sync::Arc<Page>);

impl SharedPage {
    /// Whether both are the same untouched page, without comparing content.
    pub fn is_same(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}

impl From<Page> for SharedPage {
    fn from(page: Page) -> Self {
        Self(std::sync::Arc::new(page))
    }
}

impl std::ops::Deref for SharedPage {
    type Target = Page;
    fn deref(&self) -> &Page {
        &self.0
    }
}

impl std::ops::DerefMut for SharedPage {
    fn deref_mut(&mut self) -> &mut Page {
        std::sync::Arc::make_mut(&mut self.0)
    }
}

impl PartialEq for SharedPage {
    fn eq(&self, other: &Self) -> bool {
        self.is_same(other) || *self.0 == *other.0
    }
}

impl Serialize for SharedPage {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SharedPage {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Page::deserialize(deserializer).map(Self::from)
    }
}

/// A design document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Document {
    /// Encoded images shared across pages and history snapshots.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub assets: BTreeMap<AssetId, ImageAsset>,
    /// Embedded font files, so catalog families render without installing
    /// them. Saving keeps only the families some text uses.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fonts: BTreeMap<AssetId, crate::FontAsset>,
    /// Local color and text styles.
    #[serde(default, skip_serializing_if = "crate::Styles::is_empty")]
    pub styles: crate::Styles,
    /// Document name shown to the user.
    pub name: String,
    /// Pages in display order.
    pub pages: Vec<SharedPage>,
    /// Identifier the next created node will receive. Always greater than
    /// every node identifier in use.
    pub next_node_id: u64,
}

/// A structural problem found by [`Document::validate`].
#[derive(Clone, Debug, PartialEq)]
pub enum ModelError {
    /// An asset reference or metadata is invalid.
    InvalidAsset(String),
    /// The document has no pages.
    NoPages,
    /// A node has an invalid stroke width or a group has a stroke.
    InvalidStroke(NodeId),
    /// A gradient with unsupported stops, or on a node that paints no fill.
    InvalidGradient(NodeId),
    /// Too many effects, or one with unsupported numbers.
    InvalidEffect(NodeId),
    /// Two pages share an identifier.
    DuplicatePage(PageId),
    /// Two nodes share an identifier.
    DuplicateNode(NodeId),
    /// A node has invalid geometry or path data, or an opacity outside 0 to 1.
    InvalidGeometry(NodeId),
    /// `next_node_id` is not greater than an identifier in use.
    StaleNextNodeId,
    /// The animation of a page is inconsistent.
    InvalidAnimation(PageId, String),
    /// The prototype of a page is inconsistent.
    InvalidPrototype(PageId, String),
    /// A component role is misplaced (a copy outside an instance, a main
    /// inside another main, a role on a node that is not a frame).
    InvalidComponent(NodeId),
    /// A style is invalid, or a layer links a style that does not exist.
    InvalidStyle,
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidAsset(reason) => write!(f, "invalid image asset: {reason}"),
            Self::InvalidGradient(id) => write!(
                f,
                "node {} has an invalid gradient (2 to 16 stops in order between 0 and 1, on a node that paints a fill)",
                id.0
            ),
            Self::InvalidEffect(id) => write!(
                f,
                "node {} has an invalid effect (at most 8; blur between 0 and 1000, offsets and spread within 10000)",
                id.0
            ),
            Self::InvalidStroke(id) => write!(
                f,
                "node {} has an invalid stroke (width must be finite, greater than 0 and at most 1000; groups cannot have strokes)",
                id.0
            ),
            Self::NoPages => write!(f, "the document has no pages"),
            Self::DuplicatePage(id) => write!(f, "page id {} is used more than once", id.0),
            Self::DuplicateNode(id) => write!(f, "node id {} is used more than once", id.0),
            Self::InvalidGeometry(id) => write!(f, "node {} has invalid geometry", id.0),
            Self::StaleNextNodeId => write!(f, "next_node_id is already in use"),
            Self::InvalidAnimation(id, reason) => {
                write!(f, "page {} has an invalid animation: {reason}", id.0)
            }
            Self::InvalidStyle => write!(f, "a style is invalid or missing"),
            Self::InvalidComponent(id) => write!(f, "node {} has an invalid component role", id.0),
            Self::InvalidPrototype(id, reason) => {
                write!(f, "page {} has an invalid prototype: {reason}", id.0)
            }
        }
    }
}

impl Error for ModelError {}

impl Node {
    /// Number of nodes in this subtree, including this node.
    pub fn count(&self) -> usize {
        1 + self.children.iter().map(|node| node.count()).sum::<usize>()
    }

    fn find(&self, id: NodeId) -> Option<&Node> {
        if self.id == id {
            return Some(self);
        }
        self.children.iter().find_map(|child| child.find(id))
    }

    fn validate(
        &self,
        seen: &mut HashSet<NodeId>,
        parent_origin: (f64, f64),
    ) -> Result<(), ModelError> {
        if !seen.insert(self.id) {
            return Err(ModelError::DuplicateNode(self.id));
        }
        if self
            .stroke
            .is_some_and(|s| !s.is_valid() || matches!(self.kind, NodeKind::Group))
        {
            return Err(ModelError::InvalidStroke(self.id));
        }
        if self.gradient.as_ref().is_some_and(|gradient| {
            !gradient.is_valid()
                || self.fill.is_none()
                || matches!(self.kind, NodeKind::Group | NodeKind::Image { .. })
        }) {
            return Err(ModelError::InvalidGradient(self.id));
        }
        if self.effects.len() > crate::MAX_EFFECTS
            || !self.effects.iter().all(crate::Effect::is_valid)
        {
            return Err(ModelError::InvalidEffect(self.id));
        }
        let radius_valid = self
            .kind
            .corner_radius()
            .is_none_or(|radius| radius.is_finite() && radius >= 0.0);
        let kind_valid = match &self.kind {
            NodeKind::Text { style, content } => {
                style.is_valid() && content.chars().count() <= crate::MAX_TEXT_CHARS
            }
            NodeKind::Image { .. } => self.children.is_empty(),
            NodeKind::Path { path } => path.is_valid(),
            _ => true,
        };
        let opacity_valid = self.opacity.is_finite() && (0.0..=1.0).contains(&self.opacity);
        let rotation_valid =
            self.rotation.is_finite() && self.rotation.abs() <= crate::MAX_ROTATION;
        let layout_valid = self.layout.is_valid_for(&self.kind);
        let absolute_bounds = self.bounds.translated(parent_origin.0, parent_origin.1);
        if !self.bounds.is_valid()
            || !absolute_bounds.is_valid()
            || !radius_valid
            || !kind_valid
            || !opacity_valid
            || !rotation_valid
            || !layout_valid
        {
            return Err(ModelError::InvalidGeometry(self.id));
        }
        self.children
            .iter()
            .try_for_each(|child| child.validate(seen, (absolute_bounds.x, absolute_bounds.y)))
    }
}

/// Where a document uses a font family.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FamilyUses {
    /// Text layers.
    pub texts: HashSet<NodeId>,
    /// Text styles.
    pub styles: Vec<crate::StyleId>,
}

impl Page {
    /// The font families its text layers use, by their name in lowercase.
    pub fn font_families(&self) -> BTreeMap<String, String> {
        let mut used = BTreeMap::new();
        collect_families(&self.nodes, &mut used);
        used
    }

    /// Find a node anywhere in the page.
    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.iter().find_map(|node| node.find(id))
    }

    /// Find a node anywhere in the page, for modification.
    pub fn node_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        let (list, index) = place_mut(&mut self.nodes, id)?;
        Some(&mut *list[index])
    }

    /// Identifiers of every node in the page.
    fn node_ids(&self) -> HashSet<NodeId> {
        fn collect(nodes: &[SharedNode], ids: &mut HashSet<NodeId>) {
            for node in nodes {
                ids.insert(node.id);
                collect(&node.children, ids);
            }
        }
        let mut ids = HashSet::new();
        collect(&self.nodes, &mut ids);
        ids
    }

    /// Add the assets used by the base tree or any prototype state view.
    fn collect_assets(&self, ids: &mut std::collections::BTreeSet<AssetId>) {
        fn collect(nodes: &[SharedNode], ids: &mut std::collections::BTreeSet<AssetId>) {
            for node in nodes {
                if let NodeKind::Image { asset, .. } = &node.kind {
                    ids.insert(asset.clone());
                }
                collect(&node.children, ids);
            }
        }
        collect(&self.nodes, ids);
        for state in &self.prototype.states {
            if let Some(view) = self.in_prototype_state(state.id) {
                collect(&view.nodes, ids);
            }
        }
    }

    /// Number of nodes in the page.
    pub fn node_count(&self) -> usize {
        self.nodes.iter().map(|node| node.count()).sum()
    }
}

impl Document {
    /// A document with one empty page.
    pub fn empty(name: &str) -> Self {
        Self {
            assets: BTreeMap::new(),
            fonts: Default::default(),
            styles: Default::default(),
            name: name.to_owned(),
            pages: vec![
                Page {
                    id: PageId(1),
                    name: "1".to_owned(),
                    background: Color::rgb(30, 31, 36),
                    nodes: Vec::new(),
                    animation: Animation::default(),
                    prototype: Prototype::default(),
                }
                .into(),
            ],
            next_node_id: 1,
        }
    }

    /// Find a page by identifier.
    pub fn page(&self, id: PageId) -> Option<&Page> {
        self.pages
            .iter()
            .find(|page| page.id == id)
            .map(|page| &**page)
    }

    /// Find a page by identifier, for modification.
    pub fn page_mut(&mut self, id: PageId) -> Option<&mut Page> {
        self.pages
            .iter_mut()
            .find(|page| page.id == id)
            .map(|page| &mut **page)
    }

    /// Check identifiers and geometry across the whole document.
    pub fn validate(&self) -> Result<(), ModelError> {
        if self.assets.len() > crate::MAX_ASSETS {
            return Err(ModelError::InvalidAsset("too many assets".into()));
        }
        for (id, asset) in &self.assets {
            if asset.width == 0
                || asset.height == 0
                || asset.width > crate::MAX_IMAGE_SIDE
                || asset.height > crate::MAX_IMAGE_SIDE
                || asset.data.len() > crate::MAX_IMAGE_BYTES
            {
                return Err(ModelError::InvalidAsset(id.to_string()));
            }
        }
        if !self.styles.is_valid() {
            return Err(ModelError::InvalidStyle);
        }
        if self.fonts.len() > crate::MAX_FONTS {
            return Err(ModelError::InvalidAsset("too many fonts".into()));
        }
        for (id, font) in &self.fonts {
            if !crate::fonts::valid_family(&font.family) || font.data.len() > crate::MAX_FONT_BYTES
            {
                return Err(ModelError::InvalidAsset(id.to_string()));
            }
        }
        if self.pages.is_empty() {
            return Err(ModelError::NoPages);
        }
        let mut pages = HashSet::new();
        let mut nodes = HashSet::new();
        for page in &self.pages {
            if !pages.insert(page.id) {
                return Err(ModelError::DuplicatePage(page.id));
            }
            for id in self.validate_page(page)? {
                if !nodes.insert(id) {
                    return Err(ModelError::DuplicateNode(id));
                }
            }
        }
        Ok(())
    }

    /// Check the changes made to a valid document. Pages it still shares
    /// with `base` were checked before, so only the others are.
    pub(crate) fn validate_after(&self, base: &Document) -> Result<(), ModelError> {
        if self.styles != base.styles || self.assets != base.assets || self.fonts != base.fonts {
            return self.validate();
        }
        for page in &self.pages {
            let previous = base.pages.iter().find(|old| old.id == page.id);
            if previous.is_some_and(|old| old.is_same(page)) {
                continue;
            }
            let ids = self.validate_page(page)?;
            // Identifiers that were not on this page must be new ones;
            // otherwise they may be on another page too.
            let known = previous.map(|old| old.node_ids()).unwrap_or_default();
            if ids
                .iter()
                .any(|id| id.0 < base.next_node_id && !known.contains(id))
            {
                return self.validate();
            }
        }
        if self.pages.is_empty() {
            return Err(ModelError::NoPages);
        }
        if self.pages.len() != base.pages.len() {
            let mut seen = HashSet::new();
            if let Some(page) = self.pages.iter().find(|page| !seen.insert(page.id)) {
                return Err(ModelError::DuplicatePage(page.id));
            }
        }
        Ok(())
    }

    /// Check one page and return the identifiers of its nodes.
    fn validate_page(&self, page: &Page) -> Result<HashSet<NodeId>, ModelError> {
        let mut assets = std::collections::BTreeSet::new();
        page.collect_assets(&mut assets);
        if let Some(id) = assets.iter().find(|id| !self.assets.contains_key(id)) {
            return Err(ModelError::InvalidAsset(format!("missing {id}")));
        }
        let mut nodes = HashSet::new();
        page.nodes
            .iter()
            .try_for_each(|node| node.validate(&mut nodes, (0.0, 0.0)))?;
        crate::components::validate_roles(&page.nodes, false, false)
            .map_err(ModelError::InvalidComponent)?;
        if !crate::styles::links_valid(&page.nodes, &self.styles) {
            return Err(ModelError::InvalidStyle);
        }
        let on_page = |id: NodeId| nodes.contains(&id);
        // Collected once: looking for each node would walk the tree every time.
        let paths = std::cell::OnceCell::new();
        let path_of = |id: NodeId| {
            let paths = paths.get_or_init(|| {
                let mut paths = std::collections::HashMap::new();
                collect_paths(&page.nodes, &mut paths);
                paths
            });
            paths.get(&id).map(|path: &&PathData| (*path).clone())
        };
        page.animation
            .validate(on_page, path_of)
            .map_err(|reason| ModelError::InvalidAnimation(page.id, reason))?;
        page.prototype
            .validate(on_page)
            .map_err(|reason| ModelError::InvalidPrototype(page.id, reason))?;
        for state in &page.prototype.states {
            if state.overrides.is_empty() {
                continue;
            }
            let state_page = page
                .in_prototype_state(state.id)
                .expect("validated state exists");
            let mut state_nodes = HashSet::new();
            state_page
                .nodes
                .iter()
                .try_for_each(|node| node.validate(&mut state_nodes, (0.0, 0.0)))?;
        }
        if nodes.iter().any(|id| id.0 >= self.next_node_id) {
            return Err(ModelError::StaleNextNodeId);
        }
        Ok(nodes)
    }

    /// The font families the text layers use, as they are written there, by
    /// their name in lowercase.
    pub fn font_families(&self) -> BTreeMap<String, String> {
        let mut used = BTreeMap::new();
        for page in &self.pages {
            collect_families(&page.nodes, &mut used);
        }
        used
    }

    /// The texts and text styles with a font family, whatever its case.
    pub fn family_uses(&self, family: &str) -> FamilyUses {
        fn collect(nodes: &[SharedNode], family: &str, found: &mut HashSet<NodeId>) {
            for node in nodes {
                if let NodeKind::Text { style, .. } = &node.kind
                    && style.family.trim().to_lowercase() == family
                {
                    found.insert(node.id);
                }
                collect(&node.children, family, found);
            }
        }
        let family = family.trim().to_lowercase();
        let mut uses = FamilyUses::default();
        for page in &self.pages {
            collect(&page.nodes, &family, &mut uses.texts);
        }
        let styles = self.styles.texts.iter();
        uses.styles = styles
            .filter(|(_, style)| style.style.family.trim().to_lowercase() == family)
            .map(|(id, _)| *id)
            .collect();
        uses
    }

    /// The family that some texts and text styles have now: that of the first
    /// one that is still there.
    pub fn family_of(&self, uses: &FamilyUses) -> Option<&str> {
        let styles = (uses.styles.iter())
            .filter_map(|id| self.styles.texts.get(id))
            .map(|style| style.style.family.as_str());
        let texts = uses.texts.iter().filter_map(|id| {
            let node = self.pages.iter().find_map(|page| page.node(*id))?;
            match &node.kind {
                NodeKind::Text { style, .. } => Some(style.family.as_str()),
                _ => None,
            }
        });
        styles.chain(texts).next()
    }

    /// Give another font family to some texts and text styles. Their boxes
    /// stay as they are.
    pub fn set_family(&mut self, uses: &FamilyUses, family: &str) {
        fn change(nodes: &mut [SharedNode], uses: &HashSet<NodeId>, family: &str) {
            for node in nodes {
                // Looking for modification would unshare the layer.
                if !holds(node, uses) {
                    continue;
                }
                let node = &mut **node;
                if let NodeKind::Text { style, .. } = &mut node.kind
                    && uses.contains(&node.id)
                {
                    family.clone_into(&mut style.family);
                }
                change(&mut node.children, uses, family);
            }
        }
        fn holds(node: &Node, uses: &HashSet<NodeId>) -> bool {
            uses.contains(&node.id) || node.children.iter().any(|child| holds(child, uses))
        }
        for page in &mut self.pages {
            if page.nodes.iter().any(|node| holds(node, &uses.texts)) {
                change(&mut page.nodes, &uses.texts, family);
            }
        }
        for id in &uses.styles {
            if let Some(style) = self.styles.texts.get_mut(id) {
                family.clone_into(&mut style.style.family);
            }
        }
    }

    /// Embedded fonts whose family some text layer uses (names compared
    /// without case).
    pub fn used_fonts(&self) -> std::collections::BTreeSet<AssetId> {
        let used = self.font_families();
        self.fonts
            .iter()
            .filter(|(_, f)| used.contains_key(&f.family.trim().to_lowercase()))
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Asset identifiers used by the base tree or any prototype state view.
    pub fn referenced_assets(&self) -> std::collections::BTreeSet<AssetId> {
        let mut ids = std::collections::BTreeSet::new();
        for page in &self.pages {
            page.collect_assets(&mut ids);
        }
        ids
    }
}

fn collect_families(nodes: &[SharedNode], out: &mut BTreeMap<String, String>) {
    for node in nodes {
        if let NodeKind::Text { style, .. } = &node.kind {
            let family = style.family.trim();
            out.entry(family.to_lowercase())
                .or_insert_with(|| family.to_owned());
        }
        collect_families(&node.children, out);
    }
}

fn collect_paths<'a>(
    nodes: &'a [SharedNode],
    paths: &mut std::collections::HashMap<NodeId, &'a PathData>,
) {
    for node in nodes {
        if let NodeKind::Path { path } = &node.kind {
            paths.insert(node.id, path);
        }
        collect_paths(&node.children, paths);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: u64, bounds: Rect, children: Vec<SharedNode>) -> SharedNode {
        SharedNode::from(Node {
            stroke: None,
            id: NodeId(id),
            name: format!("n{id}"),
            kind: NodeKind::Group,
            bounds,
            fill: None,
            gradient: None,
            effects: Vec::new(),
            opacity: 1.0,
            visible: true,
            locked: false,
            rotation: 0.0,
            mark: None,
            styles: Default::default(),
            component: None,
            layout: Default::default(),
            children,
        })
    }

    #[test]
    fn a_family_changes_only_where_it_was_found() {
        let bounds = Rect::new(0.0, 0.0, 10.0, 10.0);
        let text = |id, family: &str| {
            let mut text = node(id, bounds, Vec::new());
            text.kind = NodeKind::Text {
                content: "a".into(),
                style: TextStyle {
                    family: family.into(),
                    ..Default::default()
                },
            };
            text
        };
        let mut document = document(vec![
            node(1, bounds, vec![text(2, "SF Pro"), text(3, "Inter")]),
            node(4, bounds, vec![text(5, "Inter")]),
            text(6, " sf pro "),
        ]);
        let before = document.clone();
        let uses = document.family_uses("SF Pro");
        assert_eq!(uses.texts, HashSet::from([NodeId(2), NodeId(6)]));
        document.set_family(&uses, "Onest");
        assert_eq!(document.family_of(&uses), Some("Onest"));
        assert_eq!(document.family_of(&FamilyUses::default()), None);
        let families: Vec<_> = document.pages[0].font_families().into_keys().collect();
        assert_eq!(families, ["inter", "onest"]);
        // What does not change is still the same layer in memory.
        let (old, new) = (&before.pages[0].nodes, &document.pages[0].nodes);
        assert!(std::ptr::eq(&*old[1], &*new[1]));
        assert!(std::ptr::eq(&*old[0].children[1], &*new[0].children[1]));
        // Another text that already had the new family does not follow.
        document.set_family(&uses, "Inter");
        assert_eq!(document.family_uses("inter").texts.len(), 4);
        document.set_family(&uses, "Onest");
        assert_eq!(document.family_uses("inter").texts.len(), 2);
    }

    fn document(nodes: Vec<SharedNode>) -> Document {
        Document {
            assets: BTreeMap::new(),
            fonts: Default::default(),
            styles: Default::default(),
            name: "t".into(),
            pages: vec![
                Page {
                    id: PageId(1),
                    name: "p".into(),
                    background: Color::rgb(0, 0, 0),
                    nodes,
                    animation: Animation::default(),
                    prototype: Prototype::default(),
                }
                .into(),
            ],
            next_node_id: 100,
        }
    }

    const UNIT: Rect = Rect::new(0.0, 0.0, 1.0, 1.0);

    #[test]
    fn rejects_structural_problems() {
        let empty = Document {
            assets: BTreeMap::new(),
            fonts: Default::default(),
            styles: Default::default(),
            name: "t".into(),
            pages: vec![],
            next_node_id: 1,
        };
        assert_eq!(empty.validate(), Err(ModelError::NoPages));

        let nested_duplicate = document(vec![node(1, UNIT, vec![node(1, UNIT, vec![])])]);
        assert_eq!(
            nested_duplicate.validate(),
            Err(ModelError::DuplicateNode(NodeId(1)))
        );

        for bad in [
            Rect::new(f64::NAN, 0.0, 1.0, 1.0),
            Rect::new(0.0, f64::INFINITY, 1.0, 1.0),
            Rect::new(0.0, 0.0, -1.0, 1.0),
            Rect::new(f64::MAX, 0.0, f64::MAX, 1.0),
        ] {
            assert_eq!(
                document(vec![node(7, bad, vec![])]).validate(),
                Err(ModelError::InvalidGeometry(NodeId(7)))
            );
        }
        let overflowed_child = node(
            1,
            Rect::new(1.0e308, 0.0, 0.0, 0.0),
            vec![node(2, Rect::new(1.0e308, 0.0, 0.0, 0.0), vec![])],
        );
        assert_eq!(
            document(vec![overflowed_child]).validate(),
            Err(ModelError::InvalidGeometry(NodeId(2)))
        );

        let mut stale = document(vec![node(7, UNIT, vec![])]);
        stale.next_node_id = 7;
        assert_eq!(stale.validate(), Err(ModelError::StaleNextNodeId));

        let mut faded = node(8, UNIT, vec![]);
        faded.opacity = 1.5;
        assert_eq!(
            document(vec![faded]).validate(),
            Err(ModelError::InvalidGeometry(NodeId(8)))
        );
        assert_eq!(Document::empty("n").validate(), Ok(()));

        let mut two_pages = document(vec![]);
        two_pages.pages.push(two_pages.pages[0].clone());
        assert_eq!(
            two_pages.validate(),
            Err(ModelError::DuplicatePage(PageId(1)))
        );
    }

    #[test]
    fn rejects_negative_corner_radius() {
        let mut bad = node(3, UNIT, vec![]);
        bad.kind = NodeKind::Rectangle {
            corner_radius: -1.0,
        };
        assert_eq!(
            document(vec![bad]).validate(),
            Err(ModelError::InvalidGeometry(NodeId(3)))
        );
    }

    #[test]
    fn finds_nested_nodes_and_counts_them() {
        let doc = document(vec![
            node(1, UNIT, vec![node(2, UNIT, vec![])]),
            node(3, UNIT, vec![]),
        ]);
        let page = &doc.pages[0];
        assert_eq!(page.node_count(), 3);
        assert_eq!(page.node(NodeId(2)).map(|n| n.name.as_str()), Some("n2"));
        assert!(page.node(NodeId(9)).is_none());
        assert!(doc.page(PageId(1)).is_some() && doc.page(PageId(2)).is_none());
    }

    #[test]
    fn color_notation() {
        let color = Color {
            r: 105,
            g: 87,
            b: 235,
            a: 128,
        };
        assert_eq!(color.hex(), "#6957EB");
        assert_eq!(color.opacity_percent(), 50);
        assert_eq!(Color::rgb(0, 0, 0).opacity_percent(), 100);
    }
}
