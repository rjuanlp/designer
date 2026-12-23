//! What a window is made of.

use std::{
    hash::{Hash, Hasher},
    rc::Rc,
};

use crate::{App, Bounds, Context, Entity, Pixels, SharedString, Window};

/// The place of an element in the layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LayoutId(pub(crate) taffy::NodeId);

/// A name that tells an element from its siblings.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ElementId {
    /// A name.
    Name(SharedString),
    /// A number.
    Integer(u64),
    /// A name with a number.
    NamedInteger(SharedString, u64),
}

impl From<&'static str> for ElementId {
    fn from(name: &'static str) -> Self {
        Self::Name(name.into())
    }
}
impl From<SharedString> for ElementId {
    fn from(name: SharedString) -> Self {
        Self::Name(name)
    }
}
impl From<usize> for ElementId {
    fn from(number: usize) -> Self {
        Self::Integer(number as u64)
    }
}
impl From<(&'static str, usize)> for ElementId {
    fn from((name, number): (&'static str, usize)) -> Self {
        Self::NamedInteger(name.into(), number as u64)
    }
}
impl From<(SharedString, usize)> for ElementId {
    fn from((name, number): (SharedString, usize)) -> Self {
        Self::NamedInteger(name, number as u64)
    }
}
impl From<(&'static str, u64)> for ElementId {
    fn from((name, number): (&'static str, u64)) -> Self {
        Self::NamedInteger(name.into(), number)
    }
}

/// The names from the window to an element, which stay from one frame to the
/// next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct GlobalElementId(pub(crate) u64);

impl GlobalElementId {
    pub(crate) fn child(self, id: &ElementId) -> Self {
        let mut hasher = std::hash::DefaultHasher::new();
        self.0.hash(&mut hasher);
        id.hash(&mut hasher);
        Self(hasher.finish())
    }
}

/// Where an element was written. Only here to keep the shape of [`Element`].
pub struct InspectorElementId(());

/// Something that takes room and draws. Each frame makes new ones, which
/// go through the three steps in order.
pub trait Element: 'static + IntoElement {
    /// What the first step leaves for the others.
    type RequestLayoutState: 'static;
    /// What the second step leaves for the last.
    type PrepaintState: 'static;
    /// Its name, if it keeps something between frames.
    fn id(&self) -> Option<ElementId>;
    /// Where it was written.
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
    /// Ask for room.
    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState);
    /// Know the room it got.
    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState;
    /// Draw.
    #[allow(clippy::too_many_arguments)]
    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    );
    /// Forget its type.
    fn into_any(self) -> AnyElement {
        AnyElement::new(self)
    }
}

/// What can become an element.
pub trait IntoElement: Sized {
    /// The element it becomes.
    type Element: Element;
    /// Become it.
    fn into_element(self) -> Self::Element;
    /// Become it and forget its type.
    fn into_any_element(self) -> AnyElement {
        self.into_element().into_any()
    }
}

/// An entity that can be seen.
pub trait Render: 'static + Sized {
    /// What it looks like now.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement;
}

/// Elements with others inside.
pub trait ParentElement {
    /// Add elements at the end.
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>);
    /// Add an element at the end.
    fn child(mut self, child: impl IntoElement) -> Self
    where
        Self: Sized,
    {
        self.extend(std::iter::once(child.into_any_element()));
        self
    }
    /// Add elements at the end.
    fn children(mut self, children: impl IntoIterator<Item = impl IntoElement>) -> Self
    where
        Self: Sized,
    {
        self.extend(children.into_iter().map(IntoElement::into_any_element));
        self
    }
}

/// Conditions inside a chain of calls.
pub trait FluentBuilder: Sized {
    /// Apply a function.
    fn map<U>(self, f: impl FnOnce(Self) -> U) -> U {
        f(self)
    }
    /// Apply a function if something is so.
    fn when(self, condition: bool, then: impl FnOnce(Self) -> Self) -> Self {
        if condition { then(self) } else { self }
    }
    /// Apply a function if there is a value.
    fn when_some<T>(self, option: Option<T>, then: impl FnOnce(Self, T) -> Self) -> Self {
        match option {
            Some(value) => then(self, value),
            None => self,
        }
    }
}
impl<T: IntoElement> FluentBuilder for T {}

trait Steps {
    fn request_layout(&mut self, window: &mut Window, cx: &mut App) -> LayoutId;
    fn prepaint(&mut self, window: &mut Window, cx: &mut App);
    fn paint(&mut self, window: &mut Window, cx: &mut App);
}

struct Drawable<E: Element> {
    element: E,
    id: Option<GlobalElementId>,
    layout: Option<(LayoutId, E::RequestLayoutState)>,
    prepaint: Option<(Bounds<Pixels>, E::PrepaintState)>,
}

impl<E: Element> Drawable<E> {
    fn named<R>(&mut self, window: &mut Window, f: impl FnOnce(&mut Self, &mut Window) -> R) -> R {
        let outer = window.element_path;
        if let Some(id) = self.id {
            window.element_path = id;
        }
        let result = f(self, window);
        window.element_path = outer;
        result
    }
}

impl<E: Element> Steps for Drawable<E> {
    fn request_layout(&mut self, window: &mut Window, cx: &mut App) -> LayoutId {
        self.id = self.element.id().map(|id| window.element_path.child(&id));
        self.named(window, |this, window| {
            let (id, state) = this
                .element
                .request_layout(this.id.as_ref(), None, window, cx);
            this.layout = Some((id, state));
            id
        })
    }
    fn prepaint(&mut self, window: &mut Window, cx: &mut App) {
        self.named(window, |this, window| {
            let (layout, state) = this.layout.as_mut().expect("it asked for room");
            let bounds = window.layout_bounds(*layout);
            let next = this
                .element
                .prepaint(this.id.as_ref(), None, bounds, state, window, cx);
            this.prepaint = Some((bounds, next));
        });
    }
    fn paint(&mut self, window: &mut Window, cx: &mut App) {
        self.named(window, |this, window| {
            let (_, layout) = this.layout.as_mut().expect("it asked for room");
            let (bounds, prepaint) = this.prepaint.as_mut().expect("it knows its room");
            this.element.paint(
                this.id.as_ref(),
                None,
                *bounds,
                layout,
                prepaint,
                window,
                cx,
            );
        });
    }
}

/// An element of any type.
pub struct AnyElement(Box<dyn Steps>);

impl AnyElement {
    pub(crate) fn new<E: Element>(element: E) -> Self {
        Self(Box::new(Drawable {
            element,
            id: None,
            layout: None,
            prepaint: None,
        }))
    }
    /// Ask for room.
    pub fn request_layout(&mut self, window: &mut Window, cx: &mut App) -> LayoutId {
        self.0.request_layout(window, cx)
    }
    /// Know the room it got.
    pub fn prepaint(&mut self, window: &mut Window, cx: &mut App) {
        self.0.prepaint(window, cx);
    }
    /// Draw.
    pub fn paint(&mut self, window: &mut Window, cx: &mut App) {
        self.0.paint(window, cx);
    }
}

impl IntoElement for AnyElement {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
    fn into_any_element(self) -> AnyElement {
        self
    }
}

impl Element for AnyElement {
    type RequestLayoutState = ();
    type PrepaintState = ();
    fn id(&self) -> Option<ElementId> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.0.request_layout(window, cx), ())
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.0.prepaint(window, cx);
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.0.paint(window, cx);
    }
    fn into_any(self) -> AnyElement {
        self
    }
}

/// An entity that can be seen, whatever its type.
#[derive(Clone)]
pub struct AnyView(Rc<Look>);

type Look = dyn Fn(&mut Window, &mut App) -> AnyElement;

impl AnyView {
    /// What it looks like now.
    pub(crate) fn element(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        (self.0)(window, cx)
    }
}

impl<V: Render> From<Entity<V>> for AnyView {
    fn from(entity: Entity<V>) -> Self {
        Self(Rc::new(move |_, _| {
            ViewElement(entity.clone()).into_any_element()
        }))
    }
}

/// The element of an entity.
pub struct ViewElement<V>(Entity<V>);

impl<V: Render> IntoElement for Entity<V> {
    type Element = ViewElement<V>;
    fn into_element(self) -> ViewElement<V> {
        ViewElement(self)
    }
}
impl<V: Render> IntoElement for ViewElement<V> {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}
impl<V: Render> Element for ViewElement<V> {
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();
    fn id(&self) -> Option<ElementId> {
        Some(ElementId::NamedInteger(
            SharedString::new_static("view"),
            self.0.entity_id().0,
        ))
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, AnyElement) {
        inside(&self.0, window, |window| {
            let mut element = self
                .0
                .update(cx, |view, cx| view.render(window, cx).into_any_element());
            (element.request_layout(window, cx), element)
        })
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        element: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        inside(&self.0, window, |window| element.prepaint(window, cx));
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        element: &mut AnyElement,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        inside(&self.0, window, |window| element.paint(window, cx));
    }
}

/// Do something with an entity as the current view.
fn inside<V: 'static, R>(
    entity: &Entity<V>,
    window: &mut Window,
    f: impl FnOnce(&mut Window) -> R,
) -> R {
    let outer = std::mem::replace(&mut window.view, entity.entity_id());
    let result = f(window);
    window.view = outer;
    result
}
