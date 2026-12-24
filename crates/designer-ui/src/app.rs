//! The state of the program: entities and work left for later.

use std::{
    any::Any,
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    future::Future,
    marker::PhantomData,
    ops::{Deref, DerefMut},
    path::{Path, PathBuf},
    rc::{Rc, Weak},
    sync::Arc,
};

use futures_channel::oneshot;

use crate::{
    AssetSource, AsyncApp, AsyncWindowContext, BackgroundExecutor, FocusHandle, KeyBinding,
    Keystroke, RenderImage, SharedString, Task, Window,
    action::Keymap,
    element::Render,
    image::Drawing,
    task::{Flatten, Tasks},
    window::WindowOptions,
};

type Later = Box<dyn FnOnce(&mut Window, &mut App)>;
type Dropped = Rc<RefCell<Vec<u64>>>;
type After = Box<dyn FnOnce(&mut App)>;
type Closed = Box<dyn FnMut(&mut App)>;
type KeyObserver = Box<dyn FnMut(&KeystrokeEvent, &mut Window, &mut App) -> bool>;
/// A listener, with whether someone still wants it.
type Kept<F> = (Rc<Cell<bool>>, F);

struct Observer {
    entity: u64,
    alive: Rc<Cell<bool>>,
    react: Box<dyn FnMut(&mut App) -> bool>,
}

/// A key that was pressed, whatever it did.
#[derive(Clone, Debug)]
pub struct KeystrokeEvent {
    /// Which one.
    pub keystroke: Keystroke,
}

/// The number of an entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EntityId(pub(crate) u64);

/// What to choose in the window for opening files.
#[derive(Clone, Debug, Default)]
pub struct PathPromptOptions {
    /// Whether files can be chosen.
    pub files: bool,
    /// Whether folders can be chosen.
    pub directories: bool,
    /// Whether several can be chosen at once.
    pub multiple: bool,
    /// The title of the window.
    pub prompt: Option<SharedString>,
}

type Chosen<T> = oneshot::Receiver<anyhow::Result<Option<T>>>;

/// The state shared by the whole program.
pub struct App {
    entities: HashMap<u64, Box<dyn Any>>,
    dropped: Dropped,
    next_id: u64,
    /// Work for when nothing is being updated, each for a window.
    later: Vec<(u64, Later)>,
    /// Entities that changed since the windows knew.
    pub(crate) notified: Vec<u64>,
    /// Entities used by the frame being built, if there is one.
    seen: RefCell<Option<HashSet<u64>>>,
    pub(crate) quitting: bool,
    pub(crate) propagate: bool,
    pub(crate) opening: Vec<(WindowOptions, crate::window::BuildRoot)>,
    clipboard: Option<arboard::Clipboard>,
    pub(crate) this: Weak<RefCell<App>>,
    pub(crate) tasks: Tasks,
    /// Left for when nothing is being updated.
    after: Vec<After>,
    /// Entities that changed since their observers knew.
    changed: Vec<u64>,
    observers: Vec<Observer>,
    key_observers: Vec<Kept<KeyObserver>>,
    closed: Vec<Kept<Closed>>,
    /// The open windows, by number.
    pub(crate) windows: Vec<u64>,
    pub(crate) keymap: Keymap,
    assets: Option<Box<dyn AssetSource>>,
    drawings: HashMap<SharedString, Option<Rc<Drawing>>>,
    /// The window that dialogs go over.
    pub(crate) native: Option<std::sync::Weak<winit::window::Window>>,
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
    id: u64,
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
            id: self.id,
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
        cx.saw(self.handle.id);
        cx.entities
            .get(&self.handle.id)
            .and_then(|entity| entity.downcast_ref())
            .expect("the entity is being updated")
    }
    /// The number of the entity.
    pub fn entity_id(&self) -> EntityId {
        EntityId(self.handle.id)
    }
    /// A handle that does not keep it.
    pub fn downgrade(&self) -> WeakEntity<T> {
        WeakEntity {
            id: self.handle.id,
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
    pub fn update<C: AppContext, R>(
        &self,
        cx: &mut C,
        update: impl FnOnce(&mut T, &mut Context<T>) -> R,
    ) -> anyhow::Result<R>
    where
        anyhow::Result<C::Result<R>>: Flatten<R>,
    {
        let entity = self
            .upgrade()
            .ok_or_else(|| anyhow::anyhow!("the entity was released"));
        Flatten::flatten(entity.map(|entity| entity.update(cx, update)))
    }
    /// Change the entity together with the window.
    pub fn update_in<R>(
        &self,
        cx: &mut AsyncWindowContext,
        update: impl FnOnce(&mut T, &mut Window, &mut Context<T>) -> R,
    ) -> anyhow::Result<R> {
        cx.update(|window, app| self.update(app, |this, cx| update(this, window, cx)))?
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
        self.saw(entity.handle.id);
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
    pub(crate) fn new_app(tasks: Tasks) -> Self {
        Self {
            entities: HashMap::new(),
            dropped: Dropped::default(),
            next_id: 0,
            later: Vec::new(),
            notified: Vec::new(),
            seen: RefCell::default(),
            quitting: false,
            propagate: true,
            opening: Vec::new(),
            clipboard: None,
            this: Weak::new(),
            tasks,
            after: Vec::new(),
            changed: Vec::new(),
            observers: Vec::new(),
            key_observers: Vec::new(),
            closed: Vec::new(),
            windows: Vec::new(),
            keymap: Keymap::default(),
            assets: None,
            drawings: HashMap::new(),
            native: None,
        }
    }

    /// Something uses an entity. If it is for a frame, the window has to know
    /// when it changes.
    fn saw(&self, entity: u64) {
        if let Some(seen) = &mut *self.seen.borrow_mut() {
            seen.insert(entity);
        }
    }
    /// Build a frame, and tell which entities it uses.
    pub(crate) fn watch(&mut self, build: impl FnOnce(&mut Self)) -> HashSet<u64> {
        *self.seen.get_mut() = Some(HashSet::new());
        build(self);
        self.seen.take().unwrap_or_default()
    }

    /// Do something in a window once this is over.
    pub(crate) fn push_later(&mut self, window: u64, later: Later) {
        self.later.push((window, later));
    }
    /// What was left for a window.
    pub(crate) fn take_later(&mut self, window: u64) -> Vec<Later> {
        let ready = self.later.extract_if(.., |(of, _)| *of == window);
        ready.map(|(_, later)| later).collect()
    }

    pub(crate) fn set_assets(&mut self, assets: Box<dyn AssetSource>) {
        self.assets = Some(assets);
    }

    /// A drawing that comes with the program. Each one is read once.
    pub(crate) fn drawing(&mut self, path: &SharedString) -> Option<Rc<Drawing>> {
        if let Some(known) = self.drawings.get(path) {
            return known.clone();
        }
        let read = || {
            let file = self.assets.as_ref()?.load(path);
            let drawing = file.and_then(|file| {
                Drawing::read(&file.ok_or_else(|| anyhow::anyhow!("there is no such file"))?)
            });
            drawing
                .inspect_err(|error| log::error!("{} cannot be drawn: {error:#}", &**path))
                .ok()
                .map(Rc::new)
        };
        let drawing = read();
        self.drawings.insert(path.clone(), drawing.clone());
        drawing
    }

    /// Tell the observers of what changed, and do what was left for later.
    /// Either may change more.
    pub(crate) fn flush(&mut self) {
        while !(self.changed.is_empty() && self.after.is_empty()) {
            let mut changed = std::mem::take(&mut self.changed);
            changed.sort_unstable();
            changed.dedup();
            let mut observers = std::mem::take(&mut self.observers);
            observers.retain_mut(|observer| {
                observer.alive.get()
                    && (changed.binary_search(&observer.entity).is_err() || (observer.react)(self))
            });
            observers.append(&mut self.observers);
            self.observers = observers;
            for after in std::mem::take(&mut self.after) {
                after(self);
            }
        }
        self.release();
    }

    pub(crate) fn key_pressed(&mut self, keystroke: &Keystroke, window: &mut Window) {
        if self.key_observers.is_empty() {
            return;
        }
        let event = KeystrokeEvent {
            keystroke: keystroke.clone(),
        };
        let mut observers = std::mem::take(&mut self.key_observers);
        observers.retain_mut(|(alive, observer)| alive.get() && observer(&event, window, self));
        observers.append(&mut self.key_observers);
        self.key_observers = observers;
    }

    pub(crate) fn window_closed(&mut self, id: u64) {
        self.windows.retain(|window| *window != id);
        self.later.retain(|(window, _)| *window != id);
        let mut closed = std::mem::take(&mut self.closed);
        closed.retain_mut(|(alive, listener)| {
            if alive.get() {
                listener(self);
            }
            alive.get()
        });
        closed.append(&mut self.closed);
        self.closed = closed;
    }

    /// The program, for work that waits.
    pub fn to_async(&self) -> AsyncApp {
        AsyncApp {
            app: self.this.clone(),
            tasks: self.tasks.clone(),
        }
    }
    /// Runs work outside the interface thread.
    pub fn background_executor(&self) -> BackgroundExecutor {
        BackgroundExecutor(self.tasks.clone())
    }
    /// Do something on another thread.
    pub fn background_spawn<R: Send + 'static>(
        &self,
        future: impl Future<Output = R> + Send + 'static,
    ) -> Task<R> {
        self.background_executor().spawn(future)
    }
    /// Do something once this is over.
    pub fn defer(&mut self, f: impl FnOnce(&mut App) + 'static) {
        self.after.push(Box::new(f));
    }
    /// Say that an entity changed, so it is drawn again.
    pub fn notify(&mut self, entity: EntityId) {
        self.notified.push(entity.0);
        self.changed.push(entity.0);
    }
    /// Give commands to keys. The latest come first.
    pub fn bind_keys(&mut self, bindings: impl IntoIterator<Item = KeyBinding>) {
        self.keymap.extend(bindings);
    }
    /// Know when a window closes.
    pub fn on_window_closed(&mut self, listener: impl FnMut(&mut App) + 'static) -> Subscription {
        let subscription = Subscription::new();
        self.closed
            .push((subscription.alive.clone(), Box::new(listener)));
        subscription
    }
    /// The numbers of the open windows.
    pub fn windows(&self) -> Vec<u64> {
        self.windows.clone()
    }
    /// Forget a picture. The renderer already does with those not in use.
    pub fn drop_image(&mut self, _image: Arc<RenderImage>, _window: Option<&mut Window>) {}

    /// Let the user choose files to open. There is nothing if they cancel.
    pub fn prompt_for_paths(&self, options: PathPromptOptions) -> Chosen<Vec<PathBuf>> {
        let (sender, chosen) = oneshot::channel();
        let mut dialog = self.file_dialog();
        if let Some(title) = &options.prompt {
            dialog = dialog.set_title(&**title);
        }
        self.tasks
            .spawn(async move {
                let files = match (options.directories, options.multiple) {
                    (false, false) => dialog.pick_file().await.map(|file| vec![file]),
                    (false, true) => dialog.pick_files().await,
                    (true, false) => dialog.pick_folder().await.map(|file| vec![file]),
                    (true, true) => dialog.pick_folders().await,
                };
                let paths = files.map(|files| files.into_iter().map(PathBuf::from).collect());
                // Whoever asked may have gone.
                let _ = sender.send(Ok(paths));
            })
            .detach();
        chosen
    }
    /// Let the user choose where to save. There is nothing if they cancel.
    pub fn prompt_for_new_path(&self, directory: &Path, name: Option<&str>) -> Chosen<PathBuf> {
        let (sender, chosen) = oneshot::channel();
        let mut dialog = self.file_dialog().set_directory(directory);
        if let Some(name) = name {
            dialog = dialog.set_file_name(name);
            if let Some(extension) = Path::new(name).extension().and_then(|e| e.to_str()) {
                dialog = dialog.add_filter(extension.to_uppercase(), &[extension]);
            }
        }
        self.tasks
            .spawn(async move {
                let path = dialog.save_file().await.map(PathBuf::from);
                let _ = sender.send(Ok(path));
            })
            .detach();
        chosen
    }
    /// The dialog stays over the window, which waits for it.
    fn file_dialog(&self) -> rfd::AsyncFileDialog {
        let dialog = rfd::AsyncFileDialog::new();
        match self.native.as_ref().and_then(std::sync::Weak::upgrade) {
            Some(window) => dialog.set_parent(&*window),
            None => dialog,
        }
    }

    pub(crate) fn next_id(&mut self) -> u64 {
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
            Box::new(move |window, cx| build(window, cx).into()),
        ));
        Ok(())
    }

    /// Begin work that waits, on this thread.
    pub fn spawn<R: 'static>(&self, f: impl AsyncFnOnce(&mut AsyncApp) -> R + 'static) -> Task<R> {
        let mut cx = self.to_async();
        self.tasks.spawn(async move { f(&mut cx).await })
    }

    /// Bring the program to the front. New windows already open there.
    pub fn activate(&mut self, _ignoring_other_apps: bool) {}

    /// Close the program.
    pub fn quit(&mut self) {
        self.quitting = true;
    }

    /// Let a command go on to the elements further out.
    pub fn propagate(&mut self) {
        self.propagate = true;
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
        if let Err(error) = self.with_clipboard(|clipboard| clipboard.set_text(&item.text)) {
            log::warn!("The clipboard refused the text: {error}");
            return;
        }
        #[cfg(windows)]
        if let Some(Err(error)) =
            (item.metadata).map(|metadata| clipboard::write(&item.text, &metadata))
        {
            log::warn!("The clipboard refused what goes with the text: {error}");
        }
    }

    /// What was copied, if it is text.
    pub fn read_from_clipboard(&mut self) -> Option<ClipboardItem> {
        self.with_clipboard(arboard::Clipboard::get_text)
            .ok()
            .map(|text| ClipboardItem {
                #[cfg(windows)]
                metadata: clipboard::read(&text),
                #[cfg(not(windows))]
                metadata: None,
                text,
            })
    }

    /// The files that were copied, as in the file explorer.
    pub fn read_files_from_clipboard(&mut self) -> Vec<std::path::PathBuf> {
        (self.with_clipboard(|clipboard| clipboard.get().file_list())).unwrap_or_default()
    }

    /// The picture that was copied, as a PNG. Nothing if there is none.
    pub fn read_picture_from_clipboard(&mut self) -> Option<Result<Vec<u8>, String>> {
        let picture = match self.with_clipboard(arboard::Clipboard::get_image) {
            Ok(picture) => picture,
            Err(arboard::Error::ContentNotAvailable) => return None,
            Err(error) => return Some(Err(error.to_string())),
        };
        Some(png(picture.width, picture.height, &picture.bytes))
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

/// Some pixels as a PNG file, made fast rather than small.
fn png(width: usize, height: usize, pixels: &[u8]) -> Result<Vec<u8>, String> {
    use image::{ImageEncoder as _, codecs::png};
    let mut data = Vec::new();
    let to = png::PngEncoder::new_with_quality(
        &mut data,
        png::CompressionType::Fast,
        png::FilterType::Adaptive,
    );
    let color = image::ExtendedColorType::Rgba8;
    (to.write_image(pixels, width as u32, height as u32, color)).map_err(|e| e.to_string())?;
    Ok(data)
}

/// Text for the clipboard.
#[derive(Clone, Debug)]
pub struct ClipboardItem {
    text: String,
    metadata: Option<String>,
}

/// What goes with a text in the clipboard, for other windows of Designer.
#[cfg(windows)]
mod clipboard {
    use std::hash::{Hash as _, Hasher as _};

    use clipboard_win::{Clipboard, SysResult, raw, register_format};

    fn formats() -> Option<(u32, u32)> {
        Some((
            register_format("Designer text hash")?.get(),
            register_format("Designer metadata")?.get(),
        ))
    }

    /// Tells whether the text is still the one that the rest goes with.
    fn hash(text: &str) -> [u8; 8] {
        let mut hasher = seahash::SeaHasher::new();
        text.hash(&mut hasher);
        hasher.finish().to_ne_bytes()
    }

    pub(super) fn write(text: &str, metadata: &str) -> SysResult<()> {
        let Some((hash_format, format)) = formats() else {
            return Ok(());
        };
        let _open = Clipboard::new_attempts(10)?;
        raw::set_without_clear(hash_format, &hash(text))?;
        let units = metadata.encode_utf16().chain([0]);
        let bytes: Vec<u8> = units.flat_map(u16::to_ne_bytes).collect();
        raw::set_without_clear(format, &bytes)
    }

    pub(super) fn read(text: &str) -> Option<String> {
        let (hash_format, format) = formats()?;
        let _open = Clipboard::new_attempts(10).ok()?;
        let mut bytes = Vec::new();
        raw::get_vec(hash_format, &mut bytes).ok()?;
        // The system may give more bytes than there were.
        if !bytes.starts_with(&hash(text)) {
            return None;
        }
        bytes.clear();
        raw::get_vec(format, &mut bytes).ok()?;
        let units = bytes
            .as_chunks()
            .0
            .iter()
            .map(|unit| u16::from_ne_bytes(*unit));
        let units: Vec<u16> = units.take_while(|unit| *unit != 0).collect();
        Some(String::from_utf16_lossy(&units))
    }
}

impl ClipboardItem {
    /// An item with a text.
    pub fn new_string(text: String) -> Self {
        Self {
            text,
            metadata: None,
        }
    }
    /// An item with a text, and something else that only programs like this
    /// one read.
    pub fn new_string_with_metadata(text: String, metadata: String) -> Self {
        Self {
            text,
            metadata: Some(metadata),
        }
    }
    /// Its text.
    pub fn text(&self) -> Option<String> {
        Some(self.text.clone())
    }
    /// What goes with the text.
    pub fn metadata(&self) -> Option<&String> {
        self.metadata.as_ref()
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
        let id = self.entity.id;
        self.app.notify(EntityId(id));
    }
    /// The number of the entity being updated.
    pub fn entity_id(&self) -> EntityId {
        EntityId(self.entity.id)
    }
    /// Begin work that waits, on this thread.
    pub fn spawn<R: 'static>(
        &self,
        f: impl AsyncFnOnce(WeakEntity<T>, &mut AsyncApp) -> R + 'static,
    ) -> Task<R> {
        let (this, mut cx) = (self.weak_entity(), self.to_async());
        self.tasks.spawn(async move { f(this, &mut cx).await })
    }
    /// Begin work that waits and uses the window.
    pub fn spawn_in<R: 'static>(
        &self,
        window: &Window,
        f: impl AsyncFnOnce(WeakEntity<T>, &mut AsyncWindowContext) -> R + 'static,
    ) -> Task<R> {
        let this = self.weak_entity();
        let mut cx = AsyncWindowContext {
            app: self.to_async(),
            window: window.this.clone(),
        };
        self.tasks.spawn(async move { f(this, &mut cx).await })
    }
    /// Do something once this is over.
    pub fn defer_in(
        &mut self,
        window: &Window,
        f: impl FnOnce(&mut T, &mut Window, &mut Context<T>) + 'static,
    ) {
        let entity = self.weak_entity();
        window.defer(self, move |window, cx| {
            // It may be gone by then.
            let _ = entity.update(cx, |this, cx| f(this, window, cx));
        });
    }
    /// Know when an entity changes.
    pub fn observe<U: 'static>(
        &mut self,
        entity: &Entity<U>,
        mut listener: impl FnMut(&mut T, Entity<U>, &mut Context<T>) + 'static,
    ) -> Subscription {
        let (this, observed) = (self.weak_entity(), entity.downgrade());
        let subscription = Subscription::new();
        self.app.observers.push(Observer {
            entity: observed.id,
            alive: subscription.alive.clone(),
            react: Box::new(move |cx| {
                let Some(observed) = observed.upgrade() else {
                    return false;
                };
                this.update(cx, |this, cx| listener(this, observed, cx))
                    .is_ok()
            }),
        });
        subscription
    }
    /// Know every key that is pressed, once it did what it does.
    pub fn observe_keystrokes(
        &mut self,
        mut listener: impl FnMut(&mut T, &KeystrokeEvent, &mut Window, &mut Context<T>) + 'static,
    ) -> Subscription {
        let this = self.weak_entity();
        let subscription = Subscription::new();
        self.app.key_observers.push((
            subscription.alive.clone(),
            Box::new(move |event, window, cx| {
                this.update(cx, |this, cx| listener(this, event, window, cx))
                    .is_ok()
            }),
        ));
        subscription
    }
    /// A function that updates the entity and gives something back.
    pub fn processor<E, R>(
        &self,
        f: impl Fn(&mut T, E, &mut Window, &mut Context<T>) -> R + 'static,
    ) -> impl Fn(E, &mut Window, &mut App) -> R + 'static {
        let entity = self.entity();
        move |event, window, cx| entity.update(cx, |this, cx| f(this, event, window, cx))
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
    fn observers_know_of_changes_while_someone_wants_them() {
        let mut app = App::new_app(Tasks::new(|| ()).0);
        let seen = Rc::new(Cell::new(0));
        let source = app.new(|_| 0);
        let mut subscription = None;
        let watcher = app.new(|cx| {
            let seen = seen.clone();
            subscription = Some(cx.observe(&source, move |_: &mut (), source, cx| {
                seen.set(*source.read(cx));
            }));
        });
        let change = |app: &mut App| {
            source.update(app, |value, cx| {
                *value += 1;
                cx.notify();
            });
            app.flush();
        };
        change(&mut app);
        assert_eq!(seen.get(), 1);
        drop(subscription);
        change(&mut app);
        assert_eq!(seen.get(), 1);
        drop(watcher);
    }

    #[test]
    fn entities_live_as_long_as_their_handles() {
        let mut app = App::new_app(Tasks::new(|| ()).0);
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
