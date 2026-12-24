//! The projects open in a window.
//!
//! The shell works on one project: its fields are the state of the one shown.
//! The others wait here, and showing another one exchanges the two without
//! copying a document. What ends later, such as saving in the background,
//! carries the identity of its project and finds it with
//! [`Shell::on_project`].

use super::project_bar::{Slide, TabDrag};
use super::*;
use crate::{canvas::View, text_field::view::FieldView};
use designer_engine::preferences::{ProjectBar, same_file};

/// Identity of an open project, never used again after it closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct ProjectId(pub u64);

/// What to do once a project may be closed.
pub(super) type Then = Box<dyn FnOnce(&mut Shell, &mut Window, &mut Context<Shell>)>;

/// The state of a project that is not shown.
pub(super) struct Parked {
    session: Session,
    page: PageId,
    selection: Option<NodeId>,
    others: selection_view::Others,
    folded: std::collections::HashSet<NodeId>,
    animation: crate::timeline::Timeline,
    prototype_preview: PrototypePreview,
    screen: Screen,
    interaction: Option<prototype_view::InteractionKey>,
    tool: Tool,
    recovery: RecoveryStore,
    autosave_clock: AutosaveClock,
    autosave_in_flight: bool,
    recovery_clear_pending: bool,
    layers_scroll: designer_ui::UniformListScrollHandle,
    pages_scroll: designer_ui::ScrollHandle,
    view_epoch: u64,
    view: View,
}

impl Parked {
    /// A project just opened, on its first page.
    fn new(session: Session) -> Self {
        let page = &session.document().pages[0];
        Self {
            page: page.id,
            prototype_preview: PrototypePreview::new(page),
            session,
            selection: None,
            others: Default::default(),
            folded: Default::default(),
            animation: Default::default(),
            screen: Screen::Design,
            interaction: None,
            tool: Tool::Move,
            recovery: RecoveryStore::new(&designer_engine::identity::data_dir()),
            autosave_clock: AutosaveClock::default(),
            autosave_in_flight: false,
            recovery_clear_pending: false,
            layers_scroll: designer_ui::UniformListScrollHandle::new(),
            pages_scroll: designer_ui::ScrollHandle::new(),
            view_epoch: 0,
            view: View::default(),
        }
    }
}

/// Where the state of an open project is.
enum State {
    /// In the shell: it is the one shown.
    Shown,
    Parked(Box<Parked>),
    /// Still in its file. It is read when it is shown.
    Waiting(PathBuf),
}

/// A place in the bar of projects.
pub(super) struct Slot {
    pub id: ProjectId,
    state: State,
    /// Where its tab is drawn, on its way to its place.
    pub place: Slide,
    pub length: Slide,
}

/// The open projects and their bar.
pub(super) struct Projects {
    /// In the order of the bar. There is always one: without a project open
    /// it holds the empty document behind the documents window.
    pub slots: Vec<Slot>,
    pub active: usize,
    next: u64,
    /// Snapshots still being written for projects already closed.
    leaving: Vec<(ProjectId, RecoveryStore)>,
    /// Files of this window that could not be opened, so that its workspace
    /// still has them.
    lost: Vec<PathBuf>,
    pub bar: ProjectBar,
    pub drag: Option<TabDrag>,
    pub menu: Option<(ProjectId, Point<Pixels>)>,
    pub scroll: designer_ui::ScrollHandle,
    pub drawn: project_bar::Drawn,
}

/// What the bar shows of a project.
pub(super) struct Tab {
    pub id: ProjectId,
    pub name: String,
    pub dirty: bool,
    pub screen: Screen,
}

impl Projects {
    pub(super) fn new(bar: ProjectBar) -> Self {
        Self {
            slots: vec![Slot::new(ProjectId(1), State::Shown)],
            active: 0,
            next: 2,
            leaving: Vec::new(),
            lost: Vec::new(),
            bar,
            drag: None,
            menu: None,
            scroll: designer_ui::ScrollHandle::new(),
            drawn: Default::default(),
        }
    }

    pub(super) fn index(&self, id: ProjectId) -> Option<usize> {
        self.slots.iter().position(|slot| slot.id == id)
    }

    /// The identity of the project shown.
    pub(super) fn current(&self) -> ProjectId {
        self.slots[self.active].id
    }

    fn new_id(&mut self) -> ProjectId {
        self.next += 1;
        ProjectId(self.next - 1)
    }

    /// Move a tab to another place.
    pub(super) fn reorder(&mut self, from: usize, to: usize) {
        let shown = self.current();
        let slot = self.slots.remove(from);
        self.slots.insert(to, slot);
        self.active = self.index(shown).expect("the project shown is open");
    }
}

impl Slot {
    fn new(id: ProjectId, state: State) -> Self {
        Self {
            id,
            state,
            place: Slide::default(),
            length: Slide::default(),
        }
    }
}

/// Name of a document: its file's, without the extension.
pub(super) fn name_of(session: &Session) -> String {
    match session.path() {
        Some(path) => name_at(path),
        None => session.document().name.clone(),
    }
}

/// Name of the document in a file.
pub(super) fn name_at(path: &Path) -> String {
    match path.file_stem() {
        Some(file) => file.to_string_lossy().into_owned(),
        None => path.display().to_string(),
    }
}

/// Whether nothing was ever done in a document, so another may take its
/// place without anybody missing it.
fn is_untouched(session: &Session) -> bool {
    session.path().is_none()
        && !session.is_dirty()
        && !session.can_undo()
        && !session.can_redo()
        && matches!(&session.document().pages[..], [page] if page.nodes.is_empty())
}

impl Shell {
    /// The session of an open project, unless it is still in its file.
    fn session_of<'a>(&'a self, slot: &'a Slot) -> Option<&'a Session> {
        match &slot.state {
            State::Shown => Some(&self.session),
            State::Parked(parked) => Some(&parked.session),
            State::Waiting(_) => None,
        }
    }

    fn is_dirty(&self, slot: &Slot) -> bool {
        self.session_of(slot).is_some_and(Session::is_dirty)
    }

    /// The file of an open project, if it has one.
    fn file_of<'a>(&'a self, slot: &'a Slot) -> Option<&'a Path> {
        match &slot.state {
            State::Waiting(path) => Some(path),
            _ => self.session_of(slot)?.path(),
        }
    }

    /// The files of this window in the order of the bar, and which one is
    /// shown.
    pub(super) fn open_files(&self) -> (Vec<PathBuf>, usize) {
        if self.home {
            return (self.projects.lost.clone(), 0);
        }
        let (mut files, mut active) = (Vec::new(), 0);
        for (index, slot) in self.projects.slots.iter().enumerate() {
            if index == self.projects.active {
                active = files.len();
            }
            files.extend(self.file_of(slot).map(Path::to_owned));
        }
        (files, active)
    }

    /// The files this window has in use.
    pub(super) fn files_in_use(&self) -> Vec<PathBuf> {
        let slots = self.projects.slots.iter().filter(|_| !self.home);
        slots
            .filter_map(|slot| Some(self.session_of(slot)?.path()?.to_owned()))
            .collect()
    }

    /// What the bar shows, in its order. Nothing while no project is open.
    pub(super) fn tabs(&self) -> Vec<Tab> {
        let slots = self.projects.slots.iter().filter(|_| !self.home);
        slots
            .map(|slot| Tab {
                id: slot.id,
                name: match &slot.state {
                    State::Shown => name_of(&self.session),
                    State::Parked(parked) => name_of(&parked.session),
                    State::Waiting(path) => name_at(path),
                },
                dirty: self.is_dirty(slot),
                screen: match &slot.state {
                    State::Shown => self.screen,
                    State::Parked(parked) => parked.screen,
                    State::Waiting(_) => Screen::Design,
                },
            })
            .collect()
    }

    /// The open project whose file is at `path`.
    pub(super) fn project_at(&self, path: &Path) -> Option<ProjectId> {
        let mut slots = self.projects.slots.iter();
        slots
            .find(|slot| match &slot.state {
                State::Waiting(own) => same_file(own, path),
                _ => (self.session_of(slot)).is_some_and(|session| session.is_at(path)),
            })
            .map(|slot| slot.id)
    }

    /// Exchange the state of the project in the shell with another one.
    fn exchange(&mut self, other: &mut Parked) {
        macro_rules! swap {
            ($($field:ident),+) => { $(std::mem::swap(&mut self.$field, &mut other.$field);)+ };
        }
        swap!(
            session,
            page,
            selection,
            others,
            folded,
            animation,
            prototype_preview,
            screen,
            interaction,
            tool,
            recovery,
            autosave_clock,
            autosave_in_flight,
            recovery_clear_pending,
            layers_scroll,
            pages_scroll,
            view_epoch
        );
    }

    /// Do something to a project, shown or not, if it is still open and was
    /// read from its file. Only for
    /// what concerns its document and its file: the gestures in progress
    /// always belong to the one shown.
    pub(super) fn on_project<R>(
        &mut self,
        id: ProjectId,
        act: impl FnOnce(&mut Self) -> R,
    ) -> Option<R> {
        let index = self.projects.index(id)?;
        let state = &mut self.projects.slots[index].state;
        let mut parked = match std::mem::replace(state, State::Shown) {
            State::Shown => return Some(act(self)),
            State::Parked(parked) => parked,
            waiting @ State::Waiting(_) => {
                *state = waiting;
                return None;
            }
        };
        let typing = self.text_edit.take();
        let preview = self.preview.take();
        self.exchange(&mut parked);
        let result = act(self);
        self.exchange(&mut parked);
        self.text_edit = typing;
        self.preview = preview;
        self.projects.slots[index].state = State::Parked(parked);
        Some(result)
    }

    // Changing the project shown.

    /// The fields with a value typed and not accepted yet.
    fn typed_fields(&self, cx: &App) -> Vec<designer_ui::Entity<FieldView>> {
        let mut fields: Vec<&designer_ui::Entity<FieldView>> = Vec::new();
        fields.extend(self.fields.iter().map(|(_, view)| view));
        fields.extend(self.pieces.inside.name.iter().map(|(_, view)| view));
        fields.extend(&self.easing_fields);
        fields.extend(self.effect_fields.views());
        fields.extend(&self.arrange_field);
        fields.extend(self.canvas_field.iter().map(|(_, view)| view));
        fields.extend(self.renaming_page.iter().map(|(_, view)| view));
        fields.extend(self.picker.iter().flat_map(color_view::Picker::fields));
        fields.retain(|view| view.read(cx).is_pending());
        fields.into_iter().cloned().collect()
    }

    /// Run `then` once what is being typed belongs to the project where it
    /// was typed.
    pub(super) fn settled(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.finish_text_edit(Some(window), cx);
        let typed = self.typed_fields(cx);
        if typed.is_empty() {
            return then(self, window, cx);
        }
        // A field tells the shell its value, so the shell has to be free.
        let shell = cx.entity();
        window.defer(cx, move |window, cx| {
            for field in typed {
                field.update(cx, |field, cx| field.accept(window, cx));
            }
            shell.update(cx, |this, cx| then(this, window, cx));
        });
    }

    /// End whatever is going on in the project shown.
    fn leave_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_text_edit(Some(window), cx);
        self.end_layer_search(cx);
        self.discard_paths();
        self.animation.pause();
        self.scrub = None;
        self.picker = None;
        self.font_picker = None;
        self.drag = None;
        self.drag_base = None;
        self.dragged_to = None;
        self.dragged = Default::default();
        self.preview = None;
        self.pan = None;
        self.text_press = None;
        self.selection_box = None;
        self.hovered_handle = None;
        self.row_drag = None;
        self.page_drag = None;
        self.playhead_drag = None;
        self.page_menu = None;
        self.all_pages = None;
        self.strip_page.set(None);
        self.layer_menu = None;
        self.file_menu = false;
        self.projects.menu = None;
        self.renaming_page = None;
        // Fields know the layers of the project they were made for.
        self.fields.clear();
        self.field_target = None;
        self.pieces.inside.name = None;
        self.cancel_carry();
        self.easing_target = None;
        self.easing_fields.clear();
        self.easing_draft = None;
        self.effect_fields = Default::default();
        self.arrange_field = None;
        self.canvas_field = None;
        self.item_focus
            .borrow_mut()
            .retain(|item, _| matches!(item, FocusItem::Project(_)));
        self.status = None;
        self.drop_current_thumbnail(cx);
    }

    /// Show the project just put in the shell, in one frame.
    fn enter_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A request read from any other project must not fit this one, even
        // if both have had as many changes.
        let others = (self.projects.slots.iter())
            .filter(|slot| !matches!(slot.state, State::Shown))
            .filter_map(|slot| Some(self.session_of(slot)?.revision()))
            .max();
        if let Some(others) = others {
            let before = self.session.revision();
            self.session.outrank(others);
            self.autosave_clock
                .renumber(before, self.session.revision());
        }
        self.recolor = None;
        self.mode_slide = None;
        self.home = false;
        if matches!(self.dialog, Some(Dialog::Documents | Dialog::Import)) {
            self.dismiss_dialog();
        }
        if self.dialog.is_none() {
            window.focus(&self.focus);
        }
        self.projects.drawn.reveal = true;
        self.redraw(cx);
    }

    /// Read a project that is still in its file.
    fn read_project(&mut self, index: usize) -> Result<(), (PathBuf, designer_engine::DsgError)> {
        if let State::Waiting(path) = &self.projects.slots[index].state {
            let session = Session::open(path).map_err(|error| (path.clone(), error))?;
            // `succeeding` keeps the text measurer.
            let parked = Parked::new(session.succeeding(&self.session));
            self.projects.slots[index].state = State::Parked(Box::new(parked));
        }
        Ok(())
    }

    /// Show an open project. Returns whether it is shown: one that is still
    /// in its file may not open, and then nothing changes.
    pub(super) fn activate_project(
        &mut self,
        id: ProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(index) = self.projects.index(id) else {
            return false;
        };
        if index == self.projects.active {
            if self.dialog == Some(Dialog::Documents) {
                self.close_dialog(window, cx);
            }
            return true;
        }
        if let Err((path, error)) = self.read_project(index) {
            // It may be open in another window.
            if !self.show_elsewhere(&path) {
                self.status = Some(Notice::lasting(strings::open_failed(&path, &error)));
            }
            cx.notify();
            return false;
        }
        self.leave_project(window, cx);
        let state = std::mem::replace(&mut self.projects.slots[index].state, State::Shown);
        let State::Parked(mut parked) = state else {
            unreachable!("it is not shown, and it was read above");
        };
        self.exchange(&mut parked);
        self.canvas.borrow_mut().exchange_view(&mut parked.view);
        self.projects.slots[self.projects.active].state = State::Parked(parked);
        self.projects.active = index;
        self.enter_project(window, cx);
        true
    }

    /// Open a document in a tab of its own and show it.
    pub(super) fn add_project(
        &mut self,
        session: Session,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // `succeeding` keeps the text measurer.
        let parked = Parked::new(session.succeeding(&self.session));
        self.add_parked(Box::new(parked), window, cx);
    }

    /// Show a project, with all its state, in a tab after the others.
    pub(super) fn add_parked(
        &mut self,
        mut parked: Box<Parked>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave_project(window, cx);
        self.exchange(&mut parked);
        self.canvas.borrow_mut().exchange_view(&mut parked.view);
        let id = self.projects.new_id();
        self.projects.lost.clear();
        if self.home {
            // There was only the empty document behind the documents window.
            self.retire(self.projects.current(), *parked);
            self.projects.slots = vec![Slot::new(id, State::Shown)];
        } else {
            self.projects.slots[self.projects.active].state = State::Parked(parked);
            self.projects.slots.push(Slot::new(id, State::Shown));
        }
        self.projects.active = self.projects.slots.len() - 1;
        self.enter_project(window, cx);
    }

    /// Open the files of a workspace in a window without projects. Only the
    /// one that was shown is read now; the others are when they are shown.
    /// Returns whether any could be.
    pub(super) fn reopen(
        &mut self,
        files: Vec<PathBuf>,
        active: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let order = (active..files.len()).chain((0..active.min(files.len())).rev());
        let opened = order
            .filter_map(|index| Some((index, Session::open(files.get(index)?).ok()?)))
            .next();
        let Some((shown, session)) = opened else {
            if !files.is_empty() {
                self.status = Some(strings::workspace_missing().into());
            }
            self.projects.lost = files;
            return false;
        };
        self.add_project(session, window, cx);
        let own = self.projects.slots.pop().expect("the one just opened");
        let mut slots: Vec<Slot> = (files.into_iter())
            .map(|path| Slot::new(self.projects.new_id(), State::Waiting(path)))
            .collect();
        slots[shown] = own;
        self.projects.slots = slots;
        self.projects.active = shown;
        true
    }

    /// Open a document from a file. It takes the place of a new document
    /// where nothing was done.
    pub(super) fn show_document(
        &mut self,
        session: Session,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let empty = (!self.home && is_untouched(&self.session)).then(|| self.projects.current());
        self.add_project(session, window, cx);
        if let Some(empty) = empty {
            self.remove_project(empty, window, cx);
        }
    }

    /// Show the next project of the bar, or the previous one.
    pub(super) fn step_project(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered() || self.prompt_pending {
            return;
        }
        let projects = &self.projects;
        let next = next_tab_index(Some(projects.active), projects.slots.len(), by)
            .map(|index| projects.slots[index].id);
        if let Some(id) = next {
            self.settled(window, cx, move |this, window, cx| {
                this.activate_project(id, window, cx);
            });
        }
    }

    // Closing.

    /// Close a project, asking first if it has unsaved changes.
    pub(super) fn close_project(
        &mut self,
        id: ProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.home || self.prompt_pending {
            return;
        }
        self.settled(window, cx, move |this, window, cx| {
            let dirty = (this.projects.index(id))
                .is_some_and(|index| this.is_dirty(&this.projects.slots[index]));
            let close: Then = Box::new(move |this, window, cx| this.remove_project(id, window, cx));
            if dirty {
                this.ask_to_save(id, strings::save_changes_detail(), close, window, cx);
            } else {
                close(this, window, cx);
            }
        });
    }

    /// Take a project out of the window. Its changes are not saved.
    fn remove_project(&mut self, id: ProjectId, window: &mut Window, cx: &mut Context<Self>) {
        self.on_project(id, Self::request_recovery_clear);
        if let Some(parked) = self.let_go(id, window, cx) {
            self.retire(id, *parked);
        }
    }

    /// Take a project out of the bar, with its state if it was read.
    fn let_go(
        &mut self,
        id: ProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Box<Parked>> {
        let index = self.projects.index(id)?;
        if index == self.projects.active {
            let mut others = (index + 1..self.projects.slots.len()).chain((0..index).rev());
            let next = others.find(|next| match self.read_project(*next) {
                Ok(()) => true,
                Err((path, error)) => {
                    self.status = Some(Notice::lasting(strings::open_failed(&path, &error)));
                    false
                }
            });
            let Some(next) = next else {
                return Some(self.go_home(window, cx));
            };
            self.activate_project(self.projects.slots[next].id, window, cx);
        }
        let shown = self.projects.current();
        let slot = self.projects.slots.remove(index);
        self.projects.active = self.projects.index(shown).expect("it is open");
        cx.notify();
        match slot.state {
            State::Parked(parked) => Some(parked),
            State::Shown | State::Waiting(_) => None,
        }
    }

    /// Leave the window without projects, with the documents window. Returns
    /// the one that was shown.
    fn go_home(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Box<Parked> {
        let waiting = |slot: Slot| match slot.state {
            State::Waiting(path) => Some(path),
            State::Shown | State::Parked(_) => None,
        };
        let status = self.status.take();
        let blank = Session::new(Document::empty(strings::untitled()));
        self.leave_project(window, cx);
        let mut parked = Box::new(Parked::new(blank.succeeding(&self.session)));
        self.exchange(&mut parked);
        self.canvas.borrow_mut().exchange_view(&mut parked.view);
        let slot = Slot::new(self.projects.new_id(), State::Shown);
        let slots = std::mem::replace(&mut self.projects.slots, vec![slot]);
        self.projects.lost = slots.into_iter().filter_map(waiting).collect();
        self.projects.active = 0;
        self.home = true;
        // Why the others could not take its place.
        self.status = status.filter(|_| !self.projects.lost.is_empty());
        self.show_dialog(Dialog::Documents, window, cx);
        parked
    }

    /// Take a project out of the window to put it in another one. Nothing
    /// while its snapshot is being written, or if it cannot be read.
    pub(super) fn take_out(
        &mut self,
        id: ProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Box<Parked>> {
        let writing = self.on_project(id, |this| this.autosave_in_flight)?;
        if writing {
            return None;
        }
        self.let_go(id, window, cx)
    }

    /// Whether the snapshot of a project is being written.
    pub(super) fn is_writing(&mut self, id: ProjectId) -> bool {
        self.on_project(id, |this| this.autosave_in_flight) == Some(true)
    }

    /// Leave an open document without its file, so that a recovered copy of
    /// it can have it. An unchanged one closes; one with changes stays.
    pub(super) fn give_way(&mut self, id: ProjectId) {
        self.on_project(id, |this| {
            if !this.session.is_dirty() && !this.autosave_in_flight {
                let empty = Session::new(Document::empty(strings::untitled()));
                this.session = empty.succeeding(&this.session);
                this.page = this.session.document().pages[0].id;
                this.selection = None;
                this.others = Default::default();
                this.folded.clear();
                this.prototype_preview = PrototypePreview::new(&this.session.document().pages[0]);
            }
        });
    }

    /// Let go of a project, waiting for its snapshot if it is being written.
    fn retire(&mut self, id: ProjectId, parked: Parked) {
        if parked.autosave_in_flight {
            self.projects.leaving.push((id, parked.recovery));
        }
    }

    /// Show a project and ask what to do with its changes. `then` runs once
    /// they are saved or given up.
    fn ask_to_save(
        &mut self,
        id: ProjectId,
        detail: &str,
        then: Then,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.activate_project(id, window, cx);
        self.prompt_pending = true;
        let answer = window.prompt(
            PromptLevel::Warning,
            &strings::save_changes_title(&self.document_name()),
            Some(detail),
            &[strings::discard(), strings::cancel(), strings::save()],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let answer = answer.await;
            this.update_in(cx, |this, window, cx| {
                this.prompt_pending = false;
                match answer {
                    Ok(0) => then(this, window, cx),
                    Ok(2) => this.save_and(Some(then), window, cx),
                    _ => {}
                }
            })
            .ok();
        })
        .detach();
    }

    /// Whether the window may close now. With unsaved changes the user is
    /// asked, project by project, and the window closes later if they agree.
    pub fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.close_approved {
            return true;
        }
        if self.prompt_pending {
            return false;
        }
        // What is being written is a change too.
        self.finish_text_edit(Some(window), cx);
        let dirty = |slot: &Slot| self.is_dirty(slot);
        if self.typed_fields(cx).is_empty() && !self.projects.slots.iter().any(dirty) {
            return self.finish_window(window);
        }
        cx.defer_in(window, |this, window, cx| {
            this.settled(window, cx, |this, window, cx| {
                this.close_projects(Vec::new(), window, cx);
            });
        });
        false
    }

    /// Ask about the next project with changes, and close the window after
    /// the last one. Nothing is given up until then.
    fn close_projects(
        &mut self,
        mut answered: Vec<ProjectId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let next = (self.projects.slots.iter())
            .find(|slot| self.is_dirty(slot) && !answered.contains(&slot.id))
            .map(|slot| slot.id);
        let Some(id) = next else {
            if self.finish_window(window) {
                self.close_approved = true;
                window.remove_window();
            }
            return;
        };
        let then: Then = Box::new(move |this, window, cx| {
            answered.push(id);
            this.close_projects(answered, window, cx);
        });
        self.ask_to_save(id, strings::save_before_closing_detail(), then, window, cx);
    }

    /// Clean up before the window closes. Returns whether it can close now;
    /// otherwise it does once the snapshots being written end.
    pub(super) fn finish_window(&mut self, window: &mut Window) -> bool {
        let ids: Vec<_> = self.projects.slots.iter().map(|slot| slot.id).collect();
        for id in ids {
            self.on_project(id, Self::request_recovery_clear);
        }
        self.close_after_autosave = self.autosave_running();
        if self.close_after_autosave {
            return false;
        }
        self.save_preferences(window);
        self.leave_workspace(window);
        true
    }

    // Recovery snapshots.

    fn autosave_running(&self) -> bool {
        let writing = |slot: &Slot| match &slot.state {
            State::Shown => self.autosave_in_flight,
            State::Parked(parked) => parked.autosave_in_flight,
            State::Waiting(_) => false,
        };
        !self.projects.leaving.is_empty() || self.projects.slots.iter().any(writing)
    }

    /// Write the snapshots that are due, shown or not. One at a time, so that
    /// many projects do not reach the disk together.
    pub(super) fn autosave_projects(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<_> = self.projects.slots.iter().map(|slot| slot.id).collect();
        for id in ids {
            if self.on_project(id, |this| this.autosave_recovery(id, window, cx)) == Some(true) {
                break;
            }
        }
    }

    /// Note that a snapshot was written, or why it could not be.
    pub(super) fn autosave_ended(
        &mut self,
        id: ProjectId,
        result: Result<(), designer_engine::DsgError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open = self.on_project(id, |this| {
            this.autosave_in_flight = false;
            let unwanted = std::mem::take(&mut this.recovery_clear_pending);
            if unwanted || (result.is_ok() && !this.session.is_dirty()) {
                this.request_recovery_clear();
            } else if let Err(error) = result {
                this.autosave_clock.record(None, Instant::now());
                this.status = Some(Notice::lasting(strings::recovery_save_failed(&error)));
            }
        });
        if open.is_none() {
            let leaving = &mut self.projects.leaving;
            for (_, mut recovery) in leaving.extract_if(.., |(own, _)| *own == id) {
                if let Err(error) = recovery.clear() {
                    self.status = Some(Notice::lasting(strings::recovery_failed(&error)));
                }
            }
        }
        if self.close_after_autosave && self.finish_window(window) {
            self.close_approved = true;
            window.remove_window();
        }
        cx.notify();
    }

    // Requests of assistants.

    /// Show a project, or tell why it cannot be.
    fn show_for_assistant(
        &mut self,
        id: ProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.status = None;
        if self.activate_project(id, window, cx) {
            return Ok(());
        }
        let why = self.status.as_ref().map(|status| status.to_string());
        Err(why.unwrap_or_else(|| ELSEWHERE.into()))
    }

    /// Answer a request about the open projects, or return it.
    pub(super) fn project_request(
        &mut self,
        request: SessionRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Result<serde_json::Value, String>, SessionRequest> {
        let session = match request {
            SessionRequest::ListProjects => {
                let current = self.projects.current();
                let slots = self.projects.slots.iter().filter(|_| !self.home);
                let list: Vec<_> = slots
                    .zip(self.tabs())
                    .map(|(slot, tab)| {
                        serde_json::json!({
                            "id": slot.id.0,
                            "name": tab.name,
                            "path": self.file_of(slot).map(Path::to_string_lossy),
                            "dirty": tab.dirty,
                            "active": slot.id == current,
                        })
                    })
                    .collect();
                return Ok(Ok(serde_json::json!({ "projects": list })));
            }
            SessionRequest::ActivateProject { project } => {
                let id = ProjectId(project);
                if self.home || self.projects.index(id).is_none() {
                    return Ok(Err(format!("no open project has the id {project}")));
                }
                if !self.typed_fields(cx).is_empty() {
                    return Ok(Err(BUSY.into()));
                }
                if let Err(error) = self.show_for_assistant(id, window, cx) {
                    return Ok(Err(error));
                }
                None
            }
            SessionRequest::OpenProject { .. } if !self.typed_fields(cx).is_empty() => {
                return Ok(Err(BUSY.into()));
            }
            SessionRequest::OpenProject { path: None } => {
                Some(Session::new(Document::empty(strings::untitled())))
            }
            SessionRequest::OpenProject { path: Some(path) } => {
                let path = PathBuf::from(path);
                if let Some(id) = self.project_at(&path).filter(|_| !self.home) {
                    if let Err(error) = self.show_for_assistant(id, window, cx) {
                        return Ok(Err(error));
                    }
                    None
                } else if self.show_elsewhere(&path) {
                    return Ok(Err(ELSEWHERE.into()));
                } else {
                    match Session::open(&path) {
                        Ok(session) => {
                            self.remember_document(&path);
                            Some(session)
                        }
                        Err(error) => return Ok(Err(format!("open document: {error}"))),
                    }
                }
            }
            other => return Err(other),
        };
        if let Some(session) = session {
            self.show_document(session, window, cx);
        }
        Ok(Ok(
            serde_json::json!({ "revision": self.session.revision() }),
        ))
    }

    /// Say in a reply which project it is about.
    pub(super) fn name_project(&self, result: &mut serde_json::Value) {
        if let Some(reply) = result.as_object_mut()
            && !self.home
            && !reply.contains_key("projects")
        {
            let project = serde_json::json!({
                "id": self.projects.current().0,
                "name": self.document_name(),
            });
            reply.insert("project".into(), project);
        }
    }
}

/// Why an assistant cannot change the project shown.
const BUSY: &str = "the user is typing a value in this project; retry in a moment";
/// Why a project could not be shown in this window.
const ELSEWHERE: &str = "the document is open in another window, which was brought to the front";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_document_where_nothing_was_done_gives_its_place() {
        let mut session = Session::new(Document::empty("x"));
        assert!(is_untouched(&session));
        assert!(!is_untouched(&Session::new(sample_document())));
        let page = session.document().pages[0].id;
        let rename = Operation::RenamePage {
            page,
            name: "Portada".into(),
        };
        session.apply(&[rename]).expect("renamed");
        assert!(!is_untouched(&session));
        session.undo();
        // It can still be redone.
        assert!(!is_untouched(&session));
    }

    #[test]
    fn moving_a_tab_does_not_change_the_project_shown() {
        let mut projects = Projects::new(ProjectBar::Side);
        for _ in 0..3 {
            let id = projects.new_id();
            projects.slots.push(Slot::new(id, State::Shown));
        }
        projects.active = 1;
        let shown = projects.current();
        let order = |projects: &Projects| -> Vec<u64> {
            projects.slots.iter().map(|slot| slot.id.0).collect()
        };
        for (from, to, expected) in [
            (0, 3, [2, 3, 4, 1]),
            (0, 1, [3, 2, 4, 1]),
            (3, 0, [1, 3, 2, 4]),
        ] {
            projects.reorder(from, to);
            assert_eq!(order(&projects), expected);
            assert_eq!(projects.current(), shown);
        }
    }
}
