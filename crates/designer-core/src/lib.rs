//! Designer document model.
//!
//! This crate has no UI, GPU or I/O dependency. It holds the typed node tree,
//! keyframe animation with deterministic evaluation, the typed operations that
//! change a document as atomic transactions, and a built-in sample document.
//! Layout, components and text shaping are not implemented yet. History and
//! `.dsg` persistence live in `designer-engine`.

mod animation;
pub mod benchmark;
mod command;
pub mod components;
pub mod effects;
mod export;
pub mod fonts;
mod gradient;
pub mod images;
pub mod layout;
mod model;
mod paints;
mod prototype;
mod sample;
mod structure;
pub mod styles;
mod text;
pub mod turn;
pub use components::{ComponentRole, Overridable};
pub use effects::{Effect, EffectKind, MAX_EFFECTS};
pub use export::{ExportFormat, ExportOrder};
pub use fonts::{FontAsset, FontFormat, MAX_FONT_BYTES, MAX_FONTS};
pub use gradient::{Gradient, GradientKind, GradientStop, MAX_GRADIENT_STOPS};
pub use images::{
    AssetId, ImageAsset, ImageFormat, ImageScaleMode, MAX_ASSETS, MAX_IMAGE_BYTES, MAX_IMAGE_SIDE,
};
pub use layout::{
    AutoLayout, HorizontalConstraint, LayoutAlign, LayoutDirection, LayoutJustify, NodeLayout,
    Padding, VerticalConstraint,
};
pub use styles::{ColorStyle, Look, Preset, StyleId, StyleRefs, StyleSlot, Styles, TextStyleDef};
pub use text::*;

pub use animation::{
    Animation, Easing, Keyframe, MAX_DURATION_MS, MAX_KEYS_PER_TRACK, MAX_SEQUENCE_DEPTH,
    MAX_SEQUENCES, MorphKeyframe, MorphTrack, Property, Sequence, SequenceId, Track,
};
pub use command::{
    CommandError, MAX_NAME_CHARS, MAX_OPERATIONS, MAX_PAGES, MAX_TEXT_CHARS, Operation,
};
pub use model::{
    Color, Document, FamilyUses, MAX_PATH_SEGMENTS, Mark, ModelError, Node, NodeId, NodeKind, Page,
    PageId, PathContour, PathData, PathPoint, PathSegment, Rect, SharedNode, SharedPage, Stroke,
    StrokeAlign, StrokeSides,
};
pub use paints::{Bend, Leg, PaintKeyframe, PaintPart, PaintTrack, PaintValue, Route, legs};
pub use prototype::{
    DEFAULT_PROTOTYPE_DURATION_MS, FillOverride, INITIAL_STATE, MAX_NODE_OVERRIDES,
    MAX_PROTOTYPE_STATES, MAX_PROTOTYPE_TRANSITIONS, NodeOverride, Prototype, PrototypeState,
    PrototypeStateId, PrototypeTransition, PrototypeTrigger, StrokeOverride,
    interpolate_prototype_pages,
};
pub use sample::sample_document;
pub use turn::{MAX_ROTATION, Placement, Turn};
