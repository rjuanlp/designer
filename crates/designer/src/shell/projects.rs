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
use designer_engine::preferences::ProjectBar;

/// Identity of an open project, never used again after it closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct ProjectId(pub u64);

/// What to do once a project may be closed.
pub(super) type Then = Box<dyn FnOnce(&mut Shell, &mut Window, &mut Context<Shell>)>;

/// The state of a project that is not shown.
struct Parked {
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
    layers_scroll: gpui::UniformListScrollHandle,
    pages_scroll: gpui::ScrollHandle,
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
            layers_scroll: gpui::UniformListScrollHandle::new(),
            pages_scroll: gpui::ScrollHandle::new(),
            view_epoch: 0,
            view: View::default(),
        }
    }
}

/// A place in the bar of projects.
pub(super) struct Slot {
    pub id: ProjectId,
    /// Nothing for the project shown, whose state is in the shell.
    parked: Option<Box<Parked>>,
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
    pub bar: ProjectBar,
    pub drag: Option<TabDrag>,
    pub menu: Option<(ProjectId, Point<Pixels>)>,
    pub scroll: gpui::ScrollHandle,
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
            slots: vec![Slot::new(ProjectId(1), None)],
            active: 0,
            next: 2,
            leaving: Vec::new(),
            bar,
            drag: None,
            menu: None,
            scroll: gpui::ScrollHandle::new(),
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
    fn new(id: ProjectId, parked: Option<Box<Parked>>) -> Self {
        Self {
            id,
            parked,
            place: Slide::default(),
            length: Slide::default(),
        }
    }
}

/// Name of a document: its file's, without the extension.
pub(super) fn name_of(session: &Session) -> String {
    match session.path().and_then(Path::file_stem) {
        Some(file) => file.to_string_lossy().into_owned(),
        None => session.document().name.clone(),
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
    /// The session of an open project.
    fn session_of<'a>(&'a self, slot: &'a Slot) -> &'a Session {
        slot.parked
            .as_ref()
            .map_or(&self.session, |parked| &parked.session)
    }

    /// What the bar shows, in its order. Nothing while no project is open.
    pub(super) fn tabs(&self) -> Vec<Tab> {
        let slots = self.projects.slots.iter().filter(|_| !self.home);
        slots
            .map(|slot| {
                let session = self.session_of(slot);
                Tab {
                    id: slot.id,
                    name: name_of(session),
                    dirty: session.is_dirty(),
                    screen: (slot.parked.as_ref()).map_or(self.screen, |parked| parked.screen),
                }
            })
            .collect()
    }

    /// The open project whose file is at `path`.
    pub(super) fn project_at(&self, path: &Path) -> Option<ProjectId> {
        let mut slots = self.projects.slots.iter();
        slots
            .find(|slot| self.session_of(slot).is_at(path))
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

    /// Do something to a project, shown or not, if it is still open. Only for
    /// what concerns its document and its file: the gestures in progress
    /// always belong to the one shown.
    pub(super) fn on_project<R>(
        &mut self,
        id: ProjectId,
        act: impl FnOnce(&mut Self) -> R,
    ) -> Option<R> {
        let index = self.projects.index(id)?;
        let Some(mut parked) = self.projects.slots[index].parked.take() else {
            return Some(act(self));
        };
        let typing = self.text_edit.take();
        let preview = self.preview.take();
        self.exchange(&mut parked);
        let result = act(self);
        self.exchange(&mut parked);
        self.text_edit = typing;
        self.preview = preview;
        self.projects.slots[index].parked = Some(parked);
        Some(result)
    }

    // Changing the project shown.

    /// The fields with a value typed and not accepted yet.
    fn typed_fields(&self, cx: &App) -> Vec<gpui::Entity<FieldView>> {
        let mut fields: Vec<&gpui::Entity<FieldView>> = Vec::new();
        fields.extend(self.fields.iter().map(|(_, view)| view));
        fields.extend(self.style_fields.iter().map(|(_, _, view)| view));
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
        self.layer_menu = None;
        self.file_menu = false;
        self.projects.menu = None;
        self.renaming_page = None;
        // Fields know the layers of the project they were made for.
        self.fields.clear();
        self.field_target = None;
        self.style_fields.clear();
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
            .filter_map(|slot| Some(slot.parked.as_ref()?.session.revision()))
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

    /// Show an open project.
    pub(super) fn activate_project(
        &mut self,
        id: ProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.projects.index(id) else {
            return;
        };
        if index == self.projects.active {
            if self.dialog == Some(Dialog::Documents) {
                self.close_dialog(window, cx);
            }
            return;
        }
        self.leave_project(window, cx);
        let mut parked = (self.projects.slots[index].parked.take()).expect("it is not shown");
        self.exchange(&mut parked);
        self.canvas.borrow_mut().exchange_view(&mut parked.view);
        self.projects.slots[self.projects.active].parked = Some(parked);
        self.projects.active = index;
        self.enter_project(window, cx);
    }

    /// Open a document in a tab of its own and show it.
    pub(super) fn add_project(
        &mut self,
        session: Session,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave_project(window, cx);
        // `succeeding` keeps the text measurer.
        let mut parked = Box::new(Parked::new(session.succeeding(&self.session)));
        self.exchange(&mut parked);
        self.canvas.borrow_mut().exchange_view(&mut parked.view);
        let id = self.projects.new_id();
        if self.home {
            // There was only the empty document behind the documents window.
            self.retire(self.projects.current(), *parked);
            self.projects.slots = vec![Slot::new(id, None)];
        } else {
            self.projects.slots[self.projects.active].parked = Some(parked);
            self.projects.slots.push(Slot::new(id, None));
        }
        self.projects.active = self.projects.slots.len() - 1;
        self.enter_project(window, cx);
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
                .is_some_and(|index| this.session_of(&this.projects.slots[index]).is_dirty());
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
        let Some(index) = self.projects.index(id) else {
            return;
        };
        self.on_project(id, Self::request_recovery_clear);
        let slots = &self.projects.slots;
        if slots.len() == 1 {
            let blank = Session::new(Document::empty(strings::untitled()));
            self.leave_project(window, cx);
            let mut parked = Parked::new(blank.succeeding(&self.session));
            self.exchange(&mut parked);
            self.canvas.borrow_mut().exchange_view(&mut parked.view);
            self.retire(id, parked);
            self.projects.slots = vec![Slot::new(self.projects.new_id(), None)];
            self.home = true;
            self.show_dialog(Dialog::Documents, window, cx);
            return;
        }
        if index == self.projects.active {
            let next = slots.get(index + 1).unwrap_or_else(|| &slots[index - 1]);
            self.activate_project(next.id, window, cx);
        }
        let shown = self.projects.current();
        let slot = self.projects.slots.remove(index);
        self.projects.active = self.projects.index(shown).expect("it is open");
        if let Some(parked) = slot.parked {
            self.retire(id, *parked);
        }
        cx.notify();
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
        let dirty = |slot| self.session_of(slot).is_dirty();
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
            .find(|slot| self.session_of(slot).is_dirty() && !answered.contains(&slot.id))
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
    fn finish_window(&mut self, window: &mut Window) -> bool {
        let ids: Vec<_> = self.projects.slots.iter().map(|slot| slot.id).collect();
        for id in ids {
            self.on_project(id, Self::request_recovery_clear);
        }
        self.close_after_autosave = self.autosave_running();
        if self.close_after_autosave {
            return false;
        }
        self.save_preferences(window);
        true
    }

    // Recovery snapshots.

    fn autosave_running(&self) -> bool {
        let writing = |slot: &Slot| {
            (slot.parked.as_ref())
                .map_or(self.autosave_in_flight, |parked| parked.autosave_in_flight)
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
                this.status = Some(strings::recovery_save_failed(&error).into());
            }
        });
        if open.is_none() {
            let leaving = &mut self.projects.leaving;
            for (_, mut recovery) in leaving.extract_if(.., |(own, _)| *own == id) {
                if let Err(error) = recovery.clear() {
                    self.status = Some(strings::recovery_failed(&error).into());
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
                    .map(|slot| {
                        let session = self.session_of(slot);
                        serde_json::json!({
                            "id": slot.id.0,
                            "name": name_of(session),
                            "path": session.path().map(Path::to_string_lossy),
                            "dirty": session.is_dirty(),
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
                self.activate_project(id, window, cx);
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
                if let Some(id) = self.project_at(&path) {
                    self.activate_project(id, window, cx);
                    None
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
            projects.slots.push(Slot::new(id, None));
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
