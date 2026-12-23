//! What the user does.

use crate::{Bounds, Pixels, Point, px};

/// Keys held while something else happens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    /// Control.
    pub control: bool,
    /// Alt.
    pub alt: bool,
    /// Shift.
    pub shift: bool,
    /// The Windows key.
    pub platform: bool,
}

impl Modifiers {
    /// Whether any is held.
    pub fn modified(&self) -> bool {
        self.control || self.alt || self.shift || self.platform
    }
}

/// A button of the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    /// The main one.
    Left,
    /// The one for menus.
    Right,
    /// The wheel.
    Middle,
}

/// A button went down.
#[derive(Clone, Debug)]
pub struct MouseDownEvent {
    /// Which one.
    pub button: MouseButton,
    /// Where.
    pub position: Point<Pixels>,
    /// With what keys.
    pub modifiers: Modifiers,
    /// Which one of several quick presses in the same place, from 1.
    pub click_count: usize,
}

/// A button went up.
#[derive(Clone, Debug)]
pub struct MouseUpEvent {
    /// Which one.
    pub button: MouseButton,
    /// Where.
    pub position: Point<Pixels>,
    /// With what keys.
    pub modifiers: Modifiers,
    /// Which one of several quick presses in the same place, from 1.
    pub click_count: usize,
}

/// Files that were dropped on the window.
#[derive(Clone, Debug, Default)]
pub struct ExternalPaths(pub(crate) Vec<std::path::PathBuf>);

impl ExternalPaths {
    /// Where they are.
    pub fn paths(&self) -> &[std::path::PathBuf] {
        &self.0
    }
}

/// Files were dropped somewhere.
#[derive(Clone, Debug)]
pub(crate) struct DropEvent(pub ExternalPaths);

/// The pointer moved.
#[derive(Clone, Debug)]
pub struct MouseMoveEvent {
    /// Where it is.
    pub position: Point<Pixels>,
    /// The button held, if any.
    pub pressed_button: Option<MouseButton>,
    /// With what keys.
    pub modifiers: Modifiers,
}

impl MouseMoveEvent {
    /// Whether the main button is held.
    pub fn dragging(&self) -> bool {
        self.pressed_button == Some(MouseButton::Left)
    }
}

/// How far the wheel turned.
#[derive(Clone, Copy, Debug)]
pub enum ScrollDelta {
    /// Exactly, as a touchpad does.
    Pixels(Point<Pixels>),
    /// In lines of text, as a wheel does.
    Lines(Point<f32>),
}

impl ScrollDelta {
    /// The distance for lines of a height.
    pub fn pixel_delta(&self, line_height: Pixels) -> Point<Pixels> {
        match self {
            Self::Pixels(delta) => *delta,
            Self::Lines(delta) => Point {
                x: line_height * delta.x,
                y: line_height * delta.y,
            },
        }
    }
}

/// The wheel turned.
#[derive(Clone, Debug)]
pub struct ScrollWheelEvent {
    /// Where the pointer is.
    pub position: Point<Pixels>,
    /// How far.
    pub delta: ScrollDelta,
    /// With what keys.
    pub modifiers: Modifiers,
}

/// A key with the others held.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Keystroke {
    /// The keys held.
    pub modifiers: Modifiers,
    /// Its name in lower case, such as `a`, `enter` or `left`.
    pub key: String,
    /// What it writes, if anything.
    pub key_char: Option<String>,
}

/// A key went down.
#[derive(Clone, Debug)]
pub struct KeyDownEvent {
    /// Which one.
    pub keystroke: Keystroke,
    /// Whether it repeats because it is held.
    pub is_held: bool,
}

/// A key went up.
#[derive(Clone, Debug)]
pub struct KeyUpEvent {
    /// Which one.
    pub keystroke: Keystroke,
}

/// An element was pressed, with the mouse or the keyboard.
#[derive(Clone, Debug)]
pub struct ClickEvent {
    pub(crate) modifiers: Modifiers,
    pub(crate) bounds: Bounds<Pixels>,
    pub(crate) count: usize,
}

impl ClickEvent {
    /// The keys held.
    pub fn modifiers(&self) -> Modifiers {
        self.modifiers
    }
    /// Which one of several quick presses in the same place, from 1.
    pub fn click_count(&self) -> usize {
        self.count
    }
    /// The middle of the element.
    pub fn position(&self) -> Point<Pixels> {
        let Bounds { origin, size } = self.bounds;
        Point {
            x: origin.x + px(size.width.0 / 2.0),
            y: origin.y + px(size.height.0 / 2.0),
        }
    }
}

/// Events reach the listeners twice: from the outside in, and back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DispatchPhase {
    /// From the outside in.
    Capture,
    /// From the inside out.
    Bubble,
}

impl DispatchPhase {
    /// Whether it is on the way out.
    pub fn bubble(self) -> bool {
        self == Self::Bubble
    }
}
