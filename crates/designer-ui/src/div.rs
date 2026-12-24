//! The box that everything is built with, and the free drawing area.

use std::{any::TypeId, cell::Cell, rc::Rc};

use crate::{
    Action, AnyElement, AnyView, App, Bounds, ClickEvent, CursorStyle, DispatchPhase, Element,
    ElementId, FocusHandle, GlobalElementId, Hitbox, HitboxBehavior, InspectorElementId,
    IntoElement, KeyDownEvent, KeyUpEvent, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, Point, ScrollHandle, ScrollWheelEvent, SharedString, Size,
    StyleRefinement, Styled, Window, events::DropEvent, overlay::TipBuilder, point, px, quad, size,
    window::Keys,
};

type Listener<E> = Box<dyn Fn(&E, &mut Window, &mut App)>;
/// Begins to listen once the area is known.
type Listen = Box<dyn FnOnce(&Hitbox, &mut Window)>;

/// What an element answers to.
#[derive(Default)]
pub struct Interactivity {
    pub(crate) id: Option<ElementId>,
    pub(crate) style: StyleRefinement,
    hover: Option<Box<StyleRefinement>>,
    group_hover: Option<(SharedString, Box<StyleRefinement>)>,
    focused: Option<Box<StyleRefinement>>,
    group: Option<SharedString>,
    focus: Option<FocusHandle>,
    /// Its turn with the Tab key, when it has a focus of its own.
    tab: Option<isize>,
    skips_tab: bool,
    occludes: bool,
    mouse: Vec<Listen>,
    keys: Keys,
    click: Vec<Listener<ClickEvent>>,
    tip: Option<TipBuilder>,
    scrolls: bool,
    scroll: Option<ScrollHandle>,
}

impl Interactivity {
    /// Whether the pointer matters to it.
    fn needs_hitbox(&self) -> bool {
        self.hover.is_some()
            || self.group.is_some()
            || self.focus.is_some()
            || self.occludes
            || self.style.cursor.is_some()
            || !self.mouse.is_empty()
            || !self.click.is_empty()
            || self.tip.is_some()
            || self.scrolls
    }

    /// Hear a kind of mouse event. The function also gets whether the pointer
    /// is over the element.
    fn on_mouse<E: 'static>(
        &mut self,
        listener: impl Fn(&E, DispatchPhase, bool, &mut Window, &mut App) + 'static,
    ) {
        self.mouse.push(Box::new(move |hitbox, window| {
            let hitbox = hitbox.clone();
            window.on_mouse_event(move |event: &E, phase, window, cx| {
                let over = hitbox.is_hovered(window);
                listener(event, phase, over, window, cx);
            });
        }));
    }

    /// Take a place for the focus, the same in every frame.
    fn own_focus(&mut self, id: Option<&GlobalElementId>, window: &mut Window, cx: &mut App) {
        if let (Some(index), Some(id), None) = (self.tab, id, &self.focus) {
            let handle = window.with_element_state(id, |handle: Option<FocusHandle>, _| {
                let handle = handle.unwrap_or_else(|| cx.focus_handle());
                (handle.clone(), handle)
            });
            self.focus = Some(handle.tab_index(index).tab_stop(!self.skips_tab));
        }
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
        if let (Some(focused), Some(focus)) = (self.focused.take(), &self.focus)
            && focus.is_focused(window)
        {
            self.style.paint_over(&focused);
        }
        if let Some((group, hover)) = self.group_hover.take()
            && let Some(area) = window.group(&group)
        {
            window.watch_hover(&area);
            if area.is_hovered(window) {
                self.style.paint_over(&hover);
            }
        }
        if let (Some(hover), Some(hitbox)) = (self.hover.take(), hitbox) {
            window.watch_hover(hitbox);
            if hitbox.is_hovered(window) {
                self.style.paint_over(&hover);
            }
        }
        if let (Some(cursor), Some(hitbox)) = (self.style.cursor, hitbox) {
            window.set_cursor_style(cursor, hitbox);
        }
        let node = window.enter_key_node(self.focus.as_ref(), std::mem::take(&mut self.keys));
        if let Some(hitbox) = hitbox {
            self.listen(id, bounds, hitbox, window);
        }
        let groups = window.groups.len();
        if let (Some(group), Some(hitbox)) = (&self.group, hitbox) {
            window.groups.push((group.clone(), hitbox.index()));
        }
        window.with_opacity(self.style.opacity.unwrap_or(1.0), |window| {
            paint_box(&self.style, bounds, window);
            window.with_text_refinement(&self.style.text, |window| {
                if self.style.clips() {
                    let inner = inset(bounds, self.style.layout.border);
                    window.with_clip(inner, self.style.corners(), |window| content(window, cx));
                } else {
                    content(window, cx);
                }
            });
        });
        window.groups.truncate(groups);
        window.leave_key_node(node);
    }

    fn listen(
        &mut self,
        id: Option<&GlobalElementId>,
        bounds: Bounds<Pixels>,
        hitbox: &Hitbox,
        window: &mut Window,
    ) {
        if let (Some(handle), true) = (self.scroll.clone(), self.scrolls) {
            self.listen_scroll(handle, hitbox, window);
        }
        if let (Some(id), Some(tip)) = (id, self.tip.take()) {
            window.add_tip(hitbox, *id, tip);
        }
        for listen in self.mouse.drain(..) {
            listen(hitbox, window);
        }
        if let (Some(id), false) = (id, self.click.is_empty()) {
            self.listen_click(id, bounds, hitbox, window);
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

    fn listen_scroll(&self, handle: ScrollHandle, hitbox: &Hitbox, window: &mut Window) {
        let (hitbox, line) = (hitbox.clone(), window.text_style().line_height());
        let overflow = self.style.layout.overflow;
        let (across, down) = (
            overflow.x == taffy::Overflow::Scroll,
            overflow.y == taffy::Overflow::Scroll,
        );
        window.on_mouse_event(move |event: &ScrollWheelEvent, phase, window, cx| {
            if !phase.bubble() || !hitbox.is_hovered(window) {
                return;
            }
            let delta = event.delta.pixel_delta(line);
            let by = match (across, down) {
                (true, true) => delta,
                // An ordinary wheel only turns up and down.
                (true, false) if delta.x == px(0.0) => point(delta.y, px(0.0)),
                (true, false) => point(delta.x, px(0.0)),
                _ => point(px(0.0), delta.y),
            };
            if handle.scroll_by(by) {
                cx.stop_propagation();
                window.refresh();
            }
        });
    }

    fn listen_click(
        &mut self,
        id: &GlobalElementId,
        bounds: Bounds<Pixels>,
        hitbox: &Hitbox,
        window: &mut Window,
    ) {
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
                    let click = ClickEvent {
                        modifiers: keys,
                        bounds,
                        count: 1,
                    };
                    for listener in listeners.iter() {
                        listener(&click, window, cx);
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
                    count: event.click_count,
                };
                for listener in listeners.iter() {
                    listener(&click, window, cx);
                }
            }
        });
    }

    /// Find out how far the content moved, once its size is known.
    fn scroll_offset(
        &mut self,
        id: Option<&GlobalElementId>,
        bounds: Bounds<Pixels>,
        children: Vec<Bounds<Pixels>>,
        window: &mut Window,
    ) -> Point<Pixels> {
        let handle = match (&self.scroll, id) {
            (Some(handle), _) => handle.clone(),
            (None, Some(id)) => window.with_element_state(id, |state, _| {
                let state: ScrollHandle = state.unwrap_or_default();
                (state.clone(), state)
            }),
            (None, None) => return Point::default(),
        };
        self.scroll = Some(handle.clone());
        let layout = &self.style.layout;
        let far = |sides: fn(&Bounds<Pixels>) -> Pixels, start: Pixels, end: f32| {
            let last = children.iter().map(sides).fold(start, Pixels::max);
            last - start + px(end)
        };
        let content = size(
            far(
                Bounds::right,
                bounds.left(),
                side(layout.padding.right) + side(layout.border.right),
            ),
            far(
                Bounds::bottom,
                bounds.top(),
                side(layout.padding.bottom) + side(layout.border.bottom),
            ),
        );
        let content = Size {
            width: match layout.overflow.x {
                taffy::Overflow::Scroll => content.width,
                _ => px(0.0),
            },
            height: match layout.overflow.y {
                taffy::Overflow::Scroll => content.height,
                _ => px(0.0),
            },
        };
        handle.measure(bounds, content, children)
    }
}

fn side(length: taffy::LengthPercentage) -> f32 {
    // Borders, and the padding of what scrolls, are only ever set in pixels.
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
    let corners = style.corners();
    window.paint_shadows(bounds, corners, &style.shadows);
    let border = style.layout.border;
    if style.background.is_some() || style.border_color.is_some() {
        window.paint_quad(quad(
            bounds,
            corners,
            style.background.unwrap_or_default(),
            crate::Edges {
                top: Pixels(side(border.top)),
                right: Pixels(side(border.right)),
                bottom: Pixels(side(border.bottom)),
                left: Pixels(side(border.left)),
            },
            style.border_color.unwrap_or_default(),
            style.border_style,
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
    /// Names for key bindings, with spaces in between.
    fn key_context(mut self, names: &'static str) -> Self {
        let names = names.split_whitespace().map(SharedString::from);
        self.interactivity().keys.contexts = names.collect();
        self
    }
    /// Answer to a command.
    fn on_action<A: Action>(
        mut self,
        listener: impl Fn(&A, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.interactivity().keys.actions.push((
            TypeId::of::<A>(),
            Box::new(move |action, window, cx| {
                if let Some(action) = action.downcast_ref() {
                    listener(action, window, cx);
                }
            }),
        ));
        self
    }
    /// How it looks with the pointer over it. The layout stays.
    fn hover(mut self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.interactivity().hover = Some(Box::new(f(StyleRefinement::default())));
        self
    }
    /// How it looks with the keyboard focus.
    fn focus(mut self, f: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.interactivity().focused = Some(Box::new(f(StyleRefinement::default())));
        self
    }
    /// A name for the elements inside that change with the pointer over this.
    fn group(mut self, name: impl Into<SharedString>) -> Self {
        self.interactivity().group = Some(name.into());
        self
    }
    /// How it looks with the pointer over the group around it.
    fn group_hover(
        mut self,
        name: impl Into<SharedString>,
        f: impl FnOnce(StyleRefinement) -> StyleRefinement,
    ) -> Self {
        let style = Box::new(f(StyleRefinement::default()));
        self.interactivity().group_hover = Some((name.into(), style));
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
            .on_mouse(move |event: &MouseDownEvent, phase, over, window, cx| {
                if phase.bubble() && over && event.button == button {
                    listener(event, window, cx);
                }
            });
        self
    }
    /// Know when any button goes down on it, before the elements inside do.
    fn capture_any_mouse_down(
        mut self,
        listener: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.interactivity()
            .on_mouse(move |event, phase, over, window, cx| {
                if phase == DispatchPhase::Capture && over {
                    listener(event, window, cx);
                }
            });
        self
    }
    /// Know when a button goes up on it.
    fn on_mouse_up(
        mut self,
        button: MouseButton,
        listener: impl Fn(&MouseUpEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.interactivity()
            .on_mouse(move |event: &MouseUpEvent, phase, over, window, cx| {
                if phase.bubble() && over && event.button == button {
                    listener(event, window, cx);
                }
            });
        self
    }
    /// Know when a button goes up out of it.
    fn on_mouse_up_out(
        mut self,
        button: MouseButton,
        listener: impl Fn(&MouseUpEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.interactivity()
            .on_mouse(move |event: &MouseUpEvent, phase, over, window, cx| {
                if phase == DispatchPhase::Capture && !over && event.button == button {
                    listener(event, window, cx);
                }
            });
        self
    }
    /// Know when the pointer moves over it.
    fn on_mouse_move(
        mut self,
        listener: impl Fn(&MouseMoveEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.interactivity()
            .on_mouse(move |event, phase, over, window, cx| {
                if phase.bubble() && over {
                    listener(event, window, cx);
                }
            });
        self
    }
    /// Know when the pointer moves, over it or not. For what follows a drag,
    /// that goes on over what covers the element.
    fn on_any_mouse_move(
        mut self,
        listener: impl Fn(&MouseMoveEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.interactivity()
            .on_mouse(move |event, phase, _, window, cx| {
                if phase.bubble() {
                    listener(event, window, cx);
                }
            });
        self
    }
    /// Know when the wheel turns over it.
    fn on_scroll_wheel(
        mut self,
        listener: impl Fn(&ScrollWheelEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.interactivity()
            .on_mouse(move |event, phase, over, window, cx| {
                if phase.bubble() && over {
                    listener(event, window, cx);
                }
            });
        self
    }
    /// Know when files are dropped on it, the only thing that can be.
    fn on_drop(
        mut self,
        listener: impl Fn(&crate::ExternalPaths, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.interactivity()
            .on_mouse(move |event: &DropEvent, phase, over, window, cx| {
                if phase.bubble() && over {
                    cx.stop_propagation();
                    listener(&event.0, window, cx);
                }
            });
        self
    }
    /// Know when a key goes down with the focus in it.
    fn on_key_down(
        mut self,
        listener: impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.interactivity().keys.down.push(Box::new(listener));
        self
    }
    /// Know when a key goes up with the focus in it.
    fn on_key_up(
        mut self,
        listener: impl Fn(&KeyUpEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.interactivity().keys.up.push(Box::new(listener));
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
    /// Take the keyboard focus, with a turn for the Tab key.
    fn tab_index(mut self, index: isize) -> Self {
        self.interactivity().tab = Some(index);
        self
    }
    /// Whether the Tab key stops here.
    fn tab_stop(mut self, stop: bool) -> Self {
        self.interactivity().skips_tab = !stop;
        self
    }
    /// What shows beside the pointer when it rests on it.
    fn tooltip(mut self, build: impl Fn(&mut Window, &mut App) -> AnyView + 'static) -> Self {
        self.interactivity().tip = Some(Rc::new(build));
        self
    }
    /// Let the content move up and down when it does not fit.
    fn overflow_y_scroll(mut self) -> Self {
        let interactivity = self.interactivity();
        interactivity.scrolls = true;
        interactivity.style.layout.overflow.y = taffy::Overflow::Scroll;
        self
    }
    /// Let the content move to the sides when it does not fit.
    fn overflow_x_scroll(mut self) -> Self {
        let interactivity = self.interactivity();
        interactivity.scrolls = true;
        interactivity.style.layout.overflow.x = taffy::Overflow::Scroll;
        self
    }
    /// Move the content from outside.
    fn track_scroll(mut self, handle: &ScrollHandle) -> Self {
        self.interactivity().scroll = Some(handle.clone());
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
    type RequestLayoutState = Vec<LayoutId>;
    type PrepaintState = Option<Hitbox>;

    fn id(&self) -> Option<ElementId> {
        self.interactivity.id.clone()
    }
    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Vec<LayoutId>) {
        self.interactivity.own_focus(id, window, cx);
        let children: Vec<_> = window.with_text_refinement(&self.interactivity.style.text, |w| {
            self.children
                .iter_mut()
                .map(|child| child.request_layout(w, cx))
                .collect()
        });
        let layout = self.interactivity.style.layout.clone();
        (window.add_layout(layout, &children), children)
    }
    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        children: &mut Vec<LayoutId>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Hitbox> {
        let hitbox = self.interactivity.prepaint(bounds, window);
        let moved = if self.interactivity.scrolls {
            let places = children.iter().map(|child| window.layout_bounds(*child));
            let places = places.collect();
            self.interactivity.scroll_offset(id, bounds, places, window)
        } else {
            Point::default()
        };
        let style = &self.interactivity.style;
        let clip = style.clips().then_some(bounds);
        // A list builds its rows here, and they take this style too.
        window.with_text_refinement(&style.text, |window| {
            window.with_mask(clip, |window| {
                let outer = window.offset;
                window.offset = outer + moved;
                for child in &mut self.children {
                    child.prepaint(window, cx);
                }
                window.offset = outer;
            });
        });
        hitbox
    }
    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Vec<LayoutId>,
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
        (window.add_layout(self.style.layout.clone(), &[]), ())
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
            CursorStyle::OpenHand => Self::Grab,
            CursorStyle::ClosedHand => Self::Grabbing,
            CursorStyle::ResizeLeftRight => Self::EwResize,
            CursorStyle::ResizeUpDown => Self::NsResize,
            CursorStyle::ResizeUpLeftDownRight => Self::NwseResize,
            CursorStyle::ResizeUpRightDownLeft => Self::NeswResize,
            // Until there is a picture of it.
            CursorStyle::Turn(_) => Self::Crosshair,
        }
    }
}
