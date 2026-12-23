//! Designer's own interface layer.
//!
//! It offers the part of GPUI that Designer uses with the same names and the
//! same signatures, so the interface can be built with either of them. What
//! is behind is different: the window, its text and the canvas are one Vello
//! scene, drawn at once on one device.
//!
//! This is the trial that decides whether it replaces GPUI. It does not have
//! yet: key bindings and actions, observers and tasks, images and icons,
//! tooltips and layers over the rest, scrolling boxes, file dialogs, and
//! dropped files.

mod app;
mod color;
mod div;
mod element;
mod events;
mod geometry;
mod list;
mod platform;
mod style;
mod text;
mod window;

pub use app::{App, AppContext, ClipboardItem, Context, Entity, Subscription, WeakEntity};
pub use color::{Hsla, Rgba, rgb, rgba, transparent_black};
pub use div::{
    Canvas, Div, InteractiveElement, Interactivity, Stateful, StatefulInteractiveElement, canvas,
    div,
};
pub use element::{
    AnyElement, Element, ElementId, FluentBuilder, GlobalElementId, InspectorElementId,
    IntoElement, LayoutId, ParentElement, Render, ViewElement,
};
pub use events::{
    ClickEvent, DispatchPhase, KeyDownEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ScrollDelta, ScrollWheelEvent,
};
pub use geometry::{Bounds, Length, Pixels, Point, Size, point, px, relative, size};
pub use list::{ListState, ScrollStrategy, UniformList, UniformListScrollHandle, uniform_list};
pub use platform::Application;
pub use style::{BoxShadow, CursorStyle, Font, FontWeight, StyleRefinement, Styled, TextStyle};
pub use text::{
    ShapedLine, SharedString, StrikethroughStyle, TextElement, TextRun, TextSystem, UnderlineStyle,
};
pub use window::{
    BorderStyle, Edges, ElementInputHandler, EntityInputHandler, FocusHandle, Hitbox,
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
