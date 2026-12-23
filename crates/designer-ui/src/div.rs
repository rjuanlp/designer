//! The box that everything is built with, and the free drawing area.

use std::{cell::Cell, rc::Rc};

use crate::{
    AnyElement, App, BorderStyle, Bounds, ClickEvent, CursorStyle, DispatchPhase, Element,
    ElementId, FocusHandle, GlobalElementId, Hitbox, HitboxBehavior, InspectorElementId,
    IntoElement, KeyDownEvent, LayoutId, MouseButton, MouseDownEvent, MouseUpEvent, ParentElement,
    Pixels, ScrollWheelEvent, StyleRefinement, Styled, Window, quad,
};

type Listener<E> = Box<dyn Fn(&E, &mut Window, &mut App)>;

/// What an element answers to.
#[derive(Default)]
pub struct Interactivity {
    pub(crate) id: Option<ElementId>,
    pub(crate) style: StyleRefinement,
    hover: Option<Box<StyleRefinement>>,
    focus: Option<FocusHandle>,
    occludes: bool,
    mouse_down: Vec<(MouseButton, Listener<MouseDownEvent>)>,
    scroll: Vec<Listener<ScrollWheelEvent>>,
    key_down: Vec<Listener<KeyDownEvent>>,
    click: Vec<Listener<ClickEvent>>,
}

impl Interactivity {
    /// Whether the pointer matters to it.
    fn needs_hitbox(&self) -> bool {
        self.hover.is_some()
            || self.focus.is_some()
            || self.occludes
            || self.style.cursor.is_some()
            || !self.mouse_down.is_empty()
            || !self.scroll.is_empty()
            || !self.click.is_empty()
    }

    pub(crate) fn prepaint(&self, bounds: Bounds<Pixels>, window: &mut Window) -> Option<Hitbox> {
        if let Some(focus) = &self.focus {
            window.add_tab_stop(focus);
        }
        self.needs_hitbox().then(|| {
            let behavior = if self.occludes {
                HitboxBehavior::BlockMouse
            } else {
                HitboxBehavior::Normal
            };
            window.insert_hitbox(bounds, behavior)
        })
    }

    pub(crate) fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        bounds: Bounds<Pixels>,
        hitbox: Option<&Hitbox>,
        window: &mut Window,
        cx: &mut App,
        content: impl FnOnce(&mut Window, &mut App),
    ) {
        if let (Some(hover), Some(hitbox)) = (self.hover.take(), hitbox) {
            window.watch_hover(hitbox);
            if hitbox.is_hovered(window) {
                self.style.paint_over(&hover);
            }
        }
        if let (Some(cursor), Some(hitbox)) = (self.style.cursor, hitbox) {
            window.set_cursor_style(cursor, hitbox);
        }
        let node = window.enter_key_node(self.focus.as_ref(), std::mem::take(&mut self.key_down));
        if let Some(hitbox) = hitbox {
            self.listen(id, bounds, hitbox, window);
        }
        let opacity = self.style.opacity.unwrap_or(1.0);
        window.with_opacity(opacity, bounds, |window| {
            paint_box(&self.style, bounds, window);
            window.with_text_refinement(&self.style.text, |window| {
                if self.style.clips() {
                    let radius = self.style.radius.unwrap_or_default();
                    let border = self.style.layout.border;
                    let inner = inset(bounds, border);
                    window.with_clip(inner, radius, |window| content(window, cx));
                } else {
                    content(window, cx);
                }
            });
        });
        window.leave_key_node(node);
    }

    fn listen(
        &mut self,
        id: Option<&GlobalElementId>,
        bounds: Bounds<Pixels>,
        hitbox: &Hitbox,
        window: &mut Window,
    ) {
        if !self.mouse_down.is_empty() {
            let (hitbox, listeners) = (hitbox.clone(), std::mem::take(&mut self.mouse_down));
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase.bubble() && hitbox.is_hovered(window) {
                    for (button, listener) in &listeners {
                        if *button == event.button {
                            listener(event, window, cx);
                        }
                    }
                }
            });
        }
        if !self.scroll.is_empty() {
            let (hitbox, listeners) = (hitbox.clone(), std::mem::take(&mut self.scroll));
            window.on_mouse_event(move |event: &ScrollWheelEvent, phase, window, cx| {
                if phase.bubble() && hitbox.is_hovered(window) {
                    for listener in &listeners {
                        listener(event, window, cx);
                    }
                }
            });
        }
        if let (Some(id), false) = (id, self.click.is_empty()) {
            // The press has to begin and end here, maybe some frames apart.
            let pressed: Rc<Cell<bool>> = window.with_element_state(id, |state, _| {
                let state: Rc<Cell<bool>> = state.unwrap_or_default();
                (state.clone(), state)
            });
            let listeners = Rc::new(std::mem::take(&mut self.click));
            if let Some(focus) = self.focus.clone() {
                let listeners = listeners.clone();
                window.on_focused_key(Box::new(move |event, window, cx| {
                    let keys = event.keystroke.modifiers;
                    if focus.is_focused(window)
                        && !event.is_held
                        && !keys.control
                        && !keys.alt
                        && matches!(event.keystroke.key.as_str(), "enter" | "space")
                    {
                        cx.stop_propagation();
                        for listener in listeners.iter() {
                            listener(
                                &ClickEvent {
                                    modifiers: keys,
                                    bounds,
                                },
                                window,
                                cx,
                            );
                        }
                    }
                }));
            }
            let (press, over) = (pressed.clone(), hitbox.clone());
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, _| {
                if phase.bubble() && event.button == MouseButton::Left && over.is_hovered(window) {
                    press.set(true);
                }
            });
            let over = hitbox.clone();
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if event.button != MouseButton::Left {
                    return;
                }
                if phase == DispatchPhase::Capture {
                    if !over.is_hovered(window) {
                        pressed.set(false);
                    }
                } else if pressed.replace(false) {
                    let click = ClickEvent {
                        modifiers: event.modifiers,
                        bounds,
                    };
                    for listener in listeners.iter() {
                        listener(&click, window, cx);
                    }
                }
            });
        }
        if let Some(focus) = self.focus.clone() {
            let hitbox = hitbox.clone();
            window.on_mouse_event(move |_: &MouseDownEvent, phase, window, _| {
                // The innermost element that takes the focus keeps it.
                if phase.bubble() && hitbox.is_hovered(window) && !window.default_prevented() {
                    window.focus(&focus);
                    window.prevent_default();
                }
            });
        }
    }
}

fn side(length: taffy::LengthPercentage) -> f32 {
    // Borders are only ever set in pixels.
    length.into_raw().value()
}

fn inset(bounds: Bounds<Pixels>, border: taffy::Rect<taffy::LengthPercentage>) -> Bounds<Pixels> {
    let (left, top) = (side(border.left), side(border.top));
    Bounds::new(
        crate::point(
            bounds.origin.x + Pixels(left),
            bounds.origin.y + Pixels(top),
        ),
        crate::size(
            bounds.size.width - Pixels(left + side(border.right)),
            bounds.size.height - Pixels(top + side(border.bottom)),
        ),
    )
}

fn paint_box(style: &StyleRefinement, bounds: Bounds<Pixels>, window: &mut Window) {
    let radius = style.radius.unwrap_or_default();
    for shadow in style.shadows.iter().rev() {
        window.paint_shadow(bounds, radius, shadow);
    }
    let border = style.layout.border;
    if style.background.is_some() || style.border_color.is_some() {
        window.paint_quad(quad(
            bounds,
            radius,
            style.background.unwrap_or_default(),
            crate::Edges {
                top: Pixels(side(border.top)),
                right: Pixels(side(border.right)),
                bottom: Pixels(side(border.bottom)),
                left: Pixels(side(border.left)),
            },
            style.border_color.unwrap_or_default(),
            BorderStyle::Solid,
        ));
    }
}

/// Elements that answer to the mouse and the keyboard.
pub trait InteractiveElement: Sized {
    /// What it answers to.
    fn interactivity(&mut self) -> &mut Interactivity;

    /// Give it a name, which lets it keep something between frames.
    fn id(mut self, id: impl Into<ElementId>) -> Stateful<Self> {
        self.interactivity().id = Some(id.into());
        Stateful(self)
    }
    /// Take the keyboard focus when it is pressed.
    fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.interactivity().focus = Some(focus.clone());
        self
    }
    /// A name for key bindings. They are not there yet, so it does nothing.
    fn key_context(self, _name: &'static str) -> Self {
        self
    }
    /// How it looks with the pointer over it. The layout stays.
    fn hover(mut self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.interactivity().hover = Some(Box::new(f(StyleRefinement::default())));
        self
    }
    /// Keep the mouse from what is behind.
    fn occlude(mut self) -> Self {
        self.interactivity().occludes = true;
        self
    }
    /// Know when a button goes down on it.
    fn on_mouse_down(
        mut self,
        button: MouseButton,
        listener: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.interactivity()
            .mouse_down
            .push((button, Box::new(listener)));
        self
    }
    /// Know when the wheel turns over it.
    fn on_scroll_wheel(
        mut self,
        listener: impl Fn(&ScrollWheelEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.interactivity().scroll.push(Box::new(listener));
        self
    }
    /// Know when a key goes down with the focus in it.
    fn on_key_down(
        mut self,
        listener: impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.interactivity().key_down.push(Box::new(listener));
        self
    }
}

/// Elements with a name.
pub trait StatefulInteractiveElement: InteractiveElement {
    /// Know when it is pressed.
    fn on_click(mut self, listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.interactivity().click.push(Box::new(listener));
        self
    }
}

/// An element with a name.
pub struct Stateful<E>(E);

impl<E: InteractiveElement> InteractiveElement for Stateful<E> {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.0.interactivity()
    }
}
impl<E: InteractiveElement> StatefulInteractiveElement for Stateful<E> {}
impl<E: Styled> Styled for Stateful<E> {
    fn style(&mut self) -> &mut StyleRefinement {
        self.0.style()
    }
}
impl<E: ParentElement> ParentElement for Stateful<E> {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.0.extend(elements);
    }
}
impl<E: Element> IntoElement for Stateful<E> {
    type Element = E;
    fn into_element(self) -> E {
        self.0
    }
}

/// A box with other elements inside.
#[derive(Default)]
pub struct Div {
    interactivity: Interactivity,
    children: Vec<AnyElement>,
}

/// An empty box.
pub fn div() -> Div {
    Div::default()
}

impl Styled for Div {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.interactivity.style
    }
}
impl InteractiveElement for Div {
    fn interactivity(&mut self) -> &mut Interactivity {
        &mut self.interactivity
    }
}
impl ParentElement for Div {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}
impl IntoElement for Div {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Div {
    type RequestLayoutState = ();
    type PrepaintState = Option<Hitbox>;

    fn id(&self) -> Option<ElementId> {
        self.interactivity.id.clone()
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let children: Vec<_> = window.with_text_refinement(&self.interactivity.style.text, |w| {
            self.children
                .iter_mut()
                .map(|child| child.request_layout(w, cx))
                .collect()
        });
        let layout = self.interactivity.style.layout.clone();
        (window.request_layout(layout, &children), ())
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Hitbox> {
        let hitbox = self.interactivity.prepaint(bounds, window);
        let style = &self.interactivity.style;
        let clip = style.clips().then_some(bounds);
        // A list builds its rows here, and they take this style too.
        window.with_text_refinement(&style.text, |window| {
            window.with_mask(clip, |window| {
                for child in &mut self.children {
                    child.prepaint(window, cx);
                }
            });
        });
        hitbox
    }
    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Option<Hitbox>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let children = &mut self.children;
        self.interactivity
            .paint(id, bounds, hitbox.as_ref(), window, cx, |window, cx| {
                for child in children {
                    child.paint(window, cx);
                }
            });
    }
}

type Prepaint<T> = Box<dyn FnOnce(Bounds<Pixels>, &mut Window, &mut App) -> T>;
type Paint<T> = Box<dyn FnOnce(Bounds<Pixels>, T, &mut Window, &mut App)>;

/// An area drawn by the program.
pub struct Canvas<T> {
    prepaint: Option<Prepaint<T>>,
    paint: Option<Paint<T>>,
    style: StyleRefinement,
}

/// An area drawn by the program, in two steps.
pub fn canvas<T>(
    prepaint: impl FnOnce(Bounds<Pixels>, &mut Window, &mut App) -> T + 'static,
    paint: impl FnOnce(Bounds<Pixels>, T, &mut Window, &mut App) + 'static,
) -> Canvas<T> {
    Canvas {
        prepaint: Some(Box::new(prepaint)),
        paint: Some(Box::new(paint)),
        style: StyleRefinement::default(),
    }
}

impl<T> Styled for Canvas<T> {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}
impl<T: 'static> IntoElement for Canvas<T> {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}
impl<T: 'static> Element for Canvas<T> {
    type RequestLayoutState = ();
    type PrepaintState = Option<T>;

    fn id(&self) -> Option<ElementId> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, ()) {
        (window.request_layout(self.style.layout.clone(), &[]), ())
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<T> {
        self.prepaint.take().map(|f| f(bounds, window, cx))
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        state: &mut Option<T>,
        window: &mut Window,
        cx: &mut App,
    ) {
        paint_box(&self.style, bounds, window);
        if let (Some(paint), Some(state)) = (self.paint.take(), state.take()) {
            paint(bounds, state, window, cx);
        }
    }
}

impl From<CursorStyle> for winit::window::CursorIcon {
    fn from(cursor: CursorStyle) -> Self {
        match cursor {
            CursorStyle::Arrow => Self::Default,
            CursorStyle::PointingHand => Self::Pointer,
            CursorStyle::IBeam => Self::Text,
            CursorStyle::Crosshair => Self::Crosshair,
        }
    }
}
