//! One window: its layout, what it draws and who hears its events.

use std::{
    any::{Any, TypeId},
    cell::RefCell,
    collections::HashMap,
    ops::Range,
    rc::{Rc, Weak},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use vello::{
    Renderer, Scene,
    kurbo::{Affine, BezPath, Rect, RoundedRect, RoundedRectRadii, Shape, Stroke},
    peniko::{BlendMode, Color, Compose, Fill, Mix},
    wgpu,
};

use crate::{
    App, Background, Bounds, BoxShadow, ContentMask, Context, Corners, CursorStyle, DispatchPhase,
    Entity, EntityId, GlobalElementId, Hsla, KeyDownEvent, KeyUpEvent, LayoutId, Path, Pixels,
    Point, SharedString, Size, Subscription, TextStyle, TextSystem,
    app::AppContext as _,
    element::{AnyElement, AnyView},
    overlay::{Prompt, Tip, TipBuilder},
    paint::faded,
    point, px, size,
    style::TextRefinement,
};

/// Where a window opens.
#[derive(Clone, Copy, Debug)]
pub enum WindowBounds {
    /// With a size, in the middle of the screen.
    Windowed(Bounds<Pixels>),
}

impl WindowBounds {
    /// The place, without what fills the screen for a while.
    pub fn get_bounds(&self) -> Bounds<Pixels> {
        let Self::Windowed(bounds) = self;
        *bounds
    }
}

/// What the window is drawn with. A canvas that uses it needs no copies to
/// get into the window.
#[derive(Clone)]
pub struct Graphics {
    /// The device.
    pub device: wgpu::Device,
    /// Its queue.
    pub queue: wgpu::Queue,
    /// The renderer, which nobody uses while the window builds a frame.
    pub renderer: Rc<RefCell<Renderer>>,
    /// Whether the device stopped working. The window makes another one.
    pub lost: Arc<AtomicBool>,
    /// Name of the adapter.
    pub adapter: String,
    /// Its driver.
    pub driver: String,
}

impl Graphics {
    pub(crate) fn is_lost(&self) -> bool {
        self.lost.load(Ordering::Acquire)
    }
}

/// A texture under what is drawn over it.
pub(crate) struct Layer {
    /// All of it, in physical pixels.
    pub place: Rect,
    /// The part that shows.
    pub visible: Rect,
    pub view: wgpu::TextureView,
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
type KeyUpListener = Box<dyn Fn(&KeyUpEvent, &mut Window, &mut App)>;
type ActionListener = Box<dyn Fn(&dyn Any, &mut Window, &mut App)>;
type ShouldClose = Box<dyn FnMut(&mut Window, &mut App) -> bool>;
type Measure =
    Box<dyn FnMut(taffy::Size<Option<f32>>, taffy::Size<taffy::AvailableSpace>) -> Size<f32>>;
type ActionHandler = Box<dyn Fn(accesskit::ActionRequest) + Send>;

/// A place for the keyboard focus.
#[derive(Clone, Debug)]
pub struct FocusHandle {
    id: u64,
    index: isize,
    stop: bool,
}

impl PartialEq for FocusHandle {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}
impl Eq for FocusHandle {}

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
    /// Whether it or something inside has the focus.
    pub fn contains_focused(&self, window: &Window, _cx: &App) -> bool {
        let nodes = &window.shown.keys;
        path(nodes, window.focus)
            .iter()
            .any(|at| nodes[*at].focus == Some(self.id))
            || self.is_focused(window)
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
    pub(crate) fn index(&self) -> usize {
        self.id
    }
    /// Whether the pointer is over it, with nothing in front.
    pub fn is_hovered(&self, window: &Window) -> bool {
        window.hovered.contains(&self.id)
    }
}

/// What an element does with the keyboard.
#[derive(Default)]
pub(crate) struct Keys {
    pub contexts: Vec<SharedString>,
    pub down: Vec<KeyListener>,
    pub up: Vec<KeyUpListener>,
    pub actions: Vec<(TypeId, ActionListener)>,
}

impl Keys {
    fn is_empty(&self) -> bool {
        self.contexts.is_empty()
            && self.down.is_empty()
            && self.up.is_empty()
            && self.actions.is_empty()
    }
}

struct KeyNode {
    parent: Option<usize>,
    focus: Option<u64>,
    keys: Keys,
}

/// The places that hear a key, from the focus out. Without focus it is the
/// outermost.
fn path(nodes: &[KeyNode], focus: Option<u64>) -> Vec<usize> {
    let focused = focus.and_then(|focus| nodes.iter().rposition(|n| n.focus == Some(focus)));
    let first = focused.or((!nodes.is_empty()).then_some(0));
    std::iter::successors(first, |at| nodes[*at].parent).collect()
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
    tips: Vec<(usize, GlobalElementId, TipBuilder)>,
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
    question: Option<Question>,
    /// An answer to the question, and what to do with it.
    pub(crate) answered: Option<(usize, accesskit::Action)>,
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
        // Those that are no longer under the root would be an error.
        let mut pending = vec![tree.as_ref()?.root];
        let mut nodes = Vec::new();
        while let Some(id) = pending.pop() {
            if let Some(node) = self.nodes.get(&id) {
                pending.extend(node.children());
                nodes.push((id, node.clone()));
            }
        }
        Some(self.with_question(accesskit::TreeUpdate {
            nodes,
            tree,
            tree_id,
            focus,
        }))
    }
    /// The open question is part of the tree, though the view does not know.
    fn with_question(&self, mut update: accesskit::TreeUpdate) -> accesskit::TreeUpdate {
        let root = (self.last.as_ref()).and_then(|(tree, ..)| Some(tree.as_ref()?.root));
        let (Some(root), Some((question, focus))) = (root, &self.question) else {
            return update;
        };
        if update.nodes.iter().all(|(id, _)| *id != root) {
            let node = self.nodes.get(&root).cloned();
            update.nodes.extend(node.map(|node| (root, node)));
        }
        if let Some((_, node)) = update.nodes.iter_mut().find(|(id, _)| *id == root) {
            node.push_child(QUESTION);
            update.nodes.extend(question.iter().cloned());
            update.focus = *focus;
        }
        update
    }
    /// Change the question. Returns what to tell, if it is not the same.
    fn ask(&mut self, question: Option<Question>) -> Option<accesskit::TreeUpdate> {
        if self.question == question {
            return None;
        }
        self.question = question;
        let (tree, tree_id, focus) = self.last.clone()?;
        let root = tree.as_ref()?.root;
        let node = self.nodes.get(&root)?.clone();
        Some(self.with_question(accesskit::TreeUpdate {
            nodes: vec![(root, node)],
            tree,
            tree_id,
            focus,
        }))
    }
    /// Someone acts through assistive technology.
    pub(crate) fn act(&mut self, request: accesskit::ActionRequest) {
        let answer = (request.target_node.0).checked_sub(QUESTION.0);
        if let Some(answer) = answer {
            // The first is the question itself.
            if let Some(answer) = answer.checked_sub(1) {
                self.answered = Some((answer as usize, request.action));
            }
        } else if let Some(act) = &self.act {
            act(request);
        }
    }
}

/// The node of a question. Those of its answers follow.
pub(crate) const QUESTION: accesskit::NodeId = accesskit::NodeId(u64::MAX - 0xffff);
/// The nodes of a question, and which has the focus.
pub(crate) type Question = (Vec<(accesskit::NodeId, accesskit::Node)>, accesskit::NodeId);

/// Where a node is, from the root of its layout.
#[derive(Clone, Copy)]
struct Place {
    exact: Point<Pixels>,
    /// On whole pixels of the screen.
    whole: Point<Pixels>,
}

/// An open window.
pub struct Window {
    pub(crate) root: Option<AnyView>,
    pub(crate) scene: Scene,
    layout: taffy::TaffyTree<Measure>,
    origins: HashMap<taffy::NodeId, Place>,
    pub(crate) offset: Point<Pixels>,
    mask: Bounds<Pixels>,
    /// The clips that are open in the scene.
    clips: Vec<RoundedRect>,
    pub(crate) opacity: f32,
    pub(crate) layers: Vec<Layer>,
    /// The area of each named group around this point of the window.
    pub(crate) groups: Vec<(SharedString, usize)>,
    pub(crate) this: Weak<RefCell<Window>>,
    pub(crate) view: EntityId,
    pub(crate) graphics: Option<Graphics>,
    pub(crate) tip: Option<Tip>,
    pub(crate) prompt: Option<Prompt>,
    /// Whether the system uses dark colors.
    pub(crate) dark: bool,
    /// Where it is on the screen.
    pub(crate) origin: Point<Pixels>,
    /// Its size without filling the screen.
    pub(crate) restored: Size<Pixels>,
    pub(crate) title: Option<String>,
    pub(crate) removed: bool,
    should_close: Option<ShouldClose>,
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
            clips: Vec::new(),
            opacity: 1.0,
            layers: Vec::new(),
            groups: Vec::new(),
            this: Weak::new(),
            view: EntityId(0),
            graphics: None,
            tip: None,
            prompt: None,
            dark: false,
            origin: Point::default(),
            restored: viewport,
            title: None,
            removed: false,
            should_close: None,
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
            default_prevented: false,
            access: Arc::default(),
            access_updates: Vec::new(),
        }
    }

    /// Build the next frame.
    pub(crate) fn draw(&mut self, cx: &mut App) {
        // A change from here on asks for another frame instead of getting
        // lost.
        self.dirty = false;
        cx.notified = false;
        self.scene.reset();
        self.layout.clear();
        self.origins.clear();
        self.next = Frame::default();
        self.key_node = None;
        self.layers.clear();
        self.mask = Bounds::new(Point::default(), self.viewport);
        if let Some(root) = self.root.take() {
            let mut element = root.element(self, cx);
            let viewport = size(Some(self.viewport.width), Some(self.viewport.height));
            element.layout_as_root(viewport, self, cx);
            element.prepaint(self, cx);
            let mut prompt = self.prompt_element();
            if let Some(prompt) = &mut prompt {
                prompt.layout_as_root(viewport, self, cx);
                prompt.prepaint(self, cx);
            }
            self.hovered = hit(&self.next.hitboxes, self.mouse);
            element.paint(self, cx);
            if let Some(mut prompt) = prompt {
                prompt.paint(self, cx);
            } else {
                self.paint_tip(cx);
            }
            self.root = Some(root);
        }
        self.shown = std::mem::take(&mut self.next);
        self.old_states = std::mem::take(&mut self.states);
        self.text.finish_frame();
        let question = self.question();
        let told = (self.access.lock().ok()).and_then(|mut access| access.ask(question));
        self.access_updates.extend(told);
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
    /// What has the focus.
    pub fn focused(&self, _cx: &App) -> Option<FocusHandle> {
        self.focus.map(FocusHandle::new)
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
        self.dirty = true;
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

    pub(crate) fn add_layout(&mut self, style: taffy::Style, children: &[LayoutId]) -> LayoutId {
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
    /// Where an element is, on whole pixels of the screen.
    pub(crate) fn layout_bounds(&mut self, id: LayoutId) -> Bounds<Pixels> {
        let room = self.layout.unrounded_layout(id.0).size;
        let place = self.place(id.0);
        // Its far sides go where those of what comes next begin.
        let side = |from: Pixels, room: f32| self.whole(from + px(room)) - self.whole(from);
        let (width, height) = (
            side(place.exact.x, room.width),
            side(place.exact.y, room.height),
        );
        Bounds::new(place.whole + self.offset, size(width, height))
    }
    /// The closest whole pixel of the screen.
    fn whole(&self, at: Pixels) -> Pixels {
        px((at.0 * self.scale).round() / self.scale)
    }
    fn place(&mut self, node: taffy::NodeId) -> Place {
        if let Some(known) = self.origins.get(&node) {
            return *known;
        }
        let local = self.layout.unrounded_layout(node).location;
        let local = point(px(local.x), px(local.y));
        let mut place = Place {
            exact: local,
            // From its container, so that equal containers look equal.
            whole: point(self.whole(local.x), self.whole(local.y)),
        };
        if let Some(parent) = self.layout.parent(node) {
            let outer = self.place(parent);
            place.exact = place.exact + outer.exact;
            place.whole = place.whole + outer.whole;
        }
        self.origins.insert(node, place);
        place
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
    /// Draw nothing outside an area.
    pub fn with_content_mask<R>(
        &mut self,
        mask: Option<ContentMask>,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        match mask {
            Some(mask) => self.with_clip(mask.bounds, Corners::default(), f),
            None => f(self),
        }
    }
    pub(crate) fn with_clip<R>(
        &mut self,
        bounds: Bounds<Pixels>,
        corners: Corners,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        // Without anything to cut there is no need for a layer.
        if corners == Corners::default() && bounds.intersect(&self.mask) == self.mask {
            return f(self);
        }
        let shape = self.rounded(bounds, &corners);
        self.open_clip(&shape);
        self.clips.push(shape);
        let result = self.with_mask(Some(bounds), f);
        self.clips.pop();
        self.scene.pop_layer();
        result
    }
    fn open_clip(&mut self, shape: &RoundedRect) {
        let (rule, place) = (Fill::NonZero, Affine::IDENTITY);
        if shape.radii() == RoundedRectRadii::default() {
            self.scene.push_clip_layer(rule, place, &shape.rect());
        } else {
            self.scene.push_clip_layer(rule, place, shape);
        }
    }
    fn rounded(&self, bounds: Bounds<Pixels>, corners: &Corners) -> RoundedRect {
        let rect = self.device_rect(bounds);
        let most = rect.width().min(rect.height()) / 2.0;
        RoundedRect::from_rect(rect, corners.radii(self.scale, most))
    }
    /// Everything drawn inside takes part of its opacity from here.
    pub(crate) fn with_opacity<R>(&mut self, opacity: f32, f: impl FnOnce(&mut Self) -> R) -> R {
        let outer = self.opacity;
        self.opacity *= opacity.clamp(0.0, 1.0);
        let result = f(self);
        self.opacity = outer;
        result
    }

    /// A box in whole physical pixels, so that its sides are sharp.
    pub(crate) fn device_rect(&self, bounds: Bounds<Pixels>) -> Rect {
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
        if quad.bounds.intersect(&self.mask).is_empty() || self.opacity <= 0.0 {
            return;
        }
        let shape = self.rounded(quad.bounds, &quad.corners);
        let (rect, radii) = (shape.rect(), shape.radii());
        let place = Affine::IDENTITY;
        if let Some(brush) = quad.background.brush(rect, self.opacity) {
            if radii == RoundedRectRadii::default() {
                self.scene.fill(Fill::NonZero, place, &brush, None, &rect);
            } else {
                self.scene.fill(Fill::NonZero, place, &brush, None, &shape);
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
        if quad.border.a <= 0.0 || inner == rect {
            return;
        }
        let color = faded(quad.border, self.opacity);
        let thick = side(edges.left).max(side(edges.top));
        if quad.style == BorderStyle::Dashed {
            let line = rect.inset(-thick / 2.0);
            let line = RoundedRect::from_rect(line, less(radii, thick / 2.0));
            let stroke = Stroke::new(thick).with_dashes(0.0, [thick * 2.0, thick * 2.0]);
            self.scene.stroke(&stroke, place, color, None, &line);
            return;
        }
        let mut ring: BezPath = shape.to_path(0.01);
        if inner.width() > 0.0 && inner.height() > 0.0 {
            ring.extend(RoundedRect::from_rect(inner, less(radii, thick)).path_elements(0.01));
        }
        self.scene.fill(Fill::EvenOdd, place, color, None, &ring);
    }

    /// Draw a path.
    pub fn paint_path(&mut self, path: Path, paint: impl Into<Background>) {
        if self.opacity > 0.0 {
            let (scale, opacity) = (self.scale, self.opacity);
            crate::paint::draw(&mut self.scene, &path, &paint.into(), scale, opacity);
        }
    }

    /// Draw the shadows of a box, the first one on top.
    pub fn paint_shadows(
        &mut self,
        bounds: Bounds<Pixels>,
        corners: Corners,
        shadows: &[BoxShadow],
    ) {
        if self.opacity > 0.0 {
            for shadow in shadows.iter().rev().filter(|shadow| shadow.color.a > 0.0) {
                self.paint_shadow(bounds, corners.top_left, shadow);
            }
        }
    }

    fn paint_shadow(&mut self, bounds: Bounds<Pixels>, radius: Pixels, shadow: &BoxShadow) {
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
            faded(shadow.color, self.opacity),
            f64::from(radius.0) * scale + spread,
            f64::from(shadow.blur_radius.0) * scale / 2.0,
        );
    }

    /// Draw a scene made in physical pixels inside a box. It becomes part of
    /// the window, without a texture of its own in between.
    pub fn paint_scene(&mut self, bounds: Bounds<Pixels>, scene: &Scene) {
        let rect = self.device_rect(bounds);
        self.with_clip(bounds, Corners::default(), |window| {
            window
                .scene
                .append(scene, Some(Affine::translate(rect.origin().to_vec2())));
        });
    }

    /// Show a texture as large as an area, in physical pixels. Unlike a
    /// scene it is not drawn again with each frame. It covers what was drawn
    /// before in its place, as it has no transparency.
    pub fn paint_texture(&mut self, bounds: Bounds<Pixels>, view: wgpu::TextureView) {
        let visible = self.device_rect(bounds.intersect(&self.mask));
        if visible.is_zero_area() {
            return;
        }
        // The texture goes under the scene, which needs a hole. A clip keeps
        // what is inside apart until it ends, so the hole has to be out of
        // them all.
        let clips = std::mem::take(&mut self.clips);
        for _ in &clips {
            self.scene.pop_layer();
        }
        // `Compose::Clear` would clear the tiles of the renderer that the area
        // only touches.
        let hole = BlendMode::new(Mix::Normal, Compose::DestOut);
        let (rule, place) = (Fill::NonZero, Affine::IDENTITY);
        self.scene.push_layer(rule, hole, 1.0, place, &visible);
        self.scene.fill(rule, place, Color::BLACK, None, &visible);
        self.scene.pop_layer();
        for clip in &clips {
            self.open_clip(clip);
        }
        self.clips = clips;
        self.layers.push(Layer {
            place: self.device_rect(bounds),
            visible,
            view,
        });
    }

    /// What the window is drawn with, once it is open.
    pub fn graphics(&self) -> Option<Graphics> {
        self.graphics.clone()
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
    /// The area of the closest group with a name.
    pub(crate) fn group(&self, name: &SharedString) -> Option<Hitbox> {
        let found = self.groups.iter().rev().find(|(group, _)| group == name);
        found.map(|(_, id)| self.next.hitboxes[*id].clone())
    }
    pub(crate) fn add_tip(&mut self, hitbox: &Hitbox, id: GlobalElementId, tip: TipBuilder) {
        self.next.tips.push((hitbox.id, id, tip));
    }
    /// What tells about the element under the pointer.
    pub(crate) fn tip_under(&self) -> Option<GlobalElementId> {
        let mut tips = self.shown.tips.iter().rev();
        tips.find(|(hitbox, ..)| self.hovered.contains(hitbox))
            .map(|(_, id, _)| *id)
    }
    pub(crate) fn tip_of(&self, id: GlobalElementId) -> Option<TipBuilder> {
        let mut tips = self.next.tips.iter();
        tips.find(|(_, of, _)| *of == id)
            .map(|(.., tip)| tip.clone())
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
        keys: Keys,
    ) -> Option<usize> {
        let outer = self.key_node;
        if focus.is_some() || !keys.is_empty() {
            self.next.keys.push(KeyNode {
                parent: outer,
                focus: focus.map(FocusHandle::id),
                keys,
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
            self.next.keys[node].keys.down.push(listener);
        }
    }
    /// Send a key from the focus out. Whatever nobody takes is written.
    pub(crate) fn dispatch_key(&mut self, event: &KeyDownEvent, cx: &mut App) {
        if self.prompt.is_some() {
            return self.prompt_key(&event.keystroke.key, event.keystroke.modifiers.shift);
        }
        let nodes = std::mem::take(&mut self.shown.keys);
        let path = path(&nodes, self.focus);
        let handled = self.dispatch_actions(event, &nodes, &path, cx);
        if !handled {
            (cx.propagate, self.default_prevented) = (true, false);
            for listener in path.iter().flat_map(|at| &nodes[*at].keys.down) {
                if cx.propagate {
                    listener(event, self, cx);
                }
            }
        }
        self.shown.keys = nodes;
        if !handled {
            self.write(event, cx);
        }
        cx.key_pressed(&event.keystroke, self);
    }
    /// Give the commands of a key until one of them is taken.
    fn dispatch_actions(
        &mut self,
        event: &KeyDownEvent,
        nodes: &[KeyNode],
        path: &[usize],
        cx: &mut App,
    ) -> bool {
        let contexts: Vec<_> = path
            .iter()
            .map(|at| nodes[*at].keys.contexts.clone())
            .collect();
        for action in cx.keymap.commands(&event.keystroke, &contexts) {
            let action = action.as_any();
            for (kind, listener) in path.iter().flat_map(|at| &nodes[*at].keys.actions) {
                if *kind == action.type_id() {
                    // Who answers keeps it, unless they say otherwise.
                    cx.propagate = false;
                    listener(action, self, cx);
                    if !cx.propagate {
                        return true;
                    }
                }
            }
        }
        false
    }
    pub(crate) fn dispatch_key_up(&mut self, event: &KeyUpEvent, cx: &mut App) {
        let nodes = std::mem::take(&mut self.shown.keys);
        cx.propagate = true;
        for at in path(&nodes, self.focus) {
            for listener in &nodes[at].keys.up {
                if cx.propagate {
                    listener(event, self, cx);
                }
            }
        }
        self.shown.keys = nodes;
    }
    fn write(&mut self, event: &KeyDownEvent, cx: &mut App) {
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
        let mut input = self.shown.input.take_if(|_| self.prompt.is_none())?;
        let result = f(&mut *input, self);
        self.shown.input = Some(input);
        Some(result)
    }

    /// Where it is on the screen, with the size of its content.
    pub fn bounds(&self) -> Bounds<Pixels> {
        Bounds::new(self.origin, self.viewport)
    }
    /// Its place without what fills the screen for a while.
    pub fn window_bounds(&self) -> WindowBounds {
        WindowBounds::Windowed(Bounds::new(self.origin, self.restored))
    }
    /// Change the text of its bar.
    pub fn set_window_title(&mut self, title: &str) {
        self.title = Some(title.to_owned());
    }
    /// Close it.
    pub fn remove_window(&mut self) {
        self.removed = true;
    }
    /// Decide what happens when the user wants to close it.
    pub fn on_window_should_close(
        &mut self,
        _cx: &App,
        decide: impl FnMut(&mut Window, &mut App) -> bool + 'static,
    ) {
        self.should_close = Some(Box::new(decide));
    }
    pub(crate) fn closes(&mut self, cx: &mut App) -> bool {
        let Some(mut decide) = self.should_close.take() else {
            return true;
        };
        let closes = decide(self, cx);
        self.should_close = Some(decide);
        closes
    }
    /// The view being drawn.
    pub fn current_view(&self) -> EntityId {
        self.view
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
        let update = match self.access.lock() {
            Ok(mut access) => {
                access.add(&update);
                access.with_question(update)
            }
            Err(_) => update,
        };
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
        // On whole pixels, as the elements inside are apart from the rest.
        let origin = point(window.whole(origin.x), window.whole(origin.y));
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
    /// In dashes.
    Dashed,
}

/// Radii of a curve inside another, at a distance.
fn less(radii: RoundedRectRadii, by: f64) -> RoundedRectRadii {
    let radius = |radius: f64| (radius - by).max(0.0);
    RoundedRectRadii::new(
        radius(radii.top_left),
        radius(radii.top_right),
        radius(radii.bottom_right),
        radius(radii.bottom_left),
    )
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
    corners: Corners,
    background: Background,
    edges: Edges,
    border: Hsla,
    style: BorderStyle,
}

impl PaintQuad {
    /// The same box with round corners.
    pub fn corner_radii(self, corners: impl Into<Corners>) -> Self {
        Self {
            corners: corners.into(),
            ..self
        }
    }
}

/// A box with a border.
pub fn quad(
    bounds: Bounds<Pixels>,
    corners: impl Into<Corners>,
    background: impl Into<Background>,
    edges: impl Into<Edges>,
    border: impl Into<Hsla>,
    style: BorderStyle,
) -> PaintQuad {
    PaintQuad {
        bounds,
        corners: corners.into(),
        background: background.into(),
        edges: edges.into(),
        border: border.into(),
        style,
    }
}

/// A box without a border.
pub fn fill(bounds: Bounds<Pixels>, background: impl Into<Background>) -> PaintQuad {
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
