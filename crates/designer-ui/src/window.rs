//! One window: its state and how a frame is built. What it does with it is in
//! the modules inside.

mod access;
mod events;
mod focus;
mod input;
mod layout;
mod paint;

use std::{
    any::{Any, TypeId},
    cell::RefCell,
    collections::{HashMap, HashSet},
    ops::Range,
    rc::{Rc, Weak},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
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

pub use events::{Hitbox, HitboxBehavior};
pub use focus::FocusHandle;
pub use input::{ElementInputHandler, EntityInputHandler, UTF16Selection};
pub use paint::{BorderStyle, Edges, PaintQuad, fill, quad};

pub(crate) use access::{Access, QUESTION, Question};
pub(crate) use events::Keys;
pub(crate) use input::InputHandler;
pub(crate) use paint::Layer;

use events::{KeyNode, MouseListener, hit, path};
use focus::FocusListener;
use layout::Place;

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
type ShouldClose = Box<dyn FnMut(&mut Window, &mut App) -> bool>;
type Measure =
    Box<dyn FnMut(taffy::Size<Option<f32>>, taffy::Size<taffy::AvailableSpace>) -> Size<f32>>;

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

/// An open window.
pub struct Window {
    pub(crate) id: u64,
    /// The entities that the last frame used.
    views: HashSet<u64>,
    /// When a frame is needed even if nothing changes.
    pub(crate) frame_at: Option<Instant>,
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
    /// It has to come to the front.
    pub(crate) raise: bool,
    pub(crate) viewport: Size<Pixels>,
    pub(crate) scale: f32,
    pub(crate) dirty: bool,
    default_prevented: bool,
    pub(crate) files_over: bool,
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
            id: 0,
            views: HashSet::new(),
            frame_at: None,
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
            raise: false,
            viewport,
            scale,
            dirty: true,
            default_prevented: false,
            files_over: false,
            access: Arc::default(),
            access_updates: Vec::new(),
        }
    }

    /// Some entities changed: it needs a frame if they were in the last one.
    pub(crate) fn follow_changes(&mut self, changed: &[u64]) {
        self.dirty |= changed.iter().any(|entity| self.views.contains(entity));
    }

    /// Build the next frame.
    pub(crate) fn draw(&mut self, cx: &mut App) {
        self.views = cx.watch(|cx| self.build_frame(cx));
        cx.release();
    }
    fn build_frame(&mut self, cx: &mut App) {
        // A change from here on asks for another frame instead of getting
        // lost.
        self.dirty = false;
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
        cx.push_later(self.id, Box::new(f));
    }
    /// Physical pixels in a logical one.
    pub fn scale_factor(&self) -> f32 {
        self.scale
    }
    /// Whether files are being dragged over it.
    pub fn files_over(&self) -> bool {
        self.files_over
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

    /// What the window is drawn with, once it is open.
    pub fn graphics(&self) -> Option<Graphics> {
        self.graphics.clone()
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
    /// Bring it over the others, even if it was minimized.
    pub fn activate_window(&mut self) {
        self.raise = true;
    }
    /// Whether it is the one in use.
    pub fn is_window_active(&self) -> bool {
        self.active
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
}
