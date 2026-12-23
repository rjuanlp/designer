//! One window: its layout, what it draws and who hears its events.

use std::{
    any::{Any, TypeId},
    collections::HashMap,
    ops::Range,
    rc::Rc,
    sync::{Arc, Mutex},
};

use vello::{
    Scene,
    kurbo::{Affine, BezPath, Rect, RoundedRect, Shape},
    peniko::{BlendMode, Color, Fill},
};

use crate::{
    App, Bounds, BoxShadow, Context, CursorStyle, DispatchPhase, Entity, GlobalElementId, Hsla,
    KeyDownEvent, LayoutId, Pixels, Point, Rgba, SharedString, Size, Subscription, TextStyle,
    TextSystem,
    app::AppContext as _,
    element::{AnyElement, AnyView},
    point, px, size,
    style::TextRefinement,
};

/// Where a window opens.
#[derive(Clone, Copy, Debug)]
pub enum WindowBounds {
    /// With a size, in the middle of the screen.
    Windowed(Bounds<Pixels>),
}

/// The bar at the top of a window.
#[derive(Clone, Debug, Default)]
pub struct TitlebarOptions {
    /// Its text.
    pub title: Option<SharedString>,
}

/// How a window opens.
#[derive(Clone, Debug, Default)]
pub struct WindowOptions {
    /// Its size.
    pub window_bounds: Option<WindowBounds>,
    /// The smallest it can be.
    pub window_min_size: Option<Size<Pixels>>,
    /// Its bar.
    pub titlebar: Option<TitlebarOptions>,
}

pub(crate) type BuildRoot = Box<dyn FnOnce(&mut Window, &mut App) -> AnyView>;
type FocusListener = Box<dyn FnMut(Option<u64>, Option<u64>, &mut Window, &mut App) -> bool>;
type MouseListener = Box<dyn FnMut(&dyn Any, DispatchPhase, &mut Window, &mut App)>;
type KeyListener = Box<dyn Fn(&KeyDownEvent, &mut Window, &mut App)>;
type Measure =
    Box<dyn FnMut(taffy::Size<Option<f32>>, taffy::Size<taffy::AvailableSpace>) -> Size<f32>>;
type ActionHandler = Box<dyn Fn(accesskit::ActionRequest) + Send>;

/// A place for the keyboard focus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FocusHandle {
    id: u64,
    index: isize,
    stop: bool,
}

impl FocusHandle {
    pub(crate) fn new(id: u64) -> Self {
        Self {
            id,
            index: 0,
            stop: false,
        }
    }
    pub(crate) fn id(&self) -> u64 {
        self.id
    }
    /// Its turn with the Tab key. It also makes the key stop here.
    pub fn tab_index(mut self, index: isize) -> Self {
        (self.index, self.stop) = (index, true);
        self
    }
    /// Whether the Tab key stops here.
    pub fn tab_stop(mut self, stop: bool) -> Self {
        self.stop = stop;
        self
    }
    /// Take the focus.
    pub fn focus(&self, window: &mut Window) {
        window.focus(self);
    }
    /// Whether it has the focus.
    pub fn is_focused(&self, window: &Window) -> bool {
        window.focus == Some(self.id)
    }
}

/// Whether an area keeps the mouse from what is behind it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HitboxBehavior {
    /// It does not.
    #[default]
    Normal,
    /// It does.
    BlockMouse,
}

/// An area that knows whether the pointer is over it.
#[derive(Clone, Debug)]
pub struct Hitbox {
    id: usize,
    /// Its place, without what is cut.
    pub bounds: Bounds<Pixels>,
    behavior: HitboxBehavior,
}

impl Hitbox {
    /// Whether the pointer is over it, with nothing in front.
    pub fn is_hovered(&self, window: &Window) -> bool {
        window.hovered.contains(&self.id)
    }
}

struct KeyNode {
    parent: Option<usize>,
    focus: Option<u64>,
    listeners: Vec<KeyListener>,
}

/// What hears the events between two frames.
#[derive(Default)]
struct Frame {
    hitboxes: Vec<Hitbox>,
    watched: Vec<usize>,
    cursors: Vec<(usize, CursorStyle)>,
    mouse: Vec<(TypeId, MouseListener)>,
    keys: Vec<KeyNode>,
    tab_stops: Vec<FocusHandle>,
    input: Option<Box<dyn InputHandler>>,
}

/// The tree that assistive technology reads.
#[derive(Default)]
pub(crate) struct Access {
    nodes: HashMap<accesskit::NodeId, accesskit::Node>,
    last: Option<(
        Option<accesskit::TreeInfo>,
        accesskit::TreeId,
        accesskit::NodeId,
    )>,
    pub(crate) act: Option<ActionHandler>,
}

impl Access {
    fn add(&mut self, update: &accesskit::TreeUpdate) {
        self.nodes.extend(update.nodes.iter().cloned());
        let tree = (update.tree.clone()).or_else(|| self.last.take().and_then(|(tree, ..)| tree));
        self.last = Some((tree, update.tree_id, update.focus));
    }
    /// The whole tree, for who begins to read it.
    pub(crate) fn whole(&self) -> Option<accesskit::TreeUpdate> {
        let (tree, tree_id, focus) = self.last.clone()?;
        Some(accesskit::TreeUpdate {
            nodes: self
                .nodes
                .iter()
                .map(|(id, node)| (*id, node.clone()))
                .collect(),
            tree,
            tree_id,
            focus,
        })
    }
}

/// An open window.
pub struct Window {
    pub(crate) root: Option<AnyView>,
    pub(crate) scene: Scene,
    layout: taffy::TaffyTree<Measure>,
    origins: HashMap<taffy::NodeId, Point<Pixels>>,
    offset: Point<Pixels>,
    mask: Bounds<Pixels>,
    text: TextSystem,
    text_style: TextStyle,
    pub(crate) element_path: GlobalElementId,
    states: HashMap<(GlobalElementId, TypeId), Box<dyn Any>>,
    old_states: HashMap<(GlobalElementId, TypeId), Box<dyn Any>>,
    shown: Frame,
    next: Frame,
    key_node: Option<usize>,
    hovered: Vec<usize>,
    pub(crate) mouse: Point<Pixels>,
    focus: Option<u64>,
    reported_focus: Option<u64>,
    focus_listeners: Vec<(Rc<std::cell::Cell<bool>>, FocusListener)>,
    pub(crate) active: bool,
    pub(crate) viewport: Size<Pixels>,
    pub(crate) scale: f32,
    pub(crate) dirty: bool,
    animates: bool,
    default_prevented: bool,
    pub(crate) access: Arc<Mutex<Access>>,
    pub(crate) access_updates: Vec<accesskit::TreeUpdate>,
}

impl Window {
    pub(crate) fn new(viewport: Size<Pixels>, scale: f32) -> Self {
        let mut layout = taffy::TaffyTree::new();
        // Boxes snap to whole pixels when they are drawn. Rounding here would
        // do it in logical pixels, which is wrong at 125 % or 150 %.
        layout.disable_rounding();
        Self {
            root: None,
            scene: Scene::new(),
            layout,
            origins: HashMap::new(),
            offset: Point::default(),
            mask: Bounds::default(),
            text: TextSystem::default(),
            text_style: TextStyle::default(),
            element_path: GlobalElementId::default(),
            states: HashMap::new(),
            old_states: HashMap::new(),
            shown: Frame::default(),
            next: Frame::default(),
            key_node: None,
            hovered: Vec::new(),
            mouse: point(px(-1.0), px(-1.0)),
            focus: None,
            reported_focus: None,
            focus_listeners: Vec::new(),
            active: true,
            viewport,
            scale,
            dirty: true,
            animates: false,
            default_prevented: false,
            access: Arc::default(),
            access_updates: Vec::new(),
        }
    }

    /// Build the next frame.
    pub(crate) fn draw(&mut self, cx: &mut App) {
        // A change from here on asks for another frame instead of getting
        // lost.
        self.dirty = std::mem::take(&mut self.animates);
        cx.notified = false;
        self.scene.reset();
        self.layout.clear();
        self.origins.clear();
        self.next = Frame::default();
        self.key_node = None;
        self.mask = Bounds::new(Point::default(), self.viewport);
        if let Some(root) = self.root.take() {
            let mut element = root(self, cx);
            let viewport = size(Some(self.viewport.width), Some(self.viewport.height));
            element.layout_as_root(viewport, self, cx);
            element.prepaint(self, cx);
            self.hovered = hit(&self.next.hitboxes, self.mouse);
            element.paint(self, cx);
            self.root = Some(root);
        }
        self.shown = std::mem::take(&mut self.next);
        self.old_states = std::mem::take(&mut self.states);
        self.text.finish_frame();
        self.report_focus(cx);
        cx.release();
    }

    /// Tell who asked that the focus moved. It leaves with the window too.
    fn report_focus(&mut self, cx: &mut App) {
        let focus = self.focus.filter(|_| self.active);
        let before = std::mem::replace(&mut self.reported_focus, focus);
        if before == focus {
            return;
        }
        let mut listeners = std::mem::take(&mut self.focus_listeners);
        listeners.retain_mut(|(alive, listener)| alive.get() && listener(before, focus, self, cx));
        listeners.append(&mut self.focus_listeners);
        self.focus_listeners = listeners;
    }

    pub(crate) fn on_focus_change(&mut self, listener: FocusListener) -> Subscription {
        let subscription = Subscription::new();
        self.focus_listeners
            .push((subscription.alive.clone(), listener));
        subscription
    }

    /// Give the keyboard focus to something.
    pub fn focus(&mut self, handle: &FocusHandle) {
        if self.focus != Some(handle.id) {
            self.focus = Some(handle.id);
            self.refresh();
        }
    }
    /// Move the focus to the next place where the Tab key stops.
    pub fn focus_next(&mut self) {
        self.move_focus(true);
    }
    /// Move the focus to the previous place where the Tab key stops.
    pub fn focus_prev(&mut self) {
        self.move_focus(false);
    }
    fn move_focus(&mut self, forward: bool) {
        let mut stops: Vec<_> = self
            .shown
            .tab_stops
            .iter()
            .filter(|stop| stop.stop)
            .collect();
        stops.sort_by_key(|stop| stop.index);
        let count = stops.len();
        if count == 0 {
            return;
        }
        let at = stops.iter().position(|stop| Some(stop.id) == self.focus);
        let to = match (at, forward) {
            (Some(at), true) => (at + 1) % count,
            (Some(at), false) => (at + count - 1) % count,
            (None, true) => 0,
            (None, false) => count - 1,
        };
        let handle = stops[to].clone();
        self.focus(&handle);
    }
    pub(crate) fn add_tab_stop(&mut self, handle: &FocusHandle) {
        self.next.tab_stops.push(handle.clone());
    }

    /// Draw again.
    pub fn refresh(&mut self) {
        self.dirty = true;
    }
    /// Draw again right after this frame.
    pub fn request_animation_frame(&mut self) {
        self.animates = true;
    }
    /// Do something once this is over.
    pub fn defer(&self, cx: &mut App, f: impl FnOnce(&mut Window, &mut App) + 'static) {
        cx.later.push(Box::new(f));
    }
    /// Physical pixels in a logical one.
    pub fn scale_factor(&self) -> f32 {
        self.scale
    }
    /// The size of the content.
    pub fn viewport_size(&self) -> Size<Pixels> {
        self.viewport
    }
    /// Where the pointer is.
    pub fn mouse_position(&self) -> Point<Pixels> {
        self.mouse
    }
    /// Keep the elements further out from doing what they usually do.
    pub fn prevent_default(&mut self) {
        self.default_prevented = true;
    }
    /// Whether an element further in asked for that.
    pub fn default_prevented(&self) -> bool {
        self.default_prevented
    }

    /// Shapes texts.
    pub fn text_system(&self) -> &TextSystem {
        &self.text
    }
    /// The style for text at this point of the window.
    pub fn text_style(&self) -> TextStyle {
        self.text_style.clone()
    }
    pub(crate) fn with_text_refinement<R>(
        &mut self,
        style: &TextRefinement,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        if style.is_empty() {
            return f(self);
        }
        let outer = self.text_style.clone();
        self.text_style.refine(style);
        let result = f(self);
        self.text_style = outer;
        result
    }

    /// Something that an element keeps while it stays in the window.
    pub fn with_element_state<S: 'static, R>(
        &mut self,
        id: &GlobalElementId,
        f: impl FnOnce(Option<S>, &mut Self) -> (R, S),
    ) -> R {
        let key = (*id, TypeId::of::<S>());
        let state = (self.states.remove(&key))
            .or_else(|| self.old_states.remove(&key))
            .and_then(|state| state.downcast().ok());
        let (result, state) = f(state.map(|state| *state), self);
        self.states.insert(key, Box::new(state));
        result
    }

    pub(crate) fn request_layout(
        &mut self,
        style: taffy::Style,
        children: &[LayoutId],
    ) -> LayoutId {
        let children: Vec<_> = children.iter().map(|child| child.0).collect();
        let node = if children.is_empty() {
            self.layout.new_leaf(style)
        } else {
            self.layout.new_with_children(style, &children)
        };
        LayoutId(node.expect("the children are in the tree"))
    }
    pub(crate) fn request_measured_layout(
        &mut self,
        measure: impl FnMut(taffy::Size<Option<f32>>, taffy::Size<taffy::AvailableSpace>) -> Size<f32>
        + 'static,
    ) -> LayoutId {
        let style = taffy::Style {
            display: taffy::Display::Block,
            ..taffy::Style::default()
        };
        let node = self.layout.new_leaf_with_context(style, Box::new(measure));
        LayoutId(node.expect("a leaf always fits in the tree"))
    }
    fn compute_layout(&mut self, id: LayoutId, room: Size<Option<Pixels>>) -> Size<Pixels> {
        let side = |side: Option<Pixels>| {
            side.map_or(taffy::AvailableSpace::MaxContent, |side| {
                taffy::AvailableSpace::Definite(side.0)
            })
        };
        let room = taffy::Size {
            width: side(room.width),
            height: side(room.height),
        };
        let computed = self.layout.compute_layout_with_measure(
            id.0,
            room,
            |known, available, _, measure, _| match measure {
                Some(measure) => {
                    let size = measure(known, available);
                    taffy::Size {
                        width: size.width,
                        height: size.height,
                    }
                }
                None => taffy::Size::ZERO,
            },
        );
        computed.expect("the root is in the tree");
        let layout = self.layout.unrounded_layout(id.0);
        size(px(layout.size.width), px(layout.size.height))
    }
    pub(crate) fn layout_bounds(&mut self, id: LayoutId) -> Bounds<Pixels> {
        let size_of = self.layout.unrounded_layout(id.0).size;
        let origin = self.origin(id.0) + self.offset;
        Bounds::new(origin, size(px(size_of.width), px(size_of.height)))
    }
    fn origin(&mut self, node: taffy::NodeId) -> Point<Pixels> {
        if let Some(known) = self.origins.get(&node) {
            return *known;
        }
        let place = self.layout.unrounded_layout(node).location;
        let mut origin = point(px(place.x), px(place.y));
        if let Some(parent) = self.layout.parent(node) {
            origin = origin + self.origin(parent);
        }
        self.origins.insert(node, origin);
        origin
    }

    /// The part of the window that can be seen here.
    pub fn content_mask(&self) -> Bounds<Pixels> {
        self.mask
    }
    pub(crate) fn with_mask<R>(
        &mut self,
        mask: Option<Bounds<Pixels>>,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let outer = self.mask;
        if let Some(mask) = mask {
            self.mask = mask.intersect(&outer);
        }
        let result = f(self);
        self.mask = outer;
        result
    }
    pub(crate) fn with_clip(
        &mut self,
        bounds: Bounds<Pixels>,
        radius: Pixels,
        f: impl FnOnce(&mut Self),
    ) {
        let rect = self.device_rect(bounds);
        let radius = f64::from(radius.0 * self.scale);
        if radius > 0.0 {
            let shape = RoundedRect::from_rect(rect, radius);
            self.scene
                .push_clip_layer(Fill::NonZero, Affine::IDENTITY, &shape);
        } else {
            self.scene
                .push_clip_layer(Fill::NonZero, Affine::IDENTITY, &rect);
        }
        self.with_mask(Some(bounds), f);
        self.scene.pop_layer();
    }
    pub(crate) fn with_opacity(
        &mut self,
        opacity: f32,
        bounds: Bounds<Pixels>,
        f: impl FnOnce(&mut Self),
    ) {
        if opacity >= 1.0 {
            return f(self);
        }
        // Shadows reach out of the box.
        let area = self.device_rect(bounds).inflate(64.0, 64.0);
        self.scene.push_layer(
            Fill::NonZero,
            BlendMode::default(),
            opacity.max(0.0),
            Affine::IDENTITY,
            &area,
        );
        f(self);
        self.scene.pop_layer();
    }

    /// A box in whole physical pixels, so that its sides are sharp.
    fn device_rect(&self, bounds: Bounds<Pixels>) -> Rect {
        let at = |value: Pixels| f64::from((value.0 * self.scale).round());
        Rect::new(
            at(bounds.left()),
            at(bounds.top()),
            at(bounds.right()),
            at(bounds.bottom()),
        )
    }

    /// Draw a box.
    pub fn paint_quad(&mut self, quad: PaintQuad) {
        if quad.bounds.intersect(&self.mask).is_empty() {
            return;
        }
        let rect = self.device_rect(quad.bounds);
        let radius = f64::from(quad.radius.0 * self.scale)
            .min(rect.width() / 2.0)
            .min(rect.height() / 2.0);
        let color = |color: Hsla| (color.a > 0.0).then(|| Color::from(Rgba::from(color)));
        let place = Affine::IDENTITY;
        if let Some(color) = color(quad.background) {
            if radius > 0.0 {
                let shape = RoundedRect::from_rect(rect, radius);
                self.scene.fill(Fill::NonZero, place, color, None, &shape);
            } else {
                self.scene.fill(Fill::NonZero, place, color, None, &rect);
            }
        }
        // At least one physical pixel, and always a whole number.
        let side = |side: Pixels| match side.0 {
            0.0 => 0.0,
            side => f64::from((side * self.scale).round().max(1.0)),
        };
        let edges = &quad.edges;
        let inner = Rect::new(
            rect.x0 + side(edges.left),
            rect.y0 + side(edges.top),
            rect.x1 - side(edges.right),
            rect.y1 - side(edges.bottom),
        );
        if let (Some(color), true) = (color(quad.border), inner != rect) {
            let mut ring: BezPath = RoundedRect::from_rect(rect, radius).to_path(0.01);
            let inner_radius = (radius - side(edges.left).max(side(edges.top))).max(0.0);
            if inner.width() > 0.0 && inner.height() > 0.0 {
                ring.extend(RoundedRect::from_rect(inner, inner_radius).path_elements(0.01));
            }
            self.scene.fill(Fill::EvenOdd, place, color, None, &ring);
        }
    }

    pub(crate) fn paint_shadow(
        &mut self,
        bounds: Bounds<Pixels>,
        radius: Pixels,
        shadow: &BoxShadow,
    ) {
        let scale = f64::from(self.scale);
        let spread = f64::from(shadow.spread_radius.0) * scale;
        let rect = self.device_rect(bounds).inflate(spread, spread)
            + vello::kurbo::Vec2::new(
                f64::from(shadow.offset.x.0) * scale,
                f64::from(shadow.offset.y.0) * scale,
            );
        self.scene.draw_blurred_rounded_rect(
            Affine::IDENTITY,
            rect,
            Rgba::from(shadow.color).into(),
            f64::from(radius.0) * scale + spread,
            f64::from(shadow.blur_radius.0) * scale / 2.0,
        );
    }

    /// Draw a scene made in physical pixels inside a box. It becomes part of
    /// the window, without a texture of its own in between.
    pub fn paint_scene(&mut self, bounds: Bounds<Pixels>, scene: &Scene) {
        let rect = self.device_rect(bounds);
        self.with_clip(bounds, px(0.0), |window| {
            window
                .scene
                .append(scene, Some(Affine::translate(rect.origin().to_vec2())));
        });
    }

    /// An area that knows whether the pointer is over it.
    pub fn insert_hitbox(&mut self, bounds: Bounds<Pixels>, behavior: HitboxBehavior) -> Hitbox {
        let hitbox = Hitbox {
            id: self.next.hitboxes.len(),
            bounds: bounds.intersect(&self.mask),
            behavior,
        };
        self.next.hitboxes.push(hitbox.clone());
        hitbox
    }
    /// Draw again when the pointer enters or leaves an area.
    pub(crate) fn watch_hover(&mut self, hitbox: &Hitbox) {
        self.next.watched.push(hitbox.id);
    }
    /// The pointer over an area.
    pub fn set_cursor_style(&mut self, style: CursorStyle, hitbox: &Hitbox) {
        self.next.cursors.push((hitbox.id, style));
    }
    pub(crate) fn cursor(&self) -> CursorStyle {
        let cursors = &self.shown.cursors;
        // Those further in were added later.
        (cursors.iter().rev())
            .find(|(id, _)| self.hovered.contains(id))
            .map_or(CursorStyle::Arrow, |(_, style)| *style)
    }

    /// Hear a kind of mouse event until the next frame.
    pub fn on_mouse_event<E: 'static>(
        &mut self,
        mut listener: impl FnMut(&E, DispatchPhase, &mut Window, &mut App) + 'static,
    ) {
        self.next.mouse.push((
            TypeId::of::<E>(),
            Box::new(move |event, phase, window, cx| {
                if let Some(event) = event.downcast_ref() {
                    listener(event, phase, window, cx);
                }
            }),
        ));
    }
    pub(crate) fn dispatch_mouse<E: 'static>(&mut self, event: &E, cx: &mut App) {
        let kind = TypeId::of::<E>();
        let mut listeners = std::mem::take(&mut self.shown.mouse);
        (cx.propagate, self.default_prevented) = (true, false);
        for (of, listener) in &mut listeners {
            if *of == kind && cx.propagate {
                listener(event, DispatchPhase::Capture, self, cx);
            }
        }
        for (of, listener) in listeners.iter_mut().rev() {
            if *of == kind && cx.propagate {
                listener(event, DispatchPhase::Bubble, self, cx);
            }
        }
        self.shown.mouse = listeners;
    }
    /// The pointer moved to a place.
    pub(crate) fn move_mouse(&mut self, to: Point<Pixels>) {
        self.mouse = to;
        let hovered = hit(&self.shown.hitboxes, to);
        let before = std::mem::replace(&mut self.hovered, hovered);
        let changed = |id: &usize| before.contains(id) != self.hovered.contains(id);
        if self.shown.watched.iter().any(changed) {
            self.dirty = true;
        }
    }

    pub(crate) fn enter_key_node(
        &mut self,
        focus: Option<&FocusHandle>,
        listeners: Vec<KeyListener>,
    ) -> Option<usize> {
        let outer = self.key_node;
        if focus.is_some() || !listeners.is_empty() {
            self.next.keys.push(KeyNode {
                parent: outer,
                focus: focus.map(FocusHandle::id),
                listeners,
            });
            self.key_node = Some(self.next.keys.len() - 1);
        }
        outer
    }
    pub(crate) fn leave_key_node(&mut self, outer: Option<usize>) {
        self.key_node = outer;
    }
    pub(crate) fn on_focused_key(&mut self, listener: KeyListener) {
        if let Some(node) = self.key_node {
            self.next.keys[node].listeners.push(listener);
        }
    }
    /// Send a key from the focus out. Whatever nobody takes is written.
    pub(crate) fn dispatch_key(&mut self, event: &KeyDownEvent, cx: &mut App) {
        let nodes = std::mem::take(&mut self.shown.keys);
        (cx.propagate, self.default_prevented) = (true, false);
        let mut at = (self.focus)
            .and_then(|focus| nodes.iter().rposition(|node| node.focus == Some(focus)))
            .or((!nodes.is_empty()).then_some(0));
        while let Some(node) = at.map(|at| &nodes[at])
            && cx.propagate
        {
            for listener in &node.listeners {
                listener(event, self, cx);
            }
            at = node.parent;
        }
        self.shown.keys = nodes;
        let keys = event.keystroke.modifiers;
        // Control with Alt is AltGr, which writes.
        if cx.propagate
            && keys.control == keys.alt
            && !keys.platform
            && let Some(text) = &event.keystroke.key_char
        {
            self.with_input(|input, window| input.write(text, window, cx));
        }
    }

    /// Send what the user writes to the element with the focus.
    pub fn handle_input<V: EntityInputHandler>(
        &mut self,
        focus: &FocusHandle,
        handler: ElementInputHandler<V>,
        _cx: &App,
    ) {
        if focus.is_focused(self) {
            self.next.input = Some(Box::new(handler));
        }
    }
    pub(crate) fn takes_input(&self) -> bool {
        self.shown.input.is_some()
    }
    pub(crate) fn with_input<R>(
        &mut self,
        f: impl FnOnce(&mut dyn InputHandler, &mut Self) -> R,
    ) -> Option<R> {
        let mut input = self.shown.input.take()?;
        let result = f(&mut *input, self);
        self.shown.input = Some(input);
        Some(result)
    }

    /// Answer to assistive technology. The handler runs outside the window.
    pub fn init_accessibility(
        &mut self,
        handler: impl Fn(accesskit::ActionRequest) + Send + 'static,
    ) {
        if let Ok(mut access) = self.access.lock() {
            access.act = Some(Box::new(handler));
        }
    }
    /// Change the tree that assistive technology reads.
    pub fn update_accessibility_tree(&mut self, update: accesskit::TreeUpdate) {
        if let Ok(mut access) = self.access.lock() {
            access.add(&update);
        }
        self.access_updates.push(update);
    }
}

impl AnyElement {
    /// Lay it out apart from the rest of the window.
    pub(crate) fn layout_as_root(
        &mut self,
        room: Size<Option<Pixels>>,
        window: &mut Window,
        cx: &mut App,
    ) -> Size<Pixels> {
        let id = self.request_layout(window, cx);
        window.compute_layout(id, room)
    }
    /// Place it at a point, once it was laid out apart.
    pub(crate) fn prepaint_at(&mut self, origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
        let outer = std::mem::replace(&mut window.offset, origin);
        self.prepaint(window, cx);
        window.offset = outer;
    }
}

/// The areas under a point, from the front to the first that blocks.
fn hit(hitboxes: &[Hitbox], at: Point<Pixels>) -> Vec<usize> {
    let mut found = Vec::new();
    for hitbox in hitboxes.iter().rev() {
        if hitbox.bounds.contains(&at) {
            found.push(hitbox.id);
            if hitbox.behavior == HitboxBehavior::BlockMouse {
                break;
            }
        }
    }
    found
}

/// The line of a border.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BorderStyle {
    /// Without gaps.
    #[default]
    Solid,
}

/// A value for each side.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edges<T = Pixels> {
    /// Top.
    pub top: T,
    /// Right.
    pub right: T,
    /// Bottom.
    pub bottom: T,
    /// Left.
    pub left: T,
}

impl From<Pixels> for Edges {
    fn from(side: Pixels) -> Self {
        Self {
            top: side,
            right: side,
            bottom: side,
            left: side,
        }
    }
}

/// A box to draw.
#[derive(Clone, Debug)]
pub struct PaintQuad {
    bounds: Bounds<Pixels>,
    radius: Pixels,
    background: Hsla,
    edges: Edges,
    border: Hsla,
}

/// A box with a border.
pub fn quad(
    bounds: Bounds<Pixels>,
    radius: impl Into<Pixels>,
    background: impl Into<Hsla>,
    edges: impl Into<Edges>,
    border: impl Into<Hsla>,
    _style: BorderStyle,
) -> PaintQuad {
    PaintQuad {
        bounds,
        radius: radius.into(),
        background: background.into(),
        edges: edges.into(),
        border: border.into(),
    }
}

/// A box of one color.
pub fn fill(bounds: Bounds<Pixels>, background: impl Into<Hsla>) -> PaintQuad {
    quad(
        bounds,
        px(0.0),
        background,
        Edges::default(),
        Hsla::default(),
        BorderStyle::Solid,
    )
}

/// The selected text, in the units of the platform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UTF16Selection {
    /// What is selected.
    pub range: Range<usize>,
    /// Whether the caret is at its start.
    pub reversed: bool,
}

/// An entity that the user can write in. Ranges count UTF-16 units.
pub trait EntityInputHandler: 'static + Sized {
    /// Part of the text, and the range it really is.
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<String>;
    /// What is selected.
    fn selected_text_range(
        &mut self,
        ignore_disabled_input: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<UTF16Selection>;
    /// What is being composed.
    fn marked_text_range(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Range<usize>>;
    /// End the composition, leaving its text.
    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>);
    /// Write a text over a range, the composition or the selection.
    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    /// The same, with a text that is still being composed.
    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    /// Where a range is.
    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        element_bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>>;
    /// The character under a point.
    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<usize>;
}

/// Connects the area of an element with the entity that is written in.
pub struct ElementInputHandler<V> {
    entity: Entity<V>,
    bounds: Bounds<Pixels>,
}

impl<V: 'static> ElementInputHandler<V> {
    /// For an area and its entity.
    pub fn new(bounds: Bounds<Pixels>, entity: Entity<V>) -> Self {
        Self { entity, bounds }
    }
}

/// What the platform does with a field, whatever its type.
pub(crate) trait InputHandler {
    fn write(&mut self, text: &str, window: &mut Window, cx: &mut App);
    fn compose(
        &mut self,
        text: &str,
        caret: Option<(usize, usize)>,
        window: &mut Window,
        cx: &mut App,
    );
    fn caret(&mut self, window: &mut Window, cx: &mut App) -> Option<Bounds<Pixels>>;
}

impl<V: EntityInputHandler> InputHandler for ElementInputHandler<V> {
    fn write(&mut self, text: &str, window: &mut Window, cx: &mut App) {
        cx.update_entity(&self.entity, |this, cx| {
            this.replace_text_in_range(None, text, window, cx);
        });
    }
    fn compose(
        &mut self,
        text: &str,
        caret: Option<(usize, usize)>,
        window: &mut Window,
        cx: &mut App,
    ) {
        cx.update_entity(&self.entity, |this, cx| {
            // Composing ends with an empty text, even if nothing began.
            if text.is_empty() && this.marked_text_range(window, cx).is_none() {
                return;
            }
            let units = |byte: usize| text.get(..byte).unwrap_or(text).encode_utf16().count();
            let caret = caret.map(|(start, end)| units(start)..units(end));
            this.replace_and_mark_text_in_range(None, text, caret, window, cx);
            if text.is_empty() {
                this.unmark_text(window, cx);
            }
        });
    }
    fn caret(&mut self, window: &mut Window, cx: &mut App) -> Option<Bounds<Pixels>> {
        let area = self.bounds;
        cx.update_entity(&self.entity, |this, cx| {
            let selection = this.selected_text_range(true, window, cx)?;
            this.bounds_for_range(selection.range, area, window, cx)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(id: usize, x: f32, behavior: HitboxBehavior) -> Hitbox {
        let bounds = Bounds::new(point(px(x), px(0.0)), size(px(10.0), px(10.0)));
        Hitbox {
            id,
            bounds,
            behavior,
        }
    }

    #[test]
    fn an_area_that_blocks_hides_those_behind() {
        let boxes = [
            area(0, 0.0, HitboxBehavior::Normal),
            area(1, 0.0, HitboxBehavior::BlockMouse),
            area(2, 0.0, HitboxBehavior::Normal),
        ];
        assert_eq!(hit(&boxes, point(px(5.0), px(5.0))), [2, 1]);
        assert!(hit(&boxes, point(px(50.0), px(5.0))).is_empty());
    }
}
