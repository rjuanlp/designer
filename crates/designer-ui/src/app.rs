//! The state of the program: entities and work left for later.

use std::{
    any::Any,
    cell::{Cell, RefCell},
    collections::HashMap,
    marker::PhantomData,
    ops::{Deref, DerefMut},
    rc::{Rc, Weak},
};

use crate::{FocusHandle, Window, element::Render, window::WindowOptions};

type Later = Box<dyn FnOnce(&mut Window, &mut App)>;
type Dropped = Rc<RefCell<Vec<u64>>>;

/// The state shared by the whole program.
pub struct App {
    entities: HashMap<u64, Box<dyn Any>>,
    dropped: Dropped,
    next_id: u64,
    pub(crate) later: Vec<Later>,
    /// Whether an entity changed since the last frame.
    pub(crate) notified: bool,
    pub(crate) quitting: bool,
    pub(crate) propagate: bool,
    pub(crate) opening: Vec<(WindowOptions, crate::window::BuildRoot)>,
    clipboard: Option<arboard::Clipboard>,
}

struct Handle {
    id: u64,
    dropped: Dropped,
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.dropped.borrow_mut().push(self.id);
    }
}

/// Something the program keeps while there are handles to it.
pub struct Entity<T> {
    handle: Rc<Handle>,
    kind: PhantomData<fn() -> T>,
}

/// A handle that does not keep its entity.
pub struct WeakEntity<T> {
    handle: Weak<Handle>,
    kind: PhantomData<fn() -> T>,
}

impl<T> Clone for Entity<T> {
    fn clone(&self) -> Self {
        Self {
            handle: self.handle.clone(),
            kind: PhantomData,
        }
    }
}
impl<T> Clone for WeakEntity<T> {
    fn clone(&self) -> Self {
        Self {
            handle: self.handle.clone(),
            kind: PhantomData,
        }
    }
}

impl<T: 'static> Entity<T> {
    /// Change the entity.
    pub fn update<C: AppContext, R>(
        &self,
        cx: &mut C,
        update: impl FnOnce(&mut T, &mut Context<T>) -> R,
    ) -> C::Result<R> {
        cx.update_entity(self, update)
    }
    /// Look at the entity.
    pub fn read<'a>(&self, cx: &'a App) -> &'a T {
        cx.entities
            .get(&self.handle.id)
            .and_then(|entity| entity.downcast_ref())
            .expect("the entity is being updated")
    }
    /// The number of the entity.
    pub(crate) fn entity_id(&self) -> u64 {
        self.handle.id
    }
    /// A handle that does not keep it.
    pub fn downgrade(&self) -> WeakEntity<T> {
        WeakEntity {
            handle: Rc::downgrade(&self.handle),
            kind: PhantomData,
        }
    }
}

impl<T: 'static> WeakEntity<T> {
    /// The entity, if something still keeps it.
    pub fn upgrade(&self) -> Option<Entity<T>> {
        Some(Entity {
            handle: self.handle.upgrade()?,
            kind: PhantomData,
        })
    }
    /// Change the entity, if something still keeps it.
    pub fn update<R>(
        &self,
        cx: &mut App,
        update: impl FnOnce(&mut T, &mut Context<T>) -> R,
    ) -> anyhow::Result<R> {
        let entity = self
            .upgrade()
            .ok_or_else(|| anyhow::anyhow!("the entity was released"))?;
        Ok(entity.update(cx, update))
    }
}

/// What can create and change entities.
pub trait AppContext {
    /// What an operation gives back.
    type Result<T>;
    /// Keep something new.
    #[allow(clippy::wrong_self_convention, clippy::new_ret_no_self)]
    fn new<T: 'static>(
        &mut self,
        build: impl FnOnce(&mut Context<T>) -> T,
    ) -> Self::Result<Entity<T>>;
    /// Change an entity.
    fn update_entity<T: 'static, R>(
        &mut self,
        entity: &Entity<T>,
        update: impl FnOnce(&mut T, &mut Context<T>) -> R,
    ) -> Self::Result<R>;
}

impl AppContext for App {
    type Result<T> = T;
    fn new<T: 'static>(&mut self, build: impl FnOnce(&mut Context<T>) -> T) -> Entity<T> {
        let id = self.next_id();
        let entity = Entity {
            handle: Rc::new(Handle {
                id,
                dropped: self.dropped.clone(),
            }),
            kind: PhantomData,
        };
        let value = build(&mut Context {
            entity: entity.downgrade(),
            app: self,
        });
        self.entities.insert(id, Box::new(value));
        entity
    }
    fn update_entity<T: 'static, R>(
        &mut self,
        entity: &Entity<T>,
        update: impl FnOnce(&mut T, &mut Context<T>) -> R,
    ) -> R {
        // It leaves the map meanwhile, so the update can use the whole app.
        let mut value = self
            .entities
            .remove(&entity.handle.id)
            .expect("the entity is already being updated");
        let result = update(
            value.downcast_mut().expect("the type of its handle"),
            &mut Context {
                entity: entity.downgrade(),
                app: self,
            },
        );
        self.entities.insert(entity.handle.id, value);
        result
    }
}

impl<T: 'static> AppContext for Context<'_, T> {
    type Result<U> = U;
    fn new<U: 'static>(&mut self, build: impl FnOnce(&mut Context<U>) -> U) -> Entity<U> {
        self.app.new(build)
    }
    fn update_entity<U: 'static, R>(
        &mut self,
        entity: &Entity<U>,
        update: impl FnOnce(&mut U, &mut Context<U>) -> R,
    ) -> R {
        self.app.update_entity(entity, update)
    }
}

impl App {
    pub(crate) fn new_app() -> Self {
        Self {
            entities: HashMap::new(),
            dropped: Dropped::default(),
            next_id: 0,
            later: Vec::new(),
            notified: false,
            quitting: false,
            propagate: true,
            opening: Vec::new(),
            clipboard: None,
        }
    }

    fn next_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// Let go of the entities without handles. Dropping one may leave others
    /// without them.
    pub(crate) fn release(&mut self) {
        loop {
            let dropped = std::mem::take(&mut *self.dropped.borrow_mut());
            if dropped.is_empty() {
                return;
            }
            for id in dropped {
                self.entities.remove(&id);
            }
        }
    }

    /// Open a window with a view in it. It appears once the function that
    /// asked for it ends, because the platform only opens windows then.
    pub fn open_window<V: Render>(
        &mut self,
        options: WindowOptions,
        build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
    ) -> anyhow::Result<()> {
        self.opening.push((
            options,
            Box::new(move |window, cx| crate::element::view(build(window, cx))),
        ));
        Ok(())
    }

    /// Bring the program to the front. New windows already open there.
    pub fn activate(&mut self, _ignoring_other_apps: bool) {}

    /// Close the program.
    pub fn quit(&mut self) {
        self.quitting = true;
    }

    /// Keep an event from reaching the elements further out.
    pub fn stop_propagation(&mut self) {
        self.propagate = false;
    }

    /// A new place for the keyboard focus.
    pub fn focus_handle(&mut self) -> FocusHandle {
        FocusHandle::new(self.next_id())
    }

    /// Copy something.
    pub fn write_to_clipboard(&mut self, item: ClipboardItem) {
        if let Err(error) = self.with_clipboard(|clipboard| clipboard.set_text(item.0)) {
            log::warn!("The clipboard refused the text: {error}");
        }
    }

    /// What was copied, if it is text.
    pub fn read_from_clipboard(&mut self) -> Option<ClipboardItem> {
        self.with_clipboard(arboard::Clipboard::get_text)
            .ok()
            .map(ClipboardItem)
    }

    fn with_clipboard<R>(
        &mut self,
        f: impl FnOnce(&mut arboard::Clipboard) -> Result<R, arboard::Error>,
    ) -> Result<R, arboard::Error> {
        let clipboard = match &mut self.clipboard {
            Some(clipboard) => clipboard,
            none => none.insert(arboard::Clipboard::new()?),
        };
        f(clipboard)
    }
}

/// Text for the clipboard.
#[derive(Clone, Debug)]
pub struct ClipboardItem(String);

impl ClipboardItem {
    /// An item with a text.
    pub fn new_string(text: String) -> Self {
        Self(text)
    }
    /// Its text.
    pub fn text(&self) -> Option<String> {
        Some(self.0.clone())
    }
}

/// The program, from inside the update of one of its entities.
pub struct Context<'a, T> {
    entity: WeakEntity<T>,
    app: &'a mut App,
}

impl<T> Deref for Context<'_, T> {
    type Target = App;
    fn deref(&self) -> &App {
        self.app
    }
}
impl<T> DerefMut for Context<'_, T> {
    fn deref_mut(&mut self) -> &mut App {
        self.app
    }
}

impl<T: 'static> Context<'_, T> {
    /// The entity being updated.
    pub fn entity(&self) -> Entity<T> {
        self.entity
            .upgrade()
            .expect("something keeps an entity while it is updated")
    }
    /// The entity being updated, without keeping it.
    pub fn weak_entity(&self) -> WeakEntity<T> {
        self.entity.clone()
    }
    /// Say that the entity changed, so it is drawn again.
    pub fn notify(&mut self) {
        self.app.notified = true;
    }
    /// A callback for events that updates the entity.
    pub fn listener<E: ?Sized>(
        &self,
        f: impl Fn(&mut T, &E, &mut Window, &mut Context<T>) + 'static,
    ) -> impl Fn(&E, &mut Window, &mut App) + 'static {
        let entity = self.weak_entity();
        move |event, window, cx| {
            entity
                .update(cx, |this, cx| f(this, event, window, cx))
                .ok();
        }
    }
    /// Know when something gets the keyboard focus.
    pub fn on_focus(
        &mut self,
        handle: &FocusHandle,
        window: &mut Window,
        listener: impl FnMut(&mut T, &mut Window, &mut Context<T>) + 'static,
    ) -> Subscription {
        self.on_focus_change(handle, window, true, listener)
    }
    /// Know when something loses the keyboard focus.
    pub fn on_blur(
        &mut self,
        handle: &FocusHandle,
        window: &mut Window,
        listener: impl FnMut(&mut T, &mut Window, &mut Context<T>) + 'static,
    ) -> Subscription {
        self.on_focus_change(handle, window, false, listener)
    }
    fn on_focus_change(
        &mut self,
        handle: &FocusHandle,
        window: &mut Window,
        gained: bool,
        mut listener: impl FnMut(&mut T, &mut Window, &mut Context<T>) + 'static,
    ) -> Subscription {
        let (entity, id) = (self.weak_entity(), handle.id());
        window.on_focus_change(Box::new(move |before, after, window, cx| {
            let (from, to) = (before == Some(id), after == Some(id));
            if from != to && to == gained {
                entity
                    .update(cx, |this, cx| listener(this, window, cx))
                    .is_ok()
            } else {
                entity.upgrade().is_some()
            }
        }))
    }
}

/// Keeps a listener. Dropping it removes the listener.
#[must_use]
pub struct Subscription {
    pub(crate) alive: Rc<Cell<bool>>,
    detached: bool,
}

impl Subscription {
    pub(crate) fn new() -> Self {
        Self {
            alive: Rc::new(Cell::new(true)),
            detached: false,
        }
    }
    /// Keep the listener as long as what it listens to.
    pub fn detach(mut self) {
        self.detached = true;
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        if !self.detached {
            self.alive.set(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entities_live_as_long_as_their_handles() {
        let mut app = App::new_app();
        let inner = app.new(|_| 5);
        let weak = inner.downgrade();
        let outer = app.new(|_| inner);
        app.release();
        let seen = outer.update(&mut app, |inner, cx| {
            let inner = inner.clone();
            inner.update(cx, |value, _| {
                *value += 1;
                *value
            })
        });
        assert_eq!(seen, 6);
        drop(outer);
        app.release();
        assert!(weak.upgrade().is_none() && app.entities.is_empty());
    }
}
