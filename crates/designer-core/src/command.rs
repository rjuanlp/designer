//! Typed operations and atomic transactions.
//!
//! Every change to a document, from the interface or from an agent, is a list
//! of [`Operation`] values applied by [`Document::transact`]. A transaction is
//! applied to a copy and validated as a whole, so it either succeeds in full
//! or leaves the document untouched.

use std::{error::Error, fmt};

use serde::{Deserialize, Serialize};

use crate::model::place_mut;
use crate::{
    Color, ComponentRole, Document, Easing, Keyframe, ModelError, MorphKeyframe, Node, NodeId,
    NodeKind, PageId, PathData, Property, Prototype, Rect, Sequence, SequenceId, SharedNode,
};

/// Most operations one transaction may contain.
pub const MAX_OPERATIONS: usize = 1000;
/// Longest node name, in characters.
pub const MAX_NAME_CHARS: usize = 256;
/// Most pages the editor adds to a document.
pub const MAX_PAGES: usize = 256;
/// Longest text content, in characters.
pub const MAX_TEXT_CHARS: usize = 100_000;

/// One change to a document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Operation {
    /// Add an empty page after the others; it gets the next free page
    /// identifier.
    AddPage {
        /// Page name.
        name: String,
        /// Canvas color, or the one of a new document.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        background: Option<Color>,
    },
    /// Delete a page and everything on it. The last page cannot be deleted;
    /// instances elsewhere of its components keep their content.
    DeletePage {
        /// Target page.
        page: PageId,
    },
    /// Rename a page.
    RenamePage {
        /// Target page.
        page: PageId,
        /// New name.
        name: String,
    },
    /// Copy a page with its nodes, animation and prototype, right after it.
    /// Copies of main components are plain frames.
    DuplicatePage {
        /// Page to copy.
        page: PageId,
        /// Name of the copy.
        name: String,
    },
    /// Change the place of a page in the list, clamping the destination.
    ReorderPage {
        /// Target page.
        page: PageId,
        /// Destination index.
        index: usize,
    },
    /// Change the canvas color of a page.
    SetPageBackground {
        /// Target page.
        page: PageId,
        /// New canvas color.
        background: Color,
    },
    /// Embed a TrueType or OpenType file for a family (standard base64 in
    /// JSON). Registering the same file again changes nothing.
    AddFontAsset {
        /// Family the file provides.
        family: String,
        /// Original font file.
        #[serde(with = "crate::images::base64_fonts")]
        data: Vec<u8>,
    },
    /// Register encoded PNG or JPEG bytes (standard base64 in JSON).
    AddImageAsset {
        /// Original encoded file.
        #[serde(with = "crate::images::base64_bytes")]
        data: Vec<u8>,
    },
    /// Change image placement.
    SetImageScaleMode {
        /// Target page.
        page: PageId,
        /// Target image.
        node: NodeId,
        /// Placement policy.
        scale_mode: crate::ImageScaleMode,
    },
    /// Replace text content.
    SetText {
        /// Target page.
        page: PageId,
        /// Target text.
        node: NodeId,
        /// New content.
        content: String,
    },
    /// Replace text layout style.
    SetTextStyle {
        /// Target page.
        page: PageId,
        /// Target text.
        node: NodeId,
        /// New style.
        style: crate::TextStyle,
    },
    /// Add a color style; it gets the next free style identifier.
    AddColorStyle {
        /// Style name.
        name: String,
        /// Color.
        color: Color,
        /// The gradient a fill takes instead, which starts with the color.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gradient: Option<crate::Gradient>,
    },
    /// Add a preset; it gets the next free style identifier.
    AddPreset {
        /// Name.
        name: String,
        /// The look it gives.
        look: crate::Look,
    },
    /// Rename a preset or change its look. The layers that had it keep the
    /// look they have, and no longer count as using it if it changed.
    UpdatePreset {
        /// The preset.
        preset: crate::StyleId,
        /// New name.
        name: String,
        /// New look.
        look: crate::Look,
    },
    /// Give a layer the look of a preset, as far as it has the properties.
    /// Its size, place and content stay.
    ApplyPreset {
        /// Target page.
        page: PageId,
        /// Target layer.
        node: NodeId,
        /// The preset.
        preset: crate::StyleId,
    },
    /// Add a text style; it gets the next free style identifier.
    AddTextStyle {
        /// Style name.
        name: String,
        /// Typography.
        style: crate::TextStyle,
    },
    /// Rename a color style or change its color; linked layers follow.
    UpdateColorStyle {
        /// The style.
        style: crate::StyleId,
        /// New name.
        name: String,
        /// New color.
        color: Color,
        /// The gradient a fill takes instead, which starts with the color.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gradient: Option<crate::Gradient>,
    },
    /// Rename a text style or change its typography; linked layers follow.
    UpdateTextStyle {
        /// The style.
        style: crate::StyleId,
        /// New name.
        name: String,
        /// New typography.
        text: crate::TextStyle,
    },
    /// Delete a style. Layers that used it keep its last value, unlinked.
    DeleteStyle {
        /// The style.
        style: crate::StyleId,
    },
    /// Link (or with `None` unlink) a layer's fill, stroke or text to a style.
    LinkStyle {
        /// Target page.
        page: PageId,
        /// Target layer.
        node: NodeId,
        /// Which property.
        slot: crate::StyleSlot,
        /// The style, or `None` to unlink.
        #[serde(default)]
        style: Option<crate::StyleId>,
    },
    /// Make a frame a main component.
    CreateComponent {
        /// Target page.
        page: PageId,
        /// The frame.
        node: NodeId,
    },
    /// Add an instance of a main component (possibly on another page) with
    /// its top-left corner at `x`, `y` in the parent.
    AddInstance {
        /// Target page.
        page: PageId,
        /// Parent node, or `None` for a top-level instance.
        #[serde(default)]
        parent: Option<NodeId>,
        /// The main component.
        main: NodeId,
        /// Left edge relative to the parent.
        x: f64,
        /// Top edge relative to the parent.
        y: f64,
    },
    /// Turn an instance into plain layers that no longer follow its main.
    DetachInstance {
        /// Target page.
        page: PageId,
        /// The instance.
        node: NodeId,
    },
    /// Forget every override of an instance or of one of its layers.
    ResetOverrides {
        /// Target page.
        page: PageId,
        /// The instance or a layer inside it.
        node: NodeId,
    },
    /// Replace a main component's variant property values.
    SetVariantProperties {
        /// Target page.
        page: PageId,
        /// The main component.
        node: NodeId,
        /// Property names and values.
        properties: std::collections::BTreeMap<String, String>,
    },
    /// Make an instance follow another main component (another variant).
    /// Overrides carry over to layers with the same name.
    SetInstanceMain {
        /// Target page.
        page: PageId,
        /// The instance.
        node: NodeId,
        /// The new main component.
        main: NodeId,
    },
    /// Duplicate a main component as a new variant. A main outside a
    /// component set is first wrapped in a new set.
    AddVariant {
        /// Target page.
        page: PageId,
        /// The main component to duplicate.
        node: NodeId,
    },
    /// Replace a node's auto layout, constraints and auto layout child
    /// settings. Layout is resolved when the transaction commits.
    SetLayout {
        /// Target page.
        page: PageId,
        /// Target node.
        node: NodeId,
        /// New settings.
        layout: crate::NodeLayout,
    },
    /// Change a rectangle's corner radius.
    SetCornerRadius {
        /// Target page.
        page: PageId,
        /// Target rectangle.
        node: NodeId,
        /// Finite, nonnegative radius.
        corner_radius: f64,
    },
    /// Change subtree visibility.
    SetVisible {
        /// Target page.
        page: PageId,
        /// Target node.
        node: NodeId,
        /// New visibility.
        visible: bool,
    },
    /// Change canvas editing protection.
    SetLocked {
        /// Target page.
        page: PageId,
        /// Target node.
        node: NodeId,
        /// New protection.
        locked: bool,
    },
    /// Mark a layer with a color in the lists, or take the mark out.
    SetMark {
        /// Target page.
        page: PageId,
        /// Target node.
        node: NodeId,
        /// New mark, if any.
        #[serde(default)]
        mark: Option<crate::Mark>,
    },
    /// Move within the current sibling list, clamping the destination.
    ReorderNode {
        /// Target page.
        page: PageId,
        /// Target node.
        node: NodeId,
        /// Destination index in paint order.
        index: usize,
    },
    /// Put a node inside another frame or group, or directly on the page,
    /// keeping its position on the page. The new parent may be the current
    /// one, to change only the order.
    MoveNode {
        /// Target page.
        page: PageId,
        /// Target node.
        node: NodeId,
        /// New parent, or `None` for a top-level node.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent: Option<NodeId>,
        /// Destination index in paint order, once the node has left its old
        /// place; the topmost place when missing or too large.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        index: Option<usize>,
    },
    /// Put nodes in a new group, in the place of the topmost one and without
    /// moving them on the page. Nodes inside another listed node stay in it.
    GroupNodes {
        /// Target page.
        page: PageId,
        /// Nodes to group.
        nodes: Vec<NodeId>,
        /// Name of the group.
        name: String,
    },
    /// Replace a group, or a frame that is not a component, with the nodes
    /// it holds. Its own animation and interactions are lost.
    UngroupNode {
        /// Target page.
        page: PageId,
        /// Group or frame.
        node: NodeId,
    },
    /// Change frame clipping.
    SetClipsContent {
        /// Target page.
        page: PageId,
        /// Target frame.
        node: NodeId,
        /// Whether descendants are clipped.
        clips_content: bool,
    },
    /// Create a node as the last (topmost) child of `parent`, or of the page.
    AddNode {
        /// Target page.
        page: PageId,
        /// Parent node, or `None` for a top-level node.
        #[serde(default)]
        parent: Option<NodeId>,
        /// Layer name.
        name: String,
        /// What the node is.
        kind: NodeKind,
        /// Bounds relative to the parent's origin.
        bounds: Rect,
        /// Fill, if any.
        #[serde(default)]
        fill: Option<Color>,
    },
    /// Copy a node with its descendants and their animation tracks, right
    /// above it. Copies of a main component are plain frames; prototype
    /// interactions are not copied.
    DuplicateNode {
        /// Target page.
        page: PageId,
        /// Node to copy.
        node: NodeId,
        /// Horizontal distance from the original.
        #[serde(default)]
        dx: f64,
        /// Vertical distance from the original.
        #[serde(default)]
        dy: f64,
    },
    /// Add a whole tree of nodes as the topmost child of `parent`, or of the
    /// page. Every node gets a new identifier. Main components become plain
    /// frames; instances of components and links to styles that this document
    /// does not have become plain content. Images must be registered before.
    InsertNode {
        /// Target page.
        page: PageId,
        /// Parent node, or `None` for a top-level node.
        #[serde(default)]
        parent: Option<NodeId>,
        /// The tree. Its bounds are relative to the parent's origin.
        node: Box<Node>,
    },
    /// Delete a node, its descendants and their animation tracks.
    DeleteNode {
        /// Target page.
        page: PageId,
        /// Node to delete.
        node: NodeId,
    },
    /// Replace the base bounds of a node.
    SetBounds {
        /// Target page.
        page: PageId,
        /// Target node.
        node: NodeId,
        /// New bounds relative to the parent's origin.
        bounds: Rect,
    },
    /// Turn a node, with all that it holds, around the center of its bounds.
    SetRotation {
        /// Target page.
        page: PageId,
        /// Target node.
        node: NodeId,
        /// Degrees, clockwise.
        rotation: f64,
    },
    /// Rename a node.
    SetName {
        /// Target page.
        page: PageId,
        /// Target node.
        node: NodeId,
        /// New layer name.
        name: String,
    },
    /// Replace or remove the centered stroke of a non-group node.
    SetStroke {
        /// Target page.
        page: PageId,
        /// Target node, excluding groups.
        node: NodeId,
        /// Replacement outline, or none.
        stroke: Option<crate::Stroke>,
    },
    /// Convert a rectangle or ellipse to normalized path geometry.
    ConvertToPath {
        /// Target page.
        page: PageId,
        /// Target shape.
        node: NodeId,
    },
    /// Replace or remove the fill.
    SetFill {
        /// Target page.
        page: PageId,
        /// Target node.
        node: NodeId,
        /// New fill, or `None` to remove it.
        fill: Option<Color>,
    },
    /// Fill a node with a gradient. A later plain fill replaces it.
    SetGradient {
        /// Target page.
        page: PageId,
        /// Target node.
        node: NodeId,
        /// The gradient.
        gradient: crate::Gradient,
    },
    /// Replace the shadows and blurs of a node; none removes them.
    SetEffects {
        /// Target page.
        page: PageId,
        /// Target node.
        node: NodeId,
        /// All of its effects.
        effects: Vec<crate::Effect>,
    },
    /// Replace the geometry of a path node without changing its bounds.
    SetPath {
        /// Target page.
        page: PageId,
        /// Target path node.
        node: NodeId,
        /// New normalized path geometry.
        path: PathData,
    },
    /// Replace the base opacity of a node.
    SetOpacity {
        /// Target page.
        page: PageId,
        /// Target node.
        node: NodeId,
        /// New opacity, 0 to 1.
        opacity: f64,
    },
    /// Add a keyframe, replacing one at the same time on the same track.
    SetKeyframe {
        /// Target page.
        page: PageId,
        /// Animated node.
        node: NodeId,
        /// Animated property.
        property: Property,
        /// Time from the start of the animation.
        time_ms: u32,
        /// Value at that time.
        value: f64,
        /// Interpolation towards the next keyframe.
        #[serde(default)]
        easing: Easing,
    },
    /// Remove a keyframe. Fails if there is none at that time.
    RemoveKeyframe {
        /// Target page.
        page: PageId,
        /// Animated node.
        node: NodeId,
        /// Animated property.
        property: Property,
        /// Time of the keyframe.
        time_ms: u32,
    },
    /// Add or replace a path morph keyframe.
    SetMorphKeyframe {
        /// Target page.
        page: PageId,
        /// Animated path node.
        node: NodeId,
        /// Time from the start of the animation.
        time_ms: u32,
        /// Path geometry at that time.
        path: PathData,
        /// Interpolation towards the next keyframe.
        #[serde(default)]
        easing: Easing,
    },
    /// Remove a path morph keyframe.
    RemoveMorphKeyframe {
        /// Target page.
        page: PageId,
        /// Animated path node.
        node: NodeId,
        /// Time of the keyframe.
        time_ms: u32,
    },
    /// Add or replace a keyframe of a fill, an outline or the effects.
    SetPaintKeyframe {
        /// Target page.
        page: PageId,
        /// Sequence it goes in, or the page itself.
        #[serde(default)]
        sequence: Option<SequenceId>,
        /// Animated node.
        node: NodeId,
        /// Time from the start of the animation or sequence.
        time_ms: u32,
        /// How it is at that time.
        value: crate::PaintValue,
        /// Interpolation towards the next keyframe.
        #[serde(default)]
        easing: Easing,
    },
    /// Remove a keyframe of a fill, an outline or the effects.
    RemovePaintKeyframe {
        /// Target page.
        page: PageId,
        /// Sequence it is in, or the page itself.
        #[serde(default)]
        sequence: Option<SequenceId>,
        /// Animated node.
        node: NodeId,
        /// What it is of.
        part: crate::PaintPart,
        /// Time of the keyframe.
        time_ms: u32,
    },
    /// Choose how a node moves between its position keyframes, replacing all
    /// that it had. Without bends it goes in straight lines.
    SetRoute {
        /// Target page.
        page: PageId,
        /// Sequence with the keyframes, or the page itself.
        #[serde(default)]
        sequence: Option<SequenceId>,
        /// Animated node.
        node: NodeId,
        /// Handles of the curves at the keyframes.
        bends: Vec<crate::Bend>,
        /// Whether the node turns to face where it goes.
        #[serde(default)]
        faces: bool,
    },
    /// Change the length of the page animation.
    SetDuration {
        /// Target page.
        page: PageId,
        /// New duration. No keyframe may lie after it.
        duration_ms: u32,
    },
    /// Replace the interactive states and transitions of a page.
    SetPrototype {
        /// Target page.
        page: PageId,
        /// New prototype definition.
        prototype: Prototype,
    },
    /// Add a nested sequence at the page level or inside another sequence.
    AddSequence {
        /// Target page.
        page: PageId,
        /// Parent sequence, or `None` for a page-level sequence.
        parent: Option<SequenceId>,
        /// Unique identifier within the page animation.
        sequence: SequenceId,
        /// Name shown in the timeline.
        name: String,
        /// Start offset relative to the parent clock.
        offset_ms: u32,
        /// Local duration; the sequence holds its final values afterwards.
        duration_ms: u32,
    },
    /// Remove a sequence and all of its descendants.
    RemoveSequence {
        /// Target page.
        page: PageId,
        /// Sequence to remove.
        sequence: SequenceId,
    },
    /// Change a sequence's offset and local duration.
    SetSequenceTiming {
        /// Target page.
        page: PageId,
        /// Sequence to change.
        sequence: SequenceId,
        /// Start offset relative to the parent clock.
        offset_ms: u32,
        /// New local duration.
        duration_ms: u32,
    },
    /// Add or replace a keyframe on a nested sequence.
    SetSequenceKeyframe {
        /// Target page.
        page: PageId,
        /// Sequence containing the keyframe.
        sequence: SequenceId,
        /// Animated node.
        node: NodeId,
        /// Animated property.
        property: Property,
        /// Time on the sequence's local clock.
        time_ms: u32,
        /// Value at that time.
        value: f64,
        /// Interpolation towards the next keyframe.
        #[serde(default)]
        easing: Easing,
    },
    /// Remove a keyframe from a nested sequence.
    RemoveSequenceKeyframe {
        /// Target page.
        page: PageId,
        /// Sequence containing the keyframe.
        sequence: SequenceId,
        /// Animated node.
        node: NodeId,
        /// Animated property.
        property: Property,
        /// Time on the sequence's local clock.
        time_ms: u32,
    },
    /// Add or replace a path morph keyframe in a nested sequence.
    SetSequenceMorphKeyframe {
        /// Target page.
        page: PageId,
        /// Sequence containing the keyframe.
        sequence: SequenceId,
        /// Animated path node.
        node: NodeId,
        /// Time on the sequence's local clock.
        time_ms: u32,
        /// Path geometry at that time.
        path: PathData,
        /// Interpolation towards the next keyframe.
        #[serde(default)]
        easing: Easing,
    },
    /// Remove a path morph keyframe from a nested sequence.
    RemoveSequenceMorphKeyframe {
        /// Target page.
        page: PageId,
        /// Sequence containing the keyframe.
        sequence: SequenceId,
        /// Animated path node.
        node: NodeId,
        /// Time on the sequence's local clock.
        time_ms: u32,
    },
}

impl Operation {
    /// The property this operation overrides when it targets a layer of an
    /// instance.
    fn overridden_property(&self) -> Option<(PageId, NodeId, crate::Overridable)> {
        use crate::Overridable as O;
        Some(match self {
            Self::SetFill { page, node, .. } | Self::SetGradient { page, node, .. } => {
                (*page, *node, O::Fill)
            }
            Self::SetStroke { page, node, .. } => (*page, *node, O::Stroke),
            Self::SetEffects { page, node, .. } => (*page, *node, O::Effects),
            Self::SetOpacity { page, node, .. } => (*page, *node, O::Opacity),
            Self::SetVisible { page, node, .. } => (*page, *node, O::Visible),
            Self::SetText { page, node, .. } => (*page, *node, O::Text),
            Self::SetTextStyle { page, node, .. } => (*page, *node, O::TextStyle),
            Self::SetImageScaleMode { page, node, .. } => (*page, *node, O::Image),
            _ => return None,
        })
    }
}

impl Operation {
    /// The `op` tag of every operation, as serialized.
    pub const NAMES: [&'static str; 60] = [
        "add_color_style",
        "add_preset",
        "update_preset",
        "apply_preset",
        "add_text_style",
        "update_color_style",
        "update_text_style",
        "delete_style",
        "link_style",
        "create_component",
        "add_instance",
        "detach_instance",
        "reset_overrides",
        "set_variant_properties",
        "set_instance_main",
        "add_variant",
        "set_layout",
        "add_font_asset",
        "add_image_asset",
        "set_image_scale_mode",
        "set_text",
        "set_text_style",
        "set_corner_radius",
        "set_visible",
        "set_locked",
        "set_mark",
        "reorder_node",
        "move_node",
        "group_nodes",
        "ungroup_node",
        "set_clips_content",
        "add_node",
        "duplicate_node",
        "delete_node",
        "set_bounds",
        "set_rotation",
        "set_name",
        "set_fill",
        "set_gradient",
        "set_effects",
        "set_stroke",
        "convert_to_path",
        "set_path",
        "set_opacity",
        "set_keyframe",
        "remove_keyframe",
        "set_morph_keyframe",
        "remove_morph_keyframe",
        "set_paint_keyframe",
        "remove_paint_keyframe",
        "set_route",
        "set_duration",
        "set_prototype",
        "add_sequence",
        "remove_sequence",
        "set_sequence_timing",
        "set_sequence_keyframe",
        "remove_sequence_keyframe",
        "set_sequence_morph_keyframe",
        "remove_sequence_morph_keyframe",
    ];
}

/// Why a transaction was rejected. The document is unchanged.
#[derive(Clone, Debug, PartialEq)]
pub enum CommandError {
    /// Encoded image is invalid or exceeds a supported limit.
    BadImage(String),
    /// A font file is invalid or exceeds a supported limit.
    BadFont(String),
    /// The style does not exist or is of the wrong kind.
    UnknownStyle(crate::StyleId),
    /// The change would alter the structure of an instance, which follows
    /// its main component; or a component operation does not apply.
    InsideInstance(NodeId),
    /// No more distinct image assets can be registered.
    TooManyAssets,
    /// The document has [`MAX_PAGES`] pages already.
    TooManyPages,
    /// The operation does not support the target node kind.
    WrongNodeKind(NodeId),
    /// A conversion or stroke request cannot be applied.
    UnsupportedShape(String),
    /// The transaction has no operations or more than [`MAX_OPERATIONS`].
    BadOperationCount(usize),
    /// An operation names a page that does not exist.
    UnknownPage(PageId),
    /// An operation names a node that is not on the page.
    UnknownNode(NodeId),
    /// There is no keyframe to remove at that time.
    UnknownKeyframe(NodeId, Property, u32),
    /// There is no path morph keyframe to remove at that time.
    UnknownMorphKeyframe(NodeId, u32),
    /// There is no keyframe of that part of the look at that time.
    UnknownPaintKeyframe(NodeId, crate::PaintPart, u32),
    /// An operation names a sequence that does not exist.
    UnknownSequence(SequenceId),
    /// A name or text is too long.
    TextTooLong,
    /// No more node identifiers are available.
    OutOfIdentifiers,
    /// The resulting document would be invalid.
    Invalid(ModelError),
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadImage(reason) => write!(f, "invalid image: {reason}"),
            Self::BadFont(reason) => write!(f, "invalid font: {reason}"),
            Self::UnknownStyle(id) => write!(f, "style {} does not exist or does not fit", id.0),
            Self::InsideInstance(id) => write!(
                f,
                "node {} belongs to an instance or is not a valid component target",
                id.0
            ),
            Self::TooManyAssets => write!(f, "too many image assets"),
            Self::TooManyPages => write!(f, "a document can have up to {MAX_PAGES} pages"),
            Self::UnsupportedShape(reason) => write!(f, "{reason}"),
            Self::WrongNodeKind(id) => write!(f, "node {} has an unsupported kind", id.0),
            Self::BadOperationCount(count) => write!(
                f,
                "a transaction needs 1 to {MAX_OPERATIONS} operations, got {count}"
            ),
            Self::UnknownPage(id) => write!(f, "page {} does not exist", id.0),
            Self::UnknownNode(id) => write!(f, "node {} is not on the page", id.0),
            Self::UnknownKeyframe(node, property, time) => write!(
                f,
                "node {} has no {property:?} keyframe at {time} ms",
                node.0
            ),
            Self::UnknownPaintKeyframe(node, part, time) => {
                write!(f, "node {} has no {part:?} keyframe at {time} ms", node.0)
            }
            Self::UnknownMorphKeyframe(node, time) => {
                write!(f, "node {} has no path morph keyframe at {time} ms", node.0)
            }
            Self::UnknownSequence(id) => write!(f, "sequence {} does not exist", id.0),
            Self::TextTooLong => write!(f, "a name or text is too long"),
            Self::OutOfIdentifiers => write!(f, "no more node identifiers are available"),
            Self::Invalid(error) => write!(f, "{error}"),
        }
    }
}

impl Error for CommandError {}

fn collect_ids(node: &Node, ids: &mut Vec<NodeId>) {
    ids.push(node.id);
    node.children
        .iter()
        .for_each(|child| collect_ids(child, ids));
}

/// Remove a node from a list or from any descendant list.
fn remove(nodes: &mut Vec<SharedNode>, id: NodeId) -> Option<SharedNode> {
    let (list, index) = place_mut(nodes, id)?;
    Some(list.remove(index))
}

fn reorder(nodes: &mut Vec<SharedNode>, id: NodeId, index: usize) -> bool {
    let Some((list, old)) = place_mut(nodes, id) else {
        return false;
    };
    let node = list.remove(old);
    list.insert(index.min(list.len()), node);
    true
}

/// Every node of a subtree with its counterpart in a copy, the root first.
pub(crate) fn pair_ids(original: &Node, copy: &Node, pairs: &mut Vec<(NodeId, NodeId)>) {
    pairs.push((original.id, copy.id));
    for (original, copy) in original.children.iter().zip(&copy.children) {
        pair_ids(original, copy, pairs);
    }
}

/// Turn main components and sets into plain frames, so a copy does not
/// define the same component twice.
pub(crate) fn strip_mains(node: &mut Node) {
    if matches!(
        node.component,
        Some(ComponentRole::Main { .. } | ComponentRole::Set)
    ) {
        node.component = None;
    }
    node.children
        .iter_mut()
        .for_each(|child| strip_mains(child));
}

/// Nodes in a tree.
fn count(node: &Node) -> u64 {
    1 + node.children.iter().map(|child| count(child)).sum::<u64>()
}

/// Check the texts of a tree that comes from outside.
fn check_tree(node: &Node) -> Result<(), CommandError> {
    check_text(&node.name, Some(&node.kind))?;
    node.children.iter().try_for_each(|child| check_tree(child))
}

/// Turn an instance and what it holds into plain layers.
fn unlink(node: &mut Node) {
    node.component = None;
    node.children.iter_mut().for_each(|child| unlink(child));
}

/// Put `new` right above `id` among its siblings.
fn insert_after(nodes: &mut Vec<SharedNode>, id: NodeId, new: Node) {
    if let Some((list, index)) = place_mut(nodes, id) {
        list.insert(index + 1, new.into());
    }
}

/// Property name of the variants a new component set numbers.
const VARIANT_KEY: &str = "Variante";

/// Whether any node in a tree is a main component or a component set.
fn has_role(nodes: &[SharedNode]) -> bool {
    nodes.iter().any(|n| {
        matches!(
            n.component,
            Some(ComponentRole::Main { .. } | ComponentRole::Set)
        ) || has_role(&n.children)
    })
}

/// Whether some ancestor of `id` is a main component or (part of) an
/// instance; component sets may hold mains.
fn ancestors_have_role(nodes: &[SharedNode], id: NodeId) -> bool {
    fn walk(nodes: &[SharedNode], id: NodeId, inherited: bool) -> Option<bool> {
        nodes.iter().find_map(|n| {
            if n.id == id {
                Some(inherited)
            } else {
                let role = matches!(
                    n.component,
                    Some(
                        ComponentRole::Main { .. }
                            | ComponentRole::Instance { .. }
                            | ComponentRole::Copy { .. }
                    )
                );
                walk(&n.children, id, inherited || role)
            }
        })
    }
    walk(nodes, id, false).unwrap_or(false)
}

/// The parent of `id`, or `None` when it is top level or missing.
fn parent_id(nodes: &[SharedNode], id: NodeId) -> Option<NodeId> {
    nodes.iter().find_map(|n| {
        if n.children.iter().any(|c| c.id == id) {
            Some(n.id)
        } else {
            parent_id(&n.children, id)
        }
    })
}

fn check_text(name: &str, kind: Option<&NodeKind>) -> Result<(), CommandError> {
    let content_chars = match kind {
        Some(NodeKind::Text { content, .. }) => content.chars().count(),
        _ => 0,
    };
    if name.chars().count() > MAX_NAME_CHARS || content_chars > MAX_TEXT_CHARS {
        return Err(CommandError::TextTooLong);
    }
    Ok(())
}

fn converted_path(node: &Node) -> Result<PathData, CommandError> {
    use crate::{PathPoint, PathSegment};
    let fail = |message: &str| CommandError::UnsupportedShape(message.into());
    let (w, h) = (node.bounds.width, node.bounds.height);
    let radius = match node.kind {
        NodeKind::Rectangle { corner_radius } => corner_radius.min(w.min(h) / 2.0),
        NodeKind::Ellipse => 0.0,
        NodeKind::Path { .. } => return Err(fail("node is already a path")),
        _ => {
            return Err(fail(
                "only rectangles and ellipses can be converted to paths",
            ));
        }
    };
    if w <= 0.0 || h <= 0.0 {
        return Err(fail("cannot convert zero-width or zero-height bounds"));
    }
    let point = |x, y| PathPoint { x, y };
    let mut segments = Vec::new();
    let k = 0.5522847498;
    let start;
    if matches!(node.kind, NodeKind::Ellipse) {
        start = point(0.5, 0.0);
        for (a, b, c, d, e, f) in [
            (0.5 + k / 2.0, 0.0, 1.0, 0.5 - k / 2.0, 1.0, 0.5),
            (1.0, 0.5 + k / 2.0, 0.5 + k / 2.0, 1.0, 0.5, 1.0),
            (0.5 - k / 2.0, 1.0, 0.0, 0.5 + k / 2.0, 0.0, 0.5),
            (0.0, 0.5 - k / 2.0, 0.5 - k / 2.0, 0.0, 0.5, 0.0),
        ] {
            segments.push(PathSegment::CubicTo {
                control1: point(a, b),
                control2: point(c, d),
                end: point(e, f),
            });
        }
    } else if radius == 0.0 {
        start = point(0.0, 0.0);
        for (x, y) in [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)] {
            segments.push(PathSegment::LineTo { end: point(x, y) });
        }
    } else {
        let (rx, ry) = (radius / w, radius / h);
        start = point(rx, 0.0);
        // Clockwise from the top-left tangent. Omit only collapsed side lines.
        for (line, a, b, c, d, e, f, has_line) in [
            (
                point(1.0 - rx, 0.0),
                1.0 - rx + k * rx,
                0.0,
                1.0,
                ry - k * ry,
                1.0,
                ry,
                2.0 * radius < w,
            ),
            (
                point(1.0, 1.0 - ry),
                1.0,
                1.0 - ry + k * ry,
                1.0 - rx + k * rx,
                1.0,
                1.0 - rx,
                1.0,
                2.0 * radius < h,
            ),
            (
                point(rx, 1.0),
                rx - k * rx,
                1.0,
                0.0,
                1.0 - ry + k * ry,
                0.0,
                1.0 - ry,
                2.0 * radius < w,
            ),
            (
                point(0.0, ry),
                0.0,
                ry - k * ry,
                rx - k * rx,
                0.0,
                rx,
                0.0,
                2.0 * radius < h,
            ),
        ] {
            if has_line {
                segments.push(PathSegment::LineTo { end: line });
            }
            segments.push(PathSegment::CubicTo {
                control1: point(a, b),
                control2: point(c, d),
                end: point(e, f),
            });
        }
    }
    Ok(PathData {
        start,
        segments,
        closed: true,
        more: Vec::new(),
        even_odd: false,
    })
}

impl Document {
    /// Undo the links of a tree to components and styles that are not here.
    fn settle_links(&self, node: &mut Node) {
        if let Some(ComponentRole::Instance { main, .. }) = &node.component {
            let known = self.pages.iter().any(|page| {
                let main = page.node(*main).and_then(|node| node.component.as_ref());
                matches!(main, Some(ComponentRole::Main { .. }))
            });
            if !known {
                unlink(node);
            }
        }
        let colors = |id: &crate::StyleId| self.styles.colors.contains_key(id);
        node.styles.fill = node.styles.fill.filter(colors);
        node.styles.stroke = node.styles.stroke.filter(colors);
        node.styles.text = (node.styles.text).filter(|id| self.styles.texts.contains_key(id));
        node.styles.preset = (node.styles.preset).filter(|id| self.styles.presets.contains_key(id));
        for child in &mut node.children {
            self.settle_links(child);
        }
    }

    fn apply(
        &mut self,
        operation: &Operation,
        affected: &mut Vec<NodeId>,
    ) -> Result<(), CommandError> {
        self.check_instance_structure(operation)?;
        // A layer that no longer looks like its preset stops counting as one
        // that uses it.
        let preset = self.preset_look(operation);
        self.apply_inner(operation, affected)?;
        if let Some((page, node, before)) = preset
            && let Ok(target) = self.node_mut(page, node)
            && crate::Look::of(target) != before
        {
            target.styles.preset = None;
        }
        // Editing a linked property by hand unlinks it from its style.
        let unlinked = match operation {
            Operation::SetFill { page, node, .. } | Operation::SetGradient { page, node, .. } => {
                Some((*page, *node, crate::StyleSlot::Fill))
            }
            Operation::SetStroke { page, node, .. } => {
                Some((*page, *node, crate::StyleSlot::Stroke))
            }
            Operation::SetTextStyle { page, node, .. } => {
                Some((*page, *node, crate::StyleSlot::Text))
            }
            _ => None,
        };
        if let Some((page, node, slot)) = unlinked
            && let Ok(target) = self.node_mut(page, node)
        {
            target.styles.set(slot, None);
        }
        if let Some((page, node, property)) = operation.overridden_property()
            && let Ok(target) = self.node_mut(page, node)
        {
            crate::components::mark_override(target, property);
        }
        Ok(())
    }

    /// The look of the layer an operation is about to change, if it has the
    /// one of a preset.
    fn preset_look(&self, operation: &Operation) -> Option<(PageId, NodeId, crate::Look)> {
        let (page, node) = match operation {
            Operation::SetFill { page, node, .. }
            | Operation::SetGradient { page, node, .. }
            | Operation::SetStroke { page, node, .. }
            | Operation::SetEffects { page, node, .. }
            | Operation::SetOpacity { page, node, .. }
            | Operation::SetCornerRadius { page, node, .. }
            | Operation::SetTextStyle { page, node, .. } => (*page, *node),
            Operation::LinkStyle {
                page,
                node,
                style: Some(style),
                ..
            } => {
                let target = self.page(*page)?.node(*node)?;
                target.styles.preset?;
                // The value of the style comes later: any link counts.
                let mut before = crate::Look::of(target);
                before.opacity = -1.0;
                let _ = style;
                return Some((*page, *node, before));
            }
            _ => return None,
        };
        let target = self.page(page)?.node(node)?;
        target.styles.preset?;
        Some((page, node, crate::Look::of(target)))
    }

    fn apply_inner(
        &mut self,
        operation: &Operation,
        affected: &mut Vec<NodeId>,
    ) -> Result<(), CommandError> {
        use CommandError::{UnknownNode, UnknownPage};
        match operation {
            Operation::AddColorStyle { .. }
            | Operation::AddPreset { .. }
            | Operation::UpdatePreset { .. }
            | Operation::ApplyPreset { .. }
            | Operation::AddTextStyle { .. }
            | Operation::UpdateColorStyle { .. }
            | Operation::UpdateTextStyle { .. }
            | Operation::DeleteStyle { .. }
            | Operation::LinkStyle { .. } => return self.apply_style(operation, affected),
            Operation::CreateComponent { .. }
            | Operation::AddInstance { .. }
            | Operation::DetachInstance { .. }
            | Operation::ResetOverrides { .. }
            | Operation::SetVariantProperties { .. }
            | Operation::SetInstanceMain { .. }
            | Operation::AddVariant { .. } => return self.apply_component(operation, affected),
            Operation::AddFontAsset { family, data } => {
                let (id, font) =
                    crate::fonts::inspect_font(family, data).map_err(CommandError::BadFont)?;
                if !self.fonts.contains_key(&id) {
                    if self.fonts.len() >= crate::MAX_FONTS {
                        return Err(CommandError::TooManyAssets);
                    }
                    self.fonts.insert(id, font);
                }
            }
            Operation::AddImageAsset { data } => {
                let (id, asset) = crate::images::inspect(data).map_err(CommandError::BadImage)?;
                if !self.assets.contains_key(&id) {
                    if self.assets.len() >= crate::MAX_ASSETS {
                        return Err(CommandError::TooManyAssets);
                    }
                    self.assets.insert(id, asset);
                }
            }
            Operation::SetImageScaleMode {
                page,
                node,
                scale_mode,
            } => {
                let NodeKind::Image {
                    scale_mode: value, ..
                } = &mut self.node_mut(*page, *node)?.kind
                else {
                    return Err(CommandError::WrongNodeKind(*node));
                };
                *value = *scale_mode;
                affected.push(*node);
            }
            Operation::SetText {
                page,
                node,
                content,
            } => {
                let NodeKind::Text { content: value, .. } = &mut self.node_mut(*page, *node)?.kind
                else {
                    return Err(CommandError::WrongNodeKind(*node));
                };
                if content.chars().count() > MAX_TEXT_CHARS {
                    return Err(CommandError::TextTooLong);
                }
                *value = content.clone();
                affected.push(*node);
            }
            Operation::SetTextStyle { page, node, style } => {
                let NodeKind::Text { style: value, .. } = &mut self.node_mut(*page, *node)?.kind
                else {
                    return Err(CommandError::WrongNodeKind(*node));
                };
                *value = style.clone();
                affected.push(*node);
            }
            Operation::SetCornerRadius {
                page,
                node,
                corner_radius,
            } => {
                let Some(radius) = self.node_mut(*page, *node)?.kind.corner_radius_mut() else {
                    return Err(CommandError::WrongNodeKind(*node));
                };
                *radius = *corner_radius;
                affected.push(*node);
            }
            Operation::SetClipsContent {
                page,
                node,
                clips_content,
            } => {
                let NodeKind::Frame {
                    clips_content: clips,
                    ..
                } = &mut self.node_mut(*page, *node)?.kind
                else {
                    return Err(CommandError::WrongNodeKind(*node));
                };
                *clips = *clips_content;
                affected.push(*node);
            }
            Operation::SetVisible {
                page,
                node,
                visible,
            } => {
                self.node_mut(*page, *node)?.visible = *visible;
                affected.push(*node);
            }
            Operation::SetLocked { page, node, locked } => {
                self.node_mut(*page, *node)?.locked = *locked;
                affected.push(*node);
            }
            Operation::SetMark { page, node, mark } => {
                self.node_mut(*page, *node)?.mark = *mark;
                affected.push(*node);
            }
            Operation::ReorderNode { page, node, index } => {
                let page = self.page_mut(*page).ok_or(UnknownPage(*page))?;
                if !reorder(&mut page.nodes, *node, *index) {
                    return Err(UnknownNode(*node));
                }
                affected.push(*node);
            }
            Operation::AddNode {
                page,
                parent,
                name,
                kind,
                bounds,
                fill,
            } => {
                check_text(name, Some(kind))?;
                if let NodeKind::Image { asset, .. } = kind
                    && !self.assets.contains_key(asset)
                {
                    return Err(CommandError::Invalid(ModelError::InvalidAsset(format!(
                        "missing {asset}"
                    ))));
                }
                let id = NodeId(self.next_node_id);
                self.next_node_id = id.0.checked_add(1).ok_or(CommandError::OutOfIdentifiers)?;
                let page = self.page_mut(*page).ok_or(UnknownPage(*page))?;
                let siblings = match parent {
                    Some(parent) => {
                        &mut page.node_mut(*parent).ok_or(UnknownNode(*parent))?.children
                    }
                    None => &mut page.nodes,
                };
                siblings.push(SharedNode::from(Node {
                    stroke: None,
                    id,
                    name: name.clone(),
                    kind: kind.clone(),
                    bounds: *bounds,
                    fill: if matches!(kind, NodeKind::Image { .. }) {
                        None
                    } else {
                        *fill
                    },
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
                    children: Vec::new(),
                }));
                affected.push(id);
            }
            Operation::DuplicateNode { page, node, dx, dy } => {
                let mut next = self.next_node_id;
                let page = self.page_mut(*page).ok_or(UnknownPage(*page))?;
                let original = page.node(*node).ok_or(UnknownNode(*node))?;
                let mut copy = crate::components::duplicate(original, &mut next);
                let mut ids = Vec::new();
                pair_ids(original, &copy, &mut ids);
                strip_mains(&mut copy);
                copy.bounds.x += dx;
                copy.bounds.y += dy;
                affected.push(copy.id);
                insert_after(&mut page.nodes, *node, copy);
                page.animation.copy_nodes(&ids, (*dx, *dy));
                self.next_node_id = next;
            }
            Operation::InsertNode { page, parent, node } => {
                check_tree(node)?;
                let mut next = self.next_node_id;
                next.checked_add(count(node))
                    .ok_or(CommandError::OutOfIdentifiers)?;
                let mut copy = crate::components::duplicate(node, &mut next);
                strip_mains(&mut copy);
                self.settle_links(&mut copy);
                let id = copy.id;
                let page = self.page_mut(*page).ok_or(UnknownPage(*page))?;
                match parent {
                    Some(parent) => {
                        let target = page.node_mut(*parent).ok_or(UnknownNode(*parent))?;
                        if !matches!(target.kind, NodeKind::Frame { .. } | NodeKind::Group) {
                            return Err(CommandError::WrongNodeKind(*parent));
                        }
                        target.children.push(copy.into());
                    }
                    None => page.nodes.push(copy.into()),
                }
                self.next_node_id = next;
                affected.push(id);
            }
            Operation::DeleteNode { page, node } => {
                let page = self.page_mut(*page).ok_or(UnknownPage(*page))?;
                let removed = remove(&mut page.nodes, *node).ok_or(UnknownNode(*node))?;
                let mut ids = Vec::new();
                collect_ids(&removed, &mut ids);
                page.animation.remove_nodes(&ids);
                page.prototype.remove_nodes(&ids);
                affected.extend(ids);
            }
            Operation::SetBounds { page, node, bounds } => {
                let target = self.node_mut(*page, *node)?;
                let old = target.bounds;
                target.bounds = *bounds;
                // Children follow their constraints when the size changes.
                crate::layout::apply_constraints(target, old, *bounds);
                affected.push(*node);
            }
            Operation::SetRotation {
                page,
                node,
                rotation,
            } => {
                self.node_mut(*page, *node)?.rotation = *rotation;
                affected.push(*node);
            }
            Operation::SetLayout { page, node, layout } => {
                let target = self.node_mut(*page, *node)?;
                if !layout.is_valid_for(&target.kind) {
                    return Err(CommandError::WrongNodeKind(*node));
                }
                target.layout = *layout;
                affected.push(*node);
            }
            Operation::AddPage { name, background } => {
                check_text(name, None)?;
                if self.pages.len() >= MAX_PAGES {
                    return Err(CommandError::TooManyPages);
                }
                let id = self.pages.iter().map(|page| page.id.0).max().unwrap_or(0);
                let mut page = Document::empty("").pages.remove(0);
                page.id = PageId(id.checked_add(1).ok_or(CommandError::OutOfIdentifiers)?);
                page.name = name.clone();
                if let Some(background) = background {
                    page.background = *background;
                }
                self.pages.push(page);
            }
            Operation::DeletePage { page } => {
                self.page(*page).ok_or(UnknownPage(*page))?;
                self.pages.retain(|p| p.id != *page);
            }
            Operation::DuplicatePage { page, name } => {
                check_text(name, None)?;
                crate::structure::duplicate_page(self, *page, name)?;
            }
            Operation::ReorderPage { page, index } => {
                let at = self
                    .pages
                    .iter()
                    .position(|own| own.id == *page)
                    .ok_or(UnknownPage(*page))?;
                let moved = self.pages.remove(at);
                self.pages.insert((*index).min(self.pages.len()), moved);
            }
            Operation::SetPageBackground { page, background } => {
                self.page_mut(*page).ok_or(UnknownPage(*page))?.background = *background;
            }
            Operation::MoveNode {
                page,
                node,
                parent,
                index,
            } => {
                let page = self.page_mut(*page).ok_or(UnknownPage(*page))?;
                crate::structure::move_node(page, *node, *parent, *index)?;
                affected.push(*node);
            }
            Operation::GroupNodes { page, nodes, name } => {
                check_text(name, None)?;
                let id = NodeId(self.next_node_id);
                let next = id.0.checked_add(1).ok_or(CommandError::OutOfIdentifiers)?;
                let page = self.page_mut(*page).ok_or(UnknownPage(*page))?;
                crate::structure::group(page, nodes, name, id)?;
                self.next_node_id = next;
                affected.push(id);
                affected.extend(nodes);
            }
            Operation::UngroupNode { page, node } => {
                let page = self.page_mut(*page).ok_or(UnknownPage(*page))?;
                let members = crate::structure::ungroup(page, *node)?;
                affected.extend(members);
                affected.push(*node);
            }
            Operation::RenamePage { page, name } => {
                check_text(name, None)?;
                self.page_mut(*page).ok_or(UnknownPage(*page))?.name = name.clone();
            }
            Operation::SetName { page, node, name } => {
                check_text(name, None)?;
                self.node_mut(*page, *node)?.name = name.clone();
                affected.push(*node);
            }
            Operation::SetStroke { page, node, stroke } => {
                let target = self.node_mut(*page, *node)?;
                if matches!(target.kind, NodeKind::Group) {
                    return Err(CommandError::UnsupportedShape(
                        "groups cannot have strokes".into(),
                    ));
                }
                if stroke.is_some_and(|stroke| !stroke.is_valid()) {
                    return Err(CommandError::Invalid(ModelError::InvalidStroke(*node)));
                }
                target.stroke = *stroke;
                affected.push(*node);
            }
            Operation::ConvertToPath { page, node } => {
                let target = self.node_mut(*page, *node)?;
                target.kind = NodeKind::Path {
                    path: converted_path(target)?,
                };
                affected.push(*node);
            }
            Operation::SetFill { page, node, fill } => {
                let target = self.node_mut(*page, *node)?;
                target.fill = *fill;
                target.gradient = None;
                affected.push(*node);
            }
            Operation::SetGradient {
                page,
                node,
                gradient,
            } => {
                let target = self.node_mut(*page, *node)?;
                if matches!(target.kind, NodeKind::Group | NodeKind::Image { .. }) {
                    return Err(CommandError::WrongNodeKind(*node));
                }
                target.fill = Some(gradient.first_color());
                target.gradient = Some(gradient.clone());
                affected.push(*node);
            }
            Operation::SetEffects {
                page,
                node,
                effects,
            } => {
                self.node_mut(*page, *node)?.effects.clone_from(effects);
                affected.push(*node);
            }
            Operation::SetPath { page, node, path } => {
                let target = self.node_mut(*page, *node)?;
                let NodeKind::Path { path: current } = &mut target.kind else {
                    return Err(CommandError::WrongNodeKind(*node));
                };
                *current = path.clone();
                affected.push(*node);
            }
            Operation::SetOpacity {
                page,
                node,
                opacity,
            } => {
                self.node_mut(*page, *node)?.opacity = *opacity;
                affected.push(*node);
            }
            Operation::SetKeyframe {
                page,
                node,
                property,
                time_ms,
                value,
                easing,
            } => {
                self.node_mut(*page, *node)?;
                let page = self.page_mut(*page).ok_or(UnknownPage(*page))?;
                page.animation.set_key(
                    *node,
                    *property,
                    Keyframe {
                        time_ms: *time_ms,
                        value: *value,
                        easing: *easing,
                    },
                );
                affected.push(*node);
            }
            Operation::RemoveKeyframe {
                page,
                node,
                property,
                time_ms,
            } => {
                let page = self.page_mut(*page).ok_or(UnknownPage(*page))?;
                if !page.animation.remove_key(*node, *property, *time_ms) {
                    return Err(CommandError::UnknownKeyframe(*node, *property, *time_ms));
                }
                affected.push(*node);
            }
            Operation::SetMorphKeyframe {
                page,
                node,
                time_ms,
                path,
                easing,
            } => {
                self.node_mut(*page, *node)?;
                let page = self.page_mut(*page).ok_or(UnknownPage(*page))?;
                page.animation.set_morph_key(
                    *node,
                    MorphKeyframe {
                        time_ms: *time_ms,
                        path: path.clone(),
                        easing: *easing,
                    },
                );
                affected.push(*node);
            }
            Operation::RemoveMorphKeyframe {
                page,
                node,
                time_ms,
            } => {
                let page = self.page_mut(*page).ok_or(UnknownPage(*page))?;
                if !page.animation.remove_morph_key(*node, *time_ms) {
                    return Err(CommandError::UnknownMorphKeyframe(*node, *time_ms));
                }
                affected.push(*node);
            }
            Operation::SetPaintKeyframe {
                page,
                sequence,
                node,
                time_ms,
                value,
                easing,
            } => {
                self.node_mut(*page, *node)?;
                let own = self.tracks_mut(*page, *sequence)?;
                let key = crate::PaintKeyframe {
                    time_ms: *time_ms,
                    value: value.clone(),
                    easing: *easing,
                };
                crate::paints::set_key(own.paints, *node, key);
                affected.push(*node);
            }
            Operation::RemovePaintKeyframe {
                page,
                sequence,
                node,
                part,
                time_ms,
            } => {
                let own = self.tracks_mut(*page, *sequence)?;
                if !crate::paints::remove_key(own.paints, *node, *part, *time_ms) {
                    return Err(CommandError::UnknownPaintKeyframe(*node, *part, *time_ms));
                }
                affected.push(*node);
            }
            Operation::SetRoute {
                page,
                sequence,
                node,
                bends,
                faces,
            } => {
                self.node_mut(*page, *node)?;
                let own = self.tracks_mut(*page, *sequence)?;
                let route = crate::Route {
                    node: *node,
                    bends: bends.clone(),
                    faces: *faces,
                };
                crate::paints::set_route(own.routes, route);
                affected.push(*node);
            }
            Operation::SetDuration { page, duration_ms } => {
                let page = self.page_mut(*page).ok_or(UnknownPage(*page))?;
                page.animation.duration_ms = *duration_ms;
            }
            Operation::SetPrototype { page, prototype } => {
                let page = self.page_mut(*page).ok_or(UnknownPage(*page))?;
                affected.extend(
                    prototype
                        .states
                        .iter()
                        .flat_map(|state| state.overrides.iter().map(|change| change.node)),
                );
                affected.extend(
                    prototype
                        .transitions
                        .iter()
                        .map(|transition| transition.node),
                );
                page.prototype = prototype.clone();
            }
            Operation::AddSequence {
                page,
                parent,
                sequence,
                name,
                offset_ms,
                duration_ms,
            } => {
                check_text(name, None)?;
                let page = self.page_mut(*page).ok_or(UnknownPage(*page))?;
                let sequence = Sequence {
                    id: *sequence,
                    name: name.clone(),
                    offset_ms: *offset_ms,
                    duration_ms: *duration_ms,
                    tracks: Vec::new(),
                    morph_tracks: Vec::new(),
                    paint_tracks: Vec::new(),
                    routes: Vec::new(),
                    children: Vec::new(),
                };
                page.animation
                    .add_sequence(*parent, sequence)
                    .map_err(CommandError::UnknownSequence)?;
            }
            Operation::RemoveSequence { page, sequence } => {
                let page = self.page_mut(*page).ok_or(UnknownPage(*page))?;
                if !page.animation.remove_sequence(*sequence) {
                    return Err(CommandError::UnknownSequence(*sequence));
                }
            }
            Operation::SetSequenceTiming {
                page,
                sequence,
                offset_ms,
                duration_ms,
            } => {
                let page = self.page_mut(*page).ok_or(UnknownPage(*page))?;
                let Some(sequence) = page.animation.sequence_mut(*sequence) else {
                    return Err(CommandError::UnknownSequence(*sequence));
                };
                sequence.offset_ms = *offset_ms;
                sequence.duration_ms = *duration_ms;
            }
            Operation::SetSequenceKeyframe {
                page,
                sequence,
                node,
                property,
                time_ms,
                value,
                easing,
            } => {
                self.node_mut(*page, *node)?;
                let page = self.page_mut(*page).ok_or(UnknownPage(*page))?;
                if !page.animation.set_sequence_key(
                    *sequence,
                    *node,
                    *property,
                    Keyframe {
                        time_ms: *time_ms,
                        value: *value,
                        easing: *easing,
                    },
                ) {
                    return Err(CommandError::UnknownSequence(*sequence));
                }
                affected.push(*node);
            }
            Operation::RemoveSequenceKeyframe {
                page,
                sequence,
                node,
                property,
                time_ms,
            } => {
                self.node_mut(*page, *node)?;
                let page = self.page_mut(*page).ok_or(UnknownPage(*page))?;
                if page.animation.sequence(*sequence).is_none() {
                    return Err(CommandError::UnknownSequence(*sequence));
                }
                if !page
                    .animation
                    .remove_sequence_key(*sequence, *node, *property, *time_ms)
                {
                    return Err(CommandError::UnknownKeyframe(*node, *property, *time_ms));
                }
                affected.push(*node);
            }
            Operation::SetSequenceMorphKeyframe {
                page,
                sequence,
                node,
                time_ms,
                path,
                easing,
            } => {
                self.node_mut(*page, *node)?;
                let page = self.page_mut(*page).ok_or(UnknownPage(*page))?;
                if !page.animation.set_sequence_morph_key(
                    *sequence,
                    *node,
                    MorphKeyframe {
                        time_ms: *time_ms,
                        path: path.clone(),
                        easing: *easing,
                    },
                ) {
                    return Err(CommandError::UnknownSequence(*sequence));
                }
                affected.push(*node);
            }
            Operation::RemoveSequenceMorphKeyframe {
                page,
                sequence,
                node,
                time_ms,
            } => {
                self.node_mut(*page, *node)?;
                let page = self.page_mut(*page).ok_or(UnknownPage(*page))?;
                if page.animation.sequence(*sequence).is_none() {
                    return Err(CommandError::UnknownSequence(*sequence));
                }
                if !page
                    .animation
                    .remove_sequence_morph_key(*sequence, *node, *time_ms)
                {
                    return Err(CommandError::UnknownMorphKeyframe(*node, *time_ms));
                }
                affected.push(*node);
            }
        }
        Ok(())
    }

    /// The tracks of a sequence of a page, or those of the page itself.
    fn tracks_mut(
        &mut self,
        page: PageId,
        sequence: Option<SequenceId>,
    ) -> Result<crate::animation::Owned<'_>, CommandError> {
        let page = self.page_mut(page).ok_or(CommandError::UnknownPage(page))?;
        let unknown = CommandError::UnknownSequence(sequence.unwrap_or(SequenceId(0)));
        page.animation.owned_by(sequence).ok_or(unknown)
    }

    fn node_mut(&mut self, page: PageId, node: NodeId) -> Result<&mut Node, CommandError> {
        self.page_mut(page)
            .ok_or(CommandError::UnknownPage(page))?
            .node_mut(node)
            .ok_or(CommandError::UnknownNode(node))
    }

    fn role(&self, page: PageId, node: NodeId) -> Option<&ComponentRole> {
        self.page(page)?.node(node)?.component.as_ref()
    }

    /// Main components anywhere in the document.
    fn main_node(&self, id: NodeId) -> Option<&Node> {
        self.pages.iter().find_map(|p| {
            p.node(id)
                .filter(|n| matches!(n.component, Some(ComponentRole::Main { .. })))
        })
    }

    /// Layers inside an instance follow their main component: they cannot
    /// be moved, resized, renamed, reshaped, added to or deleted.
    fn check_instance_structure(&self, operation: &Operation) -> Result<(), CommandError> {
        let copy = |page: &PageId, node: &NodeId| {
            matches!(self.role(*page, *node), Some(ComponentRole::Copy { .. }))
        };
        let refuse = |node: &NodeId| Err(CommandError::InsideInstance(*node));
        match operation {
            Operation::SetBounds { page, node, .. }
            | Operation::SetLayout { page, node, .. }
            | Operation::SetPath { page, node, .. }
            | Operation::ConvertToPath { page, node }
            | Operation::SetCornerRadius { page, node, .. }
            | Operation::SetClipsContent { page, node, .. }
            | Operation::SetName { page, node, .. }
            | Operation::DeleteNode { page, node }
            | Operation::DuplicateNode { page, node, .. }
            | Operation::ReorderNode { page, node, .. }
            | Operation::MoveNode { page, node, .. }
            | Operation::UngroupNode { page, node }
            | Operation::CreateComponent { page, node }
                if copy(page, node) =>
            {
                refuse(node)
            }
            Operation::AddNode {
                page,
                parent: Some(parent),
                ..
            }
            | Operation::InsertNode {
                page,
                parent: Some(parent),
                ..
            }
            | Operation::AddInstance {
                page,
                parent: Some(parent),
                ..
            } if copy(page, parent)
                || matches!(
                    self.role(*page, *parent),
                    Some(ComponentRole::Instance { .. })
                ) =>
            {
                refuse(parent)
            }
            _ => Ok(()),
        }
    }

    fn apply_style(
        &mut self,
        operation: &Operation,
        affected: &mut Vec<NodeId>,
    ) -> Result<(), CommandError> {
        use crate::{StyleSlot, styles::MAX_STYLE_NAME_CHARS};
        let check_name = |name: &str| {
            if name.trim().is_empty() || name.chars().count() > MAX_STYLE_NAME_CHARS {
                Err(CommandError::TextTooLong)
            } else {
                Ok(())
            }
        };
        let unknown = |id: crate::StyleId| CommandError::UnknownStyle(id);
        match operation {
            Operation::AddPreset { name, look } => {
                check_name(name)?;
                let id = self.styles.next_id();
                let name = name.trim().to_owned();
                let look = look.clone();
                self.styles.presets.insert(id, crate::Preset { name, look });
            }
            Operation::UpdatePreset { preset, name, look } => {
                check_name(name)?;
                let known = self.styles.presets.get_mut(preset);
                let target = known.ok_or(unknown(*preset))?;
                target.name = name.trim().to_owned();
                if target.look != *look {
                    target.look = look.clone();
                    for page in &mut self.pages {
                        crate::styles::unlink(&mut page.nodes, *preset);
                    }
                }
            }
            Operation::ApplyPreset { page, node, preset } => {
                let known = self.styles.presets.get(preset);
                let look = known.ok_or(unknown(*preset))?.look.clone();
                let copy = matches!(self.role(*page, *node), Some(ComponentRole::Copy { .. }));
                let target = self.node_mut(*page, *node)?;
                let before = target.clone();
                look.give(target);
                if copy {
                    // The shape of a layer inside an instance is its main's.
                    if let (Some(radius), Some(corner)) =
                        (before.kind.corner_radius(), target.kind.corner_radius_mut())
                    {
                        *corner = radius;
                    }
                }
                target.styles.preset = Some(*preset);
                use crate::Overridable as O;
                let text = |node: &Node| crate::Look::of(node).text;
                let changed = [
                    (
                        O::Fill,
                        (before.fill, &before.gradient) != (target.fill, &target.gradient),
                    ),
                    (O::Stroke, before.stroke != target.stroke),
                    (O::Effects, before.effects != target.effects),
                    (O::Opacity, before.opacity != target.opacity),
                    (O::TextStyle, text(&before) != text(target)),
                ];
                for (property, _) in changed.into_iter().filter(|(_, changed)| *changed) {
                    crate::components::mark_override(target, property);
                }
                affected.push(*node);
            }
            Operation::AddColorStyle {
                name,
                color,
                gradient,
            } => {
                check_name(name)?;
                let id = self.styles.next_id();
                self.styles.colors.insert(
                    id,
                    crate::ColorStyle {
                        name: name.trim().to_owned(),
                        color: gradient
                            .as_ref()
                            .map_or(*color, crate::Gradient::first_color),
                        gradient: gradient.clone(),
                    },
                );
            }
            Operation::AddTextStyle { name, style } => {
                check_name(name)?;
                let id = self.styles.next_id();
                self.styles.texts.insert(
                    id,
                    crate::TextStyleDef {
                        name: name.trim().to_owned(),
                        style: style.clone(),
                    },
                );
            }
            Operation::UpdateColorStyle {
                style,
                name,
                color,
                gradient,
            } => {
                check_name(name)?;
                let target = self.styles.colors.get_mut(style).ok_or(unknown(*style))?;
                target.name = name.trim().to_owned();
                target.color = gradient
                    .as_ref()
                    .map_or(*color, crate::Gradient::first_color);
                target.gradient.clone_from(gradient);
            }
            Operation::UpdateTextStyle { style, name, text } => {
                check_name(name)?;
                let target = self.styles.texts.get_mut(style).ok_or(unknown(*style))?;
                target.name = name.trim().to_owned();
                target.style = text.clone();
            }
            Operation::DeleteStyle { style } => {
                if self.styles.colors.remove(style).is_none()
                    && self.styles.presets.remove(style).is_none()
                    && self.styles.texts.remove(style).is_none()
                {
                    return Err(unknown(*style));
                }
                for page in &mut self.pages {
                    crate::styles::unlink(&mut page.nodes, *style);
                }
            }
            Operation::LinkStyle {
                page,
                node,
                slot,
                style,
            } => {
                if let Some(id) = style {
                    let fits = match slot {
                        StyleSlot::Fill | StyleSlot::Stroke => self.styles.colors.contains_key(id),
                        StyleSlot::Text => self.styles.texts.contains_key(id),
                    };
                    if !fits {
                        return Err(unknown(*id));
                    }
                }
                let target = self.node_mut(*page, *node)?;
                let applies = match slot {
                    StyleSlot::Fill => {
                        !matches!(target.kind, NodeKind::Group | NodeKind::Image { .. })
                    }
                    StyleSlot::Stroke => target.stroke.is_some(),
                    StyleSlot::Text => matches!(target.kind, NodeKind::Text { .. }),
                };
                if style.is_some() && !applies {
                    return Err(CommandError::WrongNodeKind(*node));
                }
                target.styles.set(*slot, *style);
                // A linked copy keeps the value its style gives it.
                let property = match slot {
                    StyleSlot::Fill => crate::Overridable::Fill,
                    StyleSlot::Stroke => crate::Overridable::Stroke,
                    StyleSlot::Text => crate::Overridable::TextStyle,
                };
                crate::components::mark_override(target, property);
                affected.push(*node);
            }
            _ => unreachable!("only style operations are routed here"),
        }
        Ok(())
    }

    fn apply_component(
        &mut self,
        operation: &Operation,
        affected: &mut Vec<NodeId>,
    ) -> Result<(), CommandError> {
        use CommandError::{InsideInstance, UnknownNode, UnknownPage};
        match operation {
            Operation::CreateComponent { page, node } => {
                let p = self.page(*page).ok_or(UnknownPage(*page))?;
                let target = p.node(*node).ok_or(UnknownNode(*node))?;
                let inside = |id: NodeId| ancestors_have_role(&p.nodes, id);
                if !matches!(target.kind, NodeKind::Frame { .. })
                    || target.component.is_some()
                    || has_role(&target.children)
                    || inside(*node)
                {
                    return Err(InsideInstance(*node));
                }
                self.node_mut(*page, *node)?.component = Some(ComponentRole::Main {
                    properties: Default::default(),
                });
                affected.push(*node);
            }
            Operation::AddInstance {
                page,
                parent,
                main,
                x,
                y,
            } => {
                let source = self.main_node(*main).ok_or(InsideInstance(*main))?.clone();
                if let Some(parent) = parent {
                    // An instance inside its own main would never end.
                    if crate::components::contains(&source, *parent) {
                        return Err(InsideInstance(*parent));
                    }
                }
                let id = NodeId(self.next_node_id);
                self.next_node_id = id.0.checked_add(1).ok_or(CommandError::OutOfIdentifiers)?;
                let instance = Node {
                    id,
                    name: source.name.clone(),
                    kind: source.kind.clone(),
                    bounds: Rect::new(*x, *y, source.bounds.width, source.bounds.height),
                    fill: source.fill,
                    stroke: source.stroke,
                    gradient: None,
                    effects: Vec::new(),
                    opacity: source.opacity,
                    visible: true,
                    locked: false,
                    rotation: 0.0,
                    mark: None,
                    styles: Default::default(),
                    layout: crate::NodeLayout {
                        auto: source.layout.auto,
                        ..Default::default()
                    },
                    component: Some(ComponentRole::Instance {
                        main: *main,
                        overridden: Default::default(),
                    }),
                    children: Vec::new(),
                };
                let page = self.page_mut(*page).ok_or(UnknownPage(*page))?;
                let siblings = match parent {
                    Some(parent) => {
                        &mut page.node_mut(*parent).ok_or(UnknownNode(*parent))?.children
                    }
                    None => &mut page.nodes,
                };
                siblings.push(instance.into());
                affected.push(id);
            }
            Operation::DetachInstance { page, node } => {
                let target = self.node_mut(*page, *node)?;
                if !matches!(target.component, Some(ComponentRole::Instance { .. })) {
                    return Err(InsideInstance(*node));
                }
                crate::components::detach(target);
                affected.push(*node);
            }
            Operation::ResetOverrides { page, node } => {
                let target = self.node_mut(*page, *node)?;
                if target
                    .component
                    .as_ref()
                    .and_then(ComponentRole::overridden)
                    .is_none()
                {
                    return Err(InsideInstance(*node));
                }
                crate::components::reset_overrides(target);
                affected.push(*node);
            }
            Operation::SetVariantProperties {
                page,
                node,
                properties,
            } => {
                let target = self.node_mut(*page, *node)?;
                let Some(ComponentRole::Main {
                    properties: current,
                }) = &mut target.component
                else {
                    return Err(InsideInstance(*node));
                };
                if !crate::components::valid_properties(properties) {
                    return Err(CommandError::TextTooLong);
                }
                current.clone_from(properties);
                affected.push(*node);
            }
            Operation::SetInstanceMain { page, node, main } => {
                self.main_node(*main).ok_or(InsideInstance(*main))?;
                let target = self.node_mut(*page, *node)?;
                let Some(ComponentRole::Instance { main: current, .. }) = &mut target.component
                else {
                    return Err(InsideInstance(*node));
                };
                *current = *main;
                // What the layers looked like in the previous variant.
                crate::components::forget_shape(target);
                affected.push(*node);
            }
            Operation::AddVariant { page, node } => {
                let p = self.page(*page).ok_or(UnknownPage(*page))?;
                let main = p.node(*node).ok_or(UnknownNode(*node))?.clone();
                let Some(ComponentRole::Main { properties }) = &main.component else {
                    return Err(InsideInstance(*node));
                };
                let parent = parent_id(&p.nodes, *node);
                let in_set = parent
                    .and_then(|id| p.node(id))
                    .is_some_and(|n| matches!(n.component, Some(ComponentRole::Set)));
                let mut next = self.next_node_id;
                let set_id = if in_set {
                    parent.expect("a set parent")
                } else {
                    // Wrap the main in a new set where it was.
                    let set_id = NodeId(next);
                    next += 1;
                    let page_mut = self.page_mut(*page).ok_or(UnknownPage(*page))?;
                    let siblings = match parent {
                        Some(parent) => {
                            &mut page_mut
                                .node_mut(parent)
                                .ok_or(UnknownNode(parent))?
                                .children
                        }
                        None => &mut page_mut.nodes,
                    };
                    let index = siblings
                        .iter()
                        .position(|n| n.id == *node)
                        .ok_or(UnknownNode(*node))?;
                    let mut moved = siblings.remove(index);
                    let origin = (moved.bounds.x, moved.bounds.y);
                    moved.bounds.x = 0.0;
                    moved.bounds.y = 0.0;
                    let mut properties = properties.clone();
                    if properties.is_empty() {
                        properties.insert(VARIANT_KEY.into(), "1".into());
                    }
                    moved.component = Some(ComponentRole::Main { properties });
                    siblings.insert(
                        index,
                        SharedNode::from(Node {
                            id: set_id,
                            name: main.name.clone(),
                            kind: NodeKind::Frame {
                                clips_content: false,
                                corner_radius: 0.0,
                            },
                            bounds: Rect::new(origin.0, origin.1, 1.0, 1.0),
                            fill: None,
                            stroke: Some(crate::Stroke {
                                color: crate::Color::rgb(151, 71, 255),
                                width: 1.0,
                                align: Default::default(),
                                sides: Default::default(),
                            }),
                            gradient: None,
                            effects: Vec::new(),
                            opacity: 1.0,
                            visible: true,
                            locked: false,
                            rotation: 0.0,
                            mark: None,
                            styles: Default::default(),
                            layout: crate::NodeLayout {
                                auto: Some(crate::AutoLayout {
                                    gap: 20.0,
                                    padding: crate::Padding::all(20.0),
                                    ..Default::default()
                                }),
                                ..Default::default()
                            },
                            component: Some(ComponentRole::Set),
                            children: vec![moved],
                        }),
                    );
                    affected.push(set_id);
                    set_id
                };
                let page_mut = self.page_mut(*page).ok_or(UnknownPage(*page))?;
                let set = page_mut.node_mut(set_id).ok_or(UnknownNode(set_id))?;
                let original = set
                    .children
                    .iter()
                    .find(|n| n.id == *node)
                    .ok_or(UnknownNode(*node))?
                    .clone();
                let mut variant = crate::components::duplicate(&original, &mut next);
                let count = set.children.len() + 1;
                if let Some(ComponentRole::Main { properties }) = &mut variant.component {
                    let key = properties
                        .keys()
                        .next()
                        .cloned()
                        .unwrap_or_else(|| VARIANT_KEY.into());
                    properties.insert(key, count.to_string());
                }
                variant.name = format!("{} {count}", main.name);
                affected.push(variant.id);
                let index = set
                    .children
                    .iter()
                    .position(|n| n.id == *node)
                    .map_or(set.children.len(), |i| i + 1);
                set.children.insert(index, variant.into());
                self.next_node_id = next;
            }
            _ => unreachable!("only component operations are routed here"),
        }
        Ok(())
    }

    /// Bring instances and layouts to the state every transaction leaves them
    /// in, so the first edit of a document built by hand only changes what it
    /// says.
    pub fn settle(&mut self) {
        crate::components::sync(self, &Self::empty(""));
        for page in &mut self.pages {
            crate::layout::resolve(&mut page.nodes);
        }
    }

    /// Apply operations in order as one atomic transaction.
    ///
    /// Returns the resulting document and the identifiers of the nodes that
    /// were created, changed or deleted, without duplicates. `self` is never
    /// modified; on error nothing is produced.
    pub fn transact(
        &self,
        operations: &[Operation],
    ) -> Result<(Document, Vec<NodeId>), CommandError> {
        self.transact_with(operations, |_| {})
    }

    /// Apply operations, prepare the draft, then validate atomically.
    pub fn transact_with(
        &self,
        operations: &[Operation],
        prepare: impl FnOnce(&mut Document),
    ) -> Result<(Document, Vec<NodeId>), CommandError> {
        if operations.is_empty() || operations.len() > MAX_OPERATIONS {
            return Err(CommandError::BadOperationCount(operations.len()));
        }
        let mut next = self.clone();
        let mut affected = Vec::new();
        for operation in operations {
            next.apply(operation, &mut affected)?;
        }
        // Everything below touches only the pages that changed: the others
        // stay shared with `self`.
        let styles = next.styles.clone();
        let restyled = styles != self.styles;
        for page in &mut next.pages {
            if (restyled || !self.shares(page)) && crate::styles::linked(&page.nodes) {
                crate::styles::apply(&mut page.nodes, &styles);
            }
        }
        crate::components::sync(&mut next, self);
        prepare(&mut next);
        for page in &mut next.pages {
            if !self.shares(page) {
                crate::layout::resolve(&mut page.nodes);
                // A group of another size may move its neighbors.
                let base = self.page(page.id);
                if crate::structure::fit_groups(page, base) {
                    crate::layout::resolve(&mut page.nodes);
                }
                if let Some(base) = base {
                    crate::model::share_equal(&mut page.nodes, &base.nodes);
                }
            }
        }
        next.validate_after(self).map_err(CommandError::Invalid)?;
        let mut seen = std::collections::HashSet::new();
        affected.retain(|id| seen.insert(*id));
        Ok((next, affected))
    }

    /// Move nodes of a draft made by [`Self::transact`] to other places,
    /// without the work of a transaction. Only for showing a drag: it does
    /// nothing and returns false unless each operation just moves or turns a node,
    /// or resizes one that holds nothing, and
    /// that no layout, group or component depends on, so the result is what
    /// the transaction would give.
    pub fn shift(&mut self, operations: &[Operation]) -> bool {
        fn free(nodes: &[SharedNode], id: NodeId) -> Option<&Node> {
            nodes.iter().find_map(|node| {
                if node.id == id {
                    return Some(&**node);
                }
                let plain = matches!(node.kind, NodeKind::Frame { .. })
                    && node.component.is_none()
                    && node.layout.auto.is_none();
                plain.then(|| free(&node.children, id)).flatten()
            })
        }
        let shifts = operations.iter().all(|operation| {
            if let Operation::SetRotation {
                page,
                node,
                rotation,
            } = operation
            {
                let node = (self.page(*page)).and_then(|page| free(&page.nodes, *node));
                return node.is_some_and(|node| !node.locked && node.component.is_none())
                    && rotation.is_finite()
                    && rotation.abs() <= crate::MAX_ROTATION;
            }
            let Operation::SetBounds { page, node, bounds } = operation else {
                return false;
            };
            let Some(node) = self.page(*page).and_then(|page| free(&page.nodes, *node)) else {
                return false;
            };
            bounds.is_valid()
                && !node.locked
                && node.component.is_none()
                && ((node.bounds.width, node.bounds.height) == (bounds.width, bounds.height)
                    || (node.children.is_empty()
                        && !matches!(node.kind, NodeKind::Text { .. } | NodeKind::Group)))
        });
        if !shifts {
            return false;
        }
        for operation in operations {
            if let Operation::SetBounds { page, node, bounds } = operation
                && let Ok(node) = self.node_mut(*page, *node)
            {
                node.bounds = *bounds;
            }
            if let Operation::SetRotation {
                page,
                node,
                rotation,
            } = operation
                && let Ok(node) = self.node_mut(*page, *node)
            {
                node.rotation = *rotation;
            }
        }
        true
    }

    /// Whether this document holds exactly this page, untouched.
    pub(crate) fn shares(&self, page: &crate::SharedPage) -> bool {
        self.pages.iter().any(|own| own.is_same(page))
    }
}

impl Operation {
    /// All accepted serialized operation discriminators.
    pub const DISCRIMINATORS: &[&str] = &[
        "add_node",
        "delete_node",
        "set_bounds",
        "set_name",
        "set_fill",
        "set_opacity",
        "set_keyframe",
        "remove_keyframe",
        "set_morph_keyframe",
        "remove_morph_keyframe",
        "set_duration",
        "set_prototype",
        "add_sequence",
        "remove_sequence",
        "set_sequence_timing",
        "set_sequence_keyframe",
        "remove_sequence_keyframe",
        "set_sequence_morph_keyframe",
        "remove_sequence_morph_keyframe",
        "set_paint_keyframe",
        "remove_paint_keyframe",
        "set_route",
        "set_corner_radius",
        "set_visible",
        "set_locked",
        "set_mark",
        "reorder_node",
        "set_clips_content",
        "set_stroke",
        "convert_to_path",
        "set_path",
        "add_image_asset",
        "add_font_asset",
        "set_layout",
        "create_component",
        "add_color_style",
        "add_text_style",
        "update_color_style",
        "update_text_style",
        "delete_style",
        "link_style",
        "add_preset",
        "update_preset",
        "apply_preset",
        "add_instance",
        "detach_instance",
        "reset_overrides",
        "set_variant_properties",
        "set_instance_main",
        "add_variant",
        "set_image_scale_mode",
        "set_text",
        "set_text_style",
        "add_page",
        "delete_page",
        "rename_page",
        "duplicate_node",
        "move_node",
        "group_nodes",
        "ungroup_node",
        "duplicate_page",
        "reorder_page",
        "set_page_background",
        "set_gradient",
        "set_effects",
        "insert_node",
        "set_rotation",
    ];
    /// Serialized discriminator; exhaustive so new variants require capability updates.
    pub fn discriminator(&self) -> &'static str {
        match self {
            Self::AddPage { .. } => "add_page",
            Self::DeletePage { .. } => "delete_page",
            Self::DuplicateNode { .. } => "duplicate_node",
            Self::InsertNode { .. } => "insert_node",
            Self::MoveNode { .. } => "move_node",
            Self::GroupNodes { .. } => "group_nodes",
            Self::UngroupNode { .. } => "ungroup_node",
            Self::DuplicatePage { .. } => "duplicate_page",
            Self::ReorderPage { .. } => "reorder_page",
            Self::SetPageBackground { .. } => "set_page_background",
            Self::RenamePage { .. } => "rename_page",
            Self::AddFontAsset { .. } => "add_font_asset",
            Self::SetLayout { .. } => "set_layout",
            Self::AddColorStyle { .. } => "add_color_style",
            Self::AddTextStyle { .. } => "add_text_style",
            Self::UpdateColorStyle { .. } => "update_color_style",
            Self::UpdateTextStyle { .. } => "update_text_style",
            Self::DeleteStyle { .. } => "delete_style",
            Self::AddPreset { .. } => "add_preset",
            Self::UpdatePreset { .. } => "update_preset",
            Self::ApplyPreset { .. } => "apply_preset",
            Self::LinkStyle { .. } => "link_style",
            Self::CreateComponent { .. } => "create_component",
            Self::AddInstance { .. } => "add_instance",
            Self::DetachInstance { .. } => "detach_instance",
            Self::ResetOverrides { .. } => "reset_overrides",
            Self::SetVariantProperties { .. } => "set_variant_properties",
            Self::SetInstanceMain { .. } => "set_instance_main",
            Self::AddVariant { .. } => "add_variant",
            Self::AddImageAsset { .. } => "add_image_asset",
            Self::SetImageScaleMode { .. } => "set_image_scale_mode",
            Self::SetText { .. } => "set_text",
            Self::SetTextStyle { .. } => "set_text_style",
            Self::SetCornerRadius { .. } => "set_corner_radius",
            Self::SetVisible { .. } => "set_visible",
            Self::SetLocked { .. } => "set_locked",
            Self::SetMark { .. } => "set_mark",
            Self::ReorderNode { .. } => "reorder_node",
            Self::SetClipsContent { .. } => "set_clips_content",
            Self::AddNode { .. } => Self::DISCRIMINATORS[0],
            Self::DeleteNode { .. } => Self::DISCRIMINATORS[1],
            Self::SetBounds { .. } => Self::DISCRIMINATORS[2],
            Self::SetRotation { .. } => "set_rotation",
            Self::SetName { .. } => Self::DISCRIMINATORS[3],
            Self::SetFill { .. } => Self::DISCRIMINATORS[4],
            Self::SetGradient { .. } => "set_gradient",
            Self::SetEffects { .. } => "set_effects",
            Self::SetOpacity { .. } => Self::DISCRIMINATORS[5],
            Self::SetKeyframe { .. } => Self::DISCRIMINATORS[6],
            Self::RemoveKeyframe { .. } => Self::DISCRIMINATORS[7],
            Self::SetMorphKeyframe { .. } => Self::DISCRIMINATORS[8],
            Self::RemoveMorphKeyframe { .. } => Self::DISCRIMINATORS[9],
            Self::SetPaintKeyframe { .. } => "set_paint_keyframe",
            Self::RemovePaintKeyframe { .. } => "remove_paint_keyframe",
            Self::SetRoute { .. } => "set_route",
            Self::SetDuration { .. } => Self::DISCRIMINATORS[10],
            Self::SetPrototype { .. } => Self::DISCRIMINATORS[11],
            Self::AddSequence { .. } => Self::DISCRIMINATORS[12],
            Self::RemoveSequence { .. } => Self::DISCRIMINATORS[13],
            Self::SetSequenceTiming { .. } => Self::DISCRIMINATORS[14],
            Self::SetSequenceKeyframe { .. } => Self::DISCRIMINATORS[15],
            Self::RemoveSequenceKeyframe { .. } => Self::DISCRIMINATORS[16],
            Self::SetSequenceMorphKeyframe { .. } => Self::DISCRIMINATORS[17],
            Self::RemoveSequenceMorphKeyframe { .. } => Self::DISCRIMINATORS[18],
            Self::SetPath { .. } => "set_path",
            Self::SetStroke { .. } => "set_stroke",
            Self::ConvertToPath { .. } => "convert_to_path",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Animation, FillOverride, INITIAL_STATE, NodeOverride, PathPoint, PathSegment, Prototype,
        PrototypeState, PrototypeStateId, PrototypeTransition, PrototypeTrigger,
    };

    #[test]
    fn all_discriminators_are_recognized_by_serde() {
        for name in Operation::DISCRIMINATORS {
            let error = serde_json::from_value::<Operation>(serde_json::json!({"op": name}))
                .unwrap_err()
                .to_string();
            assert!(error.contains("missing field"), "{name}: {error}");
            assert!(!error.contains("unknown variant"));
        }
        let error = serde_json::from_value::<Operation>(serde_json::json!({"op":"unknown"}))
            .unwrap_err()
            .to_string();
        assert!(error.contains("unknown variant"));
    }
    #[test]
    fn capability_discriminators_are_unique_and_match_serialization() {
        let names = super::Operation::DISCRIMINATORS;
        let unique: std::collections::HashSet<_> = names.iter().collect();
        assert_eq!(names.len(), unique.len());
        let operation = super::Operation::SetDuration {
            page: crate::PageId(1),
            duration_ms: 1000,
        };
        assert_eq!(
            serde_json::to_value(&operation).expect("JSON")["op"],
            operation.discriminator()
        );
    }

    const PAGE: PageId = PageId(1);

    fn add(parent: Option<NodeId>, x: f64) -> Operation {
        Operation::AddNode {
            page: PAGE,
            parent,
            name: "n".into(),
            kind: NodeKind::Ellipse,
            bounds: Rect::new(x, 0.0, 10.0, 10.0),
            fill: Some(Color::rgb(1, 2, 3)),
        }
    }

    fn key(node: u64, time_ms: u32, value: f64) -> Operation {
        Operation::SetKeyframe {
            page: PAGE,
            node: NodeId(node),
            property: Property::X,
            time_ms,
            value,
            easing: Easing::Linear,
        }
    }

    fn test_path() -> PathData {
        PathData {
            start: PathPoint { x: 0.0, y: 0.0 },
            segments: vec![
                PathSegment::LineTo {
                    end: PathPoint { x: 1.0, y: 0.0 },
                },
                PathSegment::LineTo {
                    end: PathPoint { x: 0.0, y: 1.0 },
                },
            ],
            closed: true,
            more: Vec::new(),
            even_odd: false,
        }
    }

    #[test]
    fn set_path_replaces_geometry_and_rejects_morph_topology_changes() {
        let add_path = Operation::AddNode {
            page: PAGE,
            parent: None,
            name: "path".into(),
            kind: NodeKind::Path { path: test_path() },
            bounds: Rect::new(0.0, 0.0, 100.0, 100.0),
            fill: None,
        };
        let source = Document::empty("path");
        let (created, _) = source.transact(&[add_path]).expect("valid path");
        let mut moved = test_path();
        moved.start.x = 0.25;
        let (updated, affected) = created
            .transact(&[Operation::SetPath {
                page: PAGE,
                node: NodeId(1),
                path: moved.clone(),
            }])
            .expect("valid replacement");
        assert_eq!(affected, [NodeId(1)]);
        assert_eq!(
            updated.pages[0].node(NodeId(1)).expect("path node").kind,
            NodeKind::Path { path: moved }
        );
        assert_eq!(
            created.pages[0].node(NodeId(1)).expect("source path").kind,
            NodeKind::Path { path: test_path() }
        );

        let (animated, _) = created
            .transact(&[Operation::SetMorphKeyframe {
                page: PAGE,
                node: NodeId(1),
                time_ms: 0,
                path: test_path(),
                easing: Easing::Linear,
            }])
            .expect("valid morph key");
        let animated_before = animated.clone();
        let mut incompatible = test_path();
        incompatible.segments[0] = PathSegment::CubicTo {
            control1: PathPoint { x: 0.2, y: 0.1 },
            control2: PathPoint { x: 0.8, y: 0.1 },
            end: PathPoint { x: 1.0, y: 0.0 },
        };
        assert!(matches!(
            animated.transact(&[Operation::SetPath {
                page: PAGE,
                node: NodeId(1),
                path: incompatible,
            }]),
            Err(CommandError::Invalid(ModelError::InvalidAnimation(..)))
        ));
        assert_eq!(animated, animated_before);
    }

    #[test]
    fn adds_nested_nodes_with_fresh_identifiers() {
        let empty = Document::empty("t");
        let (document, affected) = empty
            .transact(&[add(None, 0.0), add(Some(NodeId(1)), 5.0)])
            .expect("valid");
        assert_eq!(affected, [NodeId(1), NodeId(2)]);
        assert_eq!(document.next_node_id, 3);
        let page = &document.pages[0];
        assert_eq!(page.nodes.len(), 1);
        assert_eq!(page.nodes[0].children[0].bounds.x, 5.0);
        // The source document is untouched.
        assert_eq!(empty, Document::empty("t"));
    }

    #[test]
    fn a_failing_operation_rejects_the_whole_transaction() {
        let empty = Document::empty("t");
        let cases: Vec<(Vec<Operation>, CommandError)> = vec![
            (vec![], CommandError::BadOperationCount(0)),
            (
                vec![add(None, 0.0), add(Some(NodeId(9)), 0.0)],
                CommandError::UnknownNode(NodeId(9)),
            ),
            (
                vec![
                    add(None, 0.0),
                    Operation::DeleteNode {
                        page: PageId(7),
                        node: NodeId(1),
                    },
                ],
                CommandError::UnknownPage(PageId(7)),
            ),
            (
                vec![add(None, f64::NAN)],
                CommandError::Invalid(ModelError::InvalidGeometry(NodeId(1))),
            ),
            (
                vec![
                    add(None, 0.0),
                    Operation::SetOpacity {
                        page: PAGE,
                        node: NodeId(1),
                        opacity: 2.0,
                    },
                ],
                CommandError::Invalid(ModelError::InvalidGeometry(NodeId(1))),
            ),
            (
                vec![
                    add(None, 0.0),
                    Operation::RemoveKeyframe {
                        page: PAGE,
                        node: NodeId(1),
                        property: Property::X,
                        time_ms: 0,
                    },
                ],
                CommandError::UnknownKeyframe(NodeId(1), Property::X, 0),
            ),
            (
                vec![Operation::SetName {
                    page: PAGE,
                    node: NodeId(1),
                    name: "x".repeat(MAX_NAME_CHARS + 1),
                }],
                CommandError::TextTooLong,
            ),
            (vec![key(1, 0, 1.0)], CommandError::UnknownNode(NodeId(1))),
        ];
        for (operations, expected) in cases {
            assert_eq!(empty.transact(&operations), Err(expected));
        }
        let too_many = vec![add(None, 0.0); MAX_OPERATIONS + 1];
        assert!(empty.transact(&too_many).is_err());
    }

    #[test]
    fn keyframes_must_fit_the_duration_and_follow_their_node() {
        let (document, _) = Document::empty("t")
            .transact(&[add(None, 0.0), add(Some(NodeId(1)), 0.0), key(2, 500, 9.0)])
            .expect("valid");
        assert!(matches!(
            document.transact(&[key(2, 2001, 1.0)]),
            Err(CommandError::Invalid(ModelError::InvalidAnimation(..)))
        ));
        assert!(matches!(
            document.transact(&[Operation::SetDuration {
                page: PAGE,
                duration_ms: 499
            }]),
            Err(CommandError::Invalid(ModelError::InvalidAnimation(..)))
        ));
        let (longer, _) = document
            .transact(&[
                Operation::SetDuration {
                    page: PAGE,
                    duration_ms: 3000,
                },
                key(2, 3000, 1.0),
            ])
            .expect("valid");
        assert_eq!(longer.pages[0].animation.tracks[0].keys.len(), 2);

        // Deleting the parent removes the child and its track.
        let (deleted, affected) = longer
            .transact(&[Operation::DeleteNode {
                page: PAGE,
                node: NodeId(1),
            }])
            .expect("valid");
        assert_eq!(affected, [NodeId(1), NodeId(2)]);
        assert!(deleted.pages[0].nodes.is_empty());
        assert_eq!(
            deleted.pages[0].animation.tracks,
            Animation::default().tracks
        );
        // Identifiers are never reused.
        assert_eq!(deleted.next_node_id, 3);
    }

    #[test]
    fn nested_sequence_operations_are_local_atomic_and_removable() {
        let operations = [
            add(None, 0.0),
            Operation::AddSequence {
                page: PAGE,
                parent: None,
                sequence: SequenceId(1),
                name: "parent".into(),
                offset_ms: 200,
                duration_ms: 600,
            },
            Operation::AddSequence {
                page: PAGE,
                parent: Some(SequenceId(1)),
                sequence: SequenceId(2),
                name: "child".into(),
                offset_ms: 100,
                duration_ms: 200,
            },
            Operation::SetSequenceKeyframe {
                page: PAGE,
                sequence: SequenceId(1),
                node: NodeId(1),
                property: Property::X,
                time_ms: 0,
                value: 0.0,
                easing: Easing::Linear,
            },
            Operation::SetSequenceKeyframe {
                page: PAGE,
                sequence: SequenceId(1),
                node: NodeId(1),
                property: Property::X,
                time_ms: 400,
                value: 100.0,
                easing: Easing::Linear,
            },
            Operation::SetSequenceKeyframe {
                page: PAGE,
                sequence: SequenceId(2),
                node: NodeId(1),
                property: Property::Y,
                time_ms: 0,
                value: 20.0,
                easing: Easing::Linear,
            },
            Operation::SetSequenceKeyframe {
                page: PAGE,
                sequence: SequenceId(2),
                node: NodeId(1),
                property: Property::Y,
                time_ms: 200,
                value: 60.0,
                easing: Easing::Linear,
            },
        ];
        let source = Document::empty("nested");
        let (document, _) = source.transact(&operations).expect("valid sequences");
        assert_eq!(document.pages[0].at_time(400).nodes[0].bounds.x, 50.0);
        assert_eq!(document.pages[0].at_time(400).nodes[0].bounds.y, 40.0);
        assert_eq!(document.pages[0].at_time(900).nodes[0].bounds.x, 100.0);
        assert_eq!(document.pages[0].at_time(900).nodes[0].bounds.y, 60.0);
        assert_eq!(
            document.pages[0].animation.next_sequence_id(),
            Some(SequenceId(3))
        );
        assert!(source.pages[0].animation.sequences.is_empty());

        assert!(matches!(
            document.transact(&[Operation::AddSequence {
                page: PAGE,
                parent: Some(SequenceId(1)),
                sequence: SequenceId(3),
                name: "outside".into(),
                offset_ms: 500,
                duration_ms: 200,
            }]),
            Err(CommandError::Invalid(ModelError::InvalidAnimation(..)))
        ));
        assert_eq!(
            document.transact(&[Operation::AddSequence {
                page: PAGE,
                parent: Some(SequenceId(999)),
                sequence: SequenceId(3),
                name: "orphan".into(),
                offset_ms: 0,
                duration_ms: 100,
            }]),
            Err(CommandError::UnknownSequence(SequenceId(999)))
        );
        assert!(matches!(
            document.transact(&[Operation::AddSequence {
                page: PAGE,
                parent: None,
                sequence: SequenceId(1),
                name: "duplicate".into(),
                offset_ms: 0,
                duration_ms: 100,
            }]),
            Err(CommandError::Invalid(ModelError::InvalidAnimation(..)))
        ));
        assert!(matches!(
            document.transact(&[Operation::SetSequenceKeyframe {
                page: PAGE,
                sequence: SequenceId(2),
                node: NodeId(1),
                property: Property::Y,
                time_ms: 201,
                value: 10.0,
                easing: Easing::Linear,
            }]),
            Err(CommandError::Invalid(ModelError::InvalidAnimation(..)))
        ));
        let (deleted_node, _) = document
            .transact(&[Operation::DeleteNode {
                page: PAGE,
                node: NodeId(1),
            }])
            .expect("delete sequence target");
        assert!(
            deleted_node.pages[0]
                .animation
                .sequence(SequenceId(1))
                .expect("parent sequence")
                .tracks
                .is_empty()
        );
        assert!(
            deleted_node.pages[0]
                .animation
                .sequence(SequenceId(2))
                .expect("child sequence")
                .tracks
                .is_empty()
        );
        let (removed, _) = document
            .transact(&[Operation::RemoveSequence {
                page: PAGE,
                sequence: SequenceId(1),
            }])
            .expect("remove parent and child");
        assert!(removed.pages[0].animation.sequences.is_empty());
    }

    #[test]
    fn morph_keyframes_interpolate_and_reject_incompatible_paths_atomically() {
        let document = Document::empty("morph");
        let (document, _) = document
            .transact(&[Operation::AddNode {
                page: PAGE,
                parent: None,
                name: "Path".into(),
                kind: NodeKind::Path { path: test_path() },
                bounds: Rect::new(0.0, 0.0, 100.0, 100.0),
                fill: Some(Color::rgb(10, 20, 30)),
            }])
            .expect("path");
        let mut end_path = test_path();
        end_path.start.x = 0.2;
        let (animated, _) = document
            .transact(&[
                Operation::SetMorphKeyframe {
                    page: PAGE,
                    node: NodeId(1),
                    time_ms: 0,
                    path: test_path(),
                    easing: Easing::Linear,
                },
                Operation::SetMorphKeyframe {
                    page: PAGE,
                    node: NodeId(1),
                    time_ms: 1000,
                    path: end_path.clone(),
                    easing: Easing::Linear,
                },
            ])
            .expect("compatible morph keys");
        let NodeKind::Path { path } = &animated.pages[0].at_time(500).nodes[0].kind else {
            panic!("target remains a path");
        };
        assert!((path.start.x - 0.1).abs() < 1e-12);

        end_path.segments.pop();
        assert!(
            animated
                .transact(&[Operation::SetMorphKeyframe {
                    page: PAGE,
                    node: NodeId(1),
                    time_ms: 1000,
                    path: end_path,
                    easing: Easing::Linear,
                }])
                .is_err()
        );
        assert_eq!(animated.pages[0].animation.morph_tracks[0].keys.len(), 2);
    }

    #[test]
    fn prototype_changes_are_atomic_and_node_deletion_cleans_references() {
        let document = Document::empty("prototype");
        let prototype = Prototype {
            initial: INITIAL_STATE,
            states: vec![
                Prototype::default().states[0].clone(),
                PrototypeState {
                    id: PrototypeStateId(1),
                    name: "Hover".into(),
                    overrides: vec![NodeOverride {
                        fill: Some(FillOverride::Set(Color::rgb(10, 20, 30))),
                        opacity: Some(0.5),
                        ..NodeOverride::new(NodeId(1))
                    }],
                },
            ],
            transitions: vec![PrototypeTransition {
                node: NodeId(1),
                from: INITIAL_STATE,
                trigger: PrototypeTrigger::Hover,
                to: PrototypeStateId(1),
                duration_ms: 200,
                easing: Easing::EaseOut,
            }],
        };
        let (created, _) = document
            .transact(&[
                add(None, 0.0),
                Operation::SetPrototype {
                    page: PAGE,
                    prototype,
                },
            ])
            .expect("valid state and transition");
        assert!(created.validate().is_ok());

        let (deleted, _) = created
            .transact(&[Operation::DeleteNode {
                page: PAGE,
                node: NodeId(1),
            }])
            .expect("deleting a target removes its prototype references");
        assert!(deleted.pages[0].prototype.transitions.is_empty());
        assert!(deleted.pages[0].prototype.states[1].overrides.is_empty());
        assert!(deleted.validate().is_ok());

        let invalid = Prototype {
            initial: INITIAL_STATE,
            states: vec![
                Prototype::default().states[0].clone(),
                PrototypeState {
                    id: PrototypeStateId(1),
                    name: "Missing".into(),
                    overrides: vec![NodeOverride::new(NodeId(999))],
                },
            ],
            transitions: Vec::new(),
        };
        assert!(
            document
                .transact(&[Operation::SetPrototype {
                    page: PAGE,
                    prototype: invalid,
                }])
                .is_err()
        );
        assert_eq!(document, Document::empty("prototype"));
    }

    #[test]
    fn shifting_a_draft_gives_what_the_transaction_would() {
        let document = crate::sample_document();
        let page = &document.pages[0];
        let frame = page
            .nodes
            .iter()
            .find(|node| node.children.len() > 1 && node.layout.auto.is_none() && !node.locked)
            .expect("a frame with layers");
        let moved = |nodes: &[&SharedNode], by: f64| -> Vec<Operation> {
            nodes
                .iter()
                .map(|node| Operation::SetBounds {
                    page: page.id,
                    node: node.id,
                    bounds: node.bounds.translated(by, by * 2.0),
                })
                .collect()
        };
        for nodes in [
            vec![frame],
            frame
                .children
                .iter()
                .filter(|node| !node.locked)
                .take(2)
                .collect(),
        ] {
            let (mut draft, _) = document.transact(&moved(&nodes, 3.0)).unwrap();
            assert!(draft.shift(&moved(&nodes, 40.0)));
            assert_eq!(draft, document.transact(&moved(&nodes, 40.0)).unwrap().0);
        }
        // Anything but a move needs the whole transaction.
        let mut resized = moved(&[frame], 5.0);
        if let Operation::SetBounds { bounds, .. } = &mut resized[0] {
            bounds.width += 1.0;
        }
        let mut draft = document.clone();
        assert!(!draft.shift(&resized));
        assert!(!draft.shift(&[Operation::SetVisible {
            page: page.id,
            node: frame.id,
            visible: false,
        }]));
        assert_eq!(draft, document);
    }

    #[test]
    fn a_gradient_replaces_the_fill_and_the_other_way_round() {
        let document = crate::sample_document();
        let page = document.pages[0].id;
        let node = document.pages[0].nodes[0].id;
        let (red, blue) = (Color::rgb(200, 0, 0), Color::rgb(0, 0, 200));
        let gradient = crate::Gradient::between(crate::GradientKind::Free, 0.0, red, blue);
        let set = |gradient: &crate::Gradient| Operation::SetGradient {
            page,
            node,
            gradient: gradient.clone(),
        };
        let (blended, _) = document.transact(&[set(&gradient)]).unwrap();
        let painted = blended.pages[0].node(node).unwrap();
        assert_eq!(painted.fill, Some(red));
        assert_eq!(painted.gradient.as_ref(), Some(&gradient));
        let plain = Operation::SetFill {
            page,
            node,
            fill: Some(blue),
        };
        let (plain, _) = blended.transact(&[plain]).unwrap();
        assert_eq!(plain.pages[0].node(node).unwrap().gradient, None);
        let mut broken = gradient;
        broken.stops.truncate(1);
        assert!(document.transact(&[set(&broken)]).is_err());
    }

    #[test]
    fn operations_round_trip_through_json_with_stable_names() {
        let operations = vec![
            Operation::AddColorStyle {
                name: "Primario".into(),
                color: Color::rgb(1, 2, 3),
                gradient: None,
            },
            Operation::AddPreset {
                name: "Tarjeta".into(),
                look: crate::Look::of(&crate::sample_document().pages[0].nodes[0]),
            },
            Operation::UpdatePreset {
                preset: crate::StyleId(3),
                name: "Tarjeta".into(),
                look: crate::Look::of(&crate::sample_document().pages[0].nodes[0]),
            },
            Operation::ApplyPreset {
                page: PAGE,
                node: NodeId(1),
                preset: crate::StyleId(3),
            },
            Operation::AddTextStyle {
                name: "Título".into(),
                style: Default::default(),
            },
            Operation::UpdateColorStyle {
                style: crate::StyleId(1),
                name: "Primario".into(),
                color: Color::rgb(1, 2, 3),
                gradient: None,
            },
            Operation::UpdateTextStyle {
                style: crate::StyleId(2),
                name: "Título".into(),
                text: Default::default(),
            },
            Operation::DeleteStyle {
                style: crate::StyleId(1),
            },
            Operation::LinkStyle {
                page: PAGE,
                node: NodeId(1),
                slot: crate::StyleSlot::Fill,
                style: Some(crate::StyleId(1)),
            },
            Operation::CreateComponent {
                page: PAGE,
                node: NodeId(1),
            },
            Operation::AddInstance {
                page: PAGE,
                parent: None,
                main: NodeId(1),
                x: 1.0,
                y: 2.0,
            },
            Operation::DetachInstance {
                page: PAGE,
                node: NodeId(1),
            },
            Operation::ResetOverrides {
                page: PAGE,
                node: NodeId(1),
            },
            Operation::SetVariantProperties {
                page: PAGE,
                node: NodeId(1),
                properties: [("Estado".to_owned(), "Hover".to_owned())].into(),
            },
            Operation::SetInstanceMain {
                page: PAGE,
                node: NodeId(1),
                main: NodeId(2),
            },
            Operation::AddVariant {
                page: PAGE,
                node: NodeId(1),
            },
            Operation::SetLayout {
                page: PAGE,
                node: NodeId(1),
                layout: crate::NodeLayout::default(),
            },
            Operation::AddFontAsset {
                family: "Lobster".into(),
                data: vec![0, 1, 0, 0],
            },
            Operation::AddImageAsset {
                data: vec![1, 2, 3],
            },
            Operation::SetImageScaleMode {
                page: PAGE,
                node: NodeId(1),
                scale_mode: crate::ImageScaleMode::Fit,
            },
            Operation::SetText {
                page: PAGE,
                node: NodeId(1),
                content: "Hola".into(),
            },
            Operation::SetTextStyle {
                page: PAGE,
                node: NodeId(1),
                style: Default::default(),
            },
            Operation::SetCornerRadius {
                page: PAGE,
                node: NodeId(1),
                corner_radius: 4.0,
            },
            Operation::SetVisible {
                page: PAGE,
                node: NodeId(1),
                visible: false,
            },
            Operation::SetLocked {
                page: PAGE,
                node: NodeId(1),
                locked: true,
            },
            Operation::SetMark {
                page: PAGE,
                node: NodeId(1),
                mark: Some(crate::Mark::Green),
            },
            Operation::ReorderNode {
                page: PAGE,
                node: NodeId(1),
                index: 2,
            },
            Operation::MoveNode {
                page: PAGE,
                node: NodeId(1),
                parent: Some(NodeId(2)),
                index: Some(0),
            },
            Operation::GroupNodes {
                page: PAGE,
                nodes: vec![NodeId(1)],
                name: "g".into(),
            },
            Operation::UngroupNode {
                page: PAGE,
                node: NodeId(1),
            },
            Operation::SetClipsContent {
                page: PAGE,
                node: NodeId(1),
                clips_content: true,
            },
            add(None, 1.0),
            Operation::DuplicateNode {
                page: PAGE,
                node: NodeId(1),
                dx: 10.0,
                dy: 10.0,
            },
            Operation::DeleteNode {
                page: PAGE,
                node: NodeId(1),
            },
            Operation::SetBounds {
                page: PAGE,
                node: NodeId(1),
                bounds: Rect::new(1.0, 2.0, 3.0, 4.0),
            },
            Operation::SetRotation {
                page: PAGE,
                node: NodeId(1),
                rotation: 30.0,
            },
            Operation::SetName {
                page: PAGE,
                node: NodeId(1),
                name: "a".into(),
            },
            Operation::SetFill {
                page: PAGE,
                node: NodeId(1),
                fill: None,
            },
            Operation::SetGradient {
                page: PAGE,
                node: NodeId(1),
                gradient: crate::Gradient::between(
                    crate::GradientKind::Angular,
                    45.0,
                    Color::rgb(1, 2, 3),
                    Color::rgb(4, 5, 6),
                ),
            },
            Operation::SetEffects {
                page: PageId(1),
                node: NodeId(1),
                effects: vec![crate::Effect::new(crate::EffectKind::DropShadow)],
            },
            Operation::SetStroke {
                page: PAGE,
                node: NodeId(1),
                stroke: None,
            },
            Operation::ConvertToPath {
                page: PAGE,
                node: NodeId(1),
            },
            Operation::SetPath {
                page: PAGE,
                node: NodeId(1),
                path: test_path(),
            },
            Operation::SetOpacity {
                page: PAGE,
                node: NodeId(1),
                opacity: 0.5,
            },
            key(1, 0, 1.0),
            Operation::RemoveKeyframe {
                page: PAGE,
                node: NodeId(1),
                property: Property::Opacity,
                time_ms: 0,
            },
            Operation::SetMorphKeyframe {
                page: PAGE,
                node: NodeId(1),
                time_ms: 0,
                path: test_path(),
                easing: Easing::EaseOut,
            },
            Operation::RemoveMorphKeyframe {
                page: PAGE,
                node: NodeId(1),
                time_ms: 0,
            },
            Operation::SetPaintKeyframe {
                page: PAGE,
                sequence: Some(SequenceId(1)),
                node: NodeId(1),
                time_ms: 0,
                value: crate::PaintValue::Stroke { stroke: None },
                easing: Easing::EaseOut,
            },
            Operation::RemovePaintKeyframe {
                page: PAGE,
                sequence: None,
                node: NodeId(1),
                part: crate::PaintPart::Fill,
                time_ms: 0,
            },
            Operation::SetRoute {
                page: PAGE,
                sequence: None,
                node: NodeId(1),
                bends: vec![crate::Bend::default()],
                faces: true,
            },
            Operation::SetDuration {
                page: PAGE,
                duration_ms: 10,
            },
            Operation::SetPrototype {
                page: PAGE,
                prototype: Prototype::default(),
            },
            Operation::AddSequence {
                page: PAGE,
                parent: None,
                sequence: SequenceId(1),
                name: "intro".into(),
                offset_ms: 0,
                duration_ms: 1000,
            },
            Operation::RemoveSequence {
                page: PAGE,
                sequence: SequenceId(1),
            },
            Operation::SetSequenceTiming {
                page: PAGE,
                sequence: SequenceId(1),
                offset_ms: 100,
                duration_ms: 500,
            },
            Operation::SetSequenceKeyframe {
                page: PAGE,
                sequence: SequenceId(1),
                node: NodeId(1),
                property: Property::X,
                time_ms: 0,
                value: 1.0,
                easing: Easing::EaseIn,
            },
            Operation::RemoveSequenceKeyframe {
                page: PAGE,
                sequence: SequenceId(1),
                node: NodeId(1),
                property: Property::X,
                time_ms: 0,
            },
            Operation::SetSequenceMorphKeyframe {
                page: PAGE,
                sequence: SequenceId(1),
                node: NodeId(1),
                time_ms: 0,
                path: test_path(),
                easing: Easing::EaseInOut,
            },
            Operation::RemoveSequenceMorphKeyframe {
                page: PAGE,
                sequence: SequenceId(1),
                node: NodeId(1),
                time_ms: 0,
            },
        ];
        let mut names = Vec::new();
        for operation in &operations {
            let json = serde_json::to_value(operation).expect("serializes");
            names.push(json["op"].as_str().expect("tag").to_owned());
            let back: Operation = serde_json::from_value(json).expect("deserializes");
            assert_eq!(&back, operation);
        }
        assert_eq!(names, Operation::NAMES);
        assert!(serde_json::from_str::<Operation>(r#"{"op":"run_script"}"#).is_err());
    }
}
