//! Designer's own interface layer.
//!
//! It offers the part of GPUI that Designer uses with the same names and the
//! same signatures, so the interface can be built with either of them. What
//! is behind is different: the window, its text and the canvas are one Vello
//! scene, drawn at once on one device.
//!
//! It does not have what Designer does not use. Of what it has, an underline
//! or a text with several looks in one line are not drawn, and the questions
//! over a window are not in the tree of assistive technology.

mod action;
mod app;
mod color;
mod compositor;
mod div;
mod element;
mod events;
mod geometry;
mod image;
mod list;
mod overlay;
mod paint;
mod platform;
mod scroll;
mod style;
mod task;
#[cfg(test)]
mod tests;
mod text;
mod window;

pub use action::{Action, KeyBinding, NoAction};
pub use anyhow::Result;
pub use app::{
    App, AppContext, ClipboardItem, Context, Entity, EntityId, KeystrokeEvent, PathPromptOptions,
    Subscription, WeakEntity,
};
pub use color::{Hsla, Rgba, rgb, rgba, transparent_black};
pub use div::{
    Canvas, Div, InteractiveElement, Interactivity, Stateful, StatefulInteractiveElement, canvas,
    div,
};
pub use element::{
    AnyElement, AnyView, Element, ElementId, FluentBuilder, GlobalElementId, InspectorElementId,
    IntoElement, LayoutId, ParentElement, Render, ViewElement,
};
pub use events::{
    ClickEvent, DispatchPhase, ExternalPaths, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollDelta, ScrollWheelEvent,
};
pub use geometry::{Bounds, Length, Pixels, Point, Size, point, px, relative, size};
pub use image::{
    AssetSource, DevicePixels, ImageSource, Img, ObjectFit, RenderImage, Resource, Svg, img, svg,
};
pub use list::{
    ItemSize, ListState, ScrollStrategy, UniformList, UniformListScrollHandle,
    UniformListScrollState, uniform_list,
};
pub use overlay::{Anchored, PromptLevel, anchored};
pub use paint::{
    Background, ContentMask, Corner, Corners, LinearColorStop, Path, PathBuilder,
    linear_color_stop, linear_gradient,
};
pub use platform::Application;
pub use scroll::ScrollHandle;
pub use style::{
    BoxShadow, CursorStyle, Font, FontFallbacks, FontFeatures, FontStyle, FontWeight, Position,
    Style, StyleRefinement, Styled, TextAlign, TextStyle,
};
pub use task::{AsyncApp, AsyncWindowContext, BackgroundExecutor, Flatten, Task};
pub use text::{
    ShapedLine, SharedString, StrikethroughStyle, TextElement, TextRun, TextSystem, UnderlineStyle,
    WrappedLine,
};
pub use window::{
    BorderStyle, Edges, ElementInputHandler, EntityInputHandler, FocusHandle, Graphics, Hitbox,
    HitboxBehavior, PaintQuad, TitlebarOptions, UTF16Selection, Window, WindowBounds,
    WindowOptions, fill, quad,
};

/// The traits that almost every view needs.
pub mod prelude {
    pub use crate::{
        AppContext as _, Context, Element, FluentBuilder, InteractiveElement, IntoElement,
        ParentElement, Render, StatefulInteractiveElement, Styled,
    };
}
