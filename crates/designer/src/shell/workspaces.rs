//! The windows of the application. Each one is a workspace: it keeps by
//! itself what it has open, and can be opened again from the documents
//! window.
//!
//! The windows do not know each other. What one needs from another goes to
//! [`Windows`] as an [`Errand`], which the other does when it is free.

use super::projects::{Parked, ProjectId, name_at};
use super::*;
use crate::{bridge::PendingRequest, motion, text_field::view::FieldView};
use designer_engine::{
    preferences::{Preferences, WindowSize, same_file},
    workspaces::{Workspace, WorkspaceId, Workspaces, now_unix_ms},
};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// Size of a workspace card, of its miniature, and space to the next one.
const CARD: (f32, f32) = (218.0, 182.0);
const MINIATURE: f32 = 112.0;
const GAP: f32 = 12.0;
/// Cards in a row, with the one that opens a new workspace.
const ROW: usize = 4;
/// Hover group of a card.
const GROUP: &str = "workspace-card";

/// What a window opens with.
pub enum Start {
    /// What the command line asks for.
    Launch(Box<LaunchOptions>),
    /// What a workspace had open.
    Workspace(Workspace),
    /// Nothing but the documents window.
    Blank,
    /// A project that another window has now and gives as soon as it can.
    Project {
        /// The window that has it.
        from: WorkspaceId,
        /// Its number there.
        project: u64,
    },
}

/// Something for a window to do.
enum Errand {
    /// Answer an assistant.
    Ask(PendingRequest),
    /// Come to the front, and show a file if one is given.
    Show(Option<PathBuf>),
    /// Give a project to another window.
    Give(ProjectId, WorkspaceId),
    /// Keep a project that was in another window.
    Take(Box<Parked>),
    /// Use the colors, language and bar that were chosen in another window.
    Look,
    /// The list of workspaces changed.
    Refresh,
}

/// An open window, as the others see it.
struct Desk {
    id: WorkspaceId,
    errands: UnboundedSender<Errand>,
    /// The files it has in use.
    files: Vec<PathBuf>,
    /// How a menu calls it.
    label: String,
}

struct State {
    data_dir: PathBuf,
    list: Workspaces,
    /// The one used last is at the end.
    desks: Vec<Desk>,
    /// The window in use, once it is noted.
    in_use: Option<WorkspaceId>,
    /// Something to tell the user in the first window.
    problem: Option<String>,
}

/// Every window of the application and the list of workspaces.
#[derive(Clone)]
pub struct Windows(Rc<RefCell<State>>);

impl Windows {
    /// No windows yet, and the workspaces kept in `data_dir`.
    pub fn new(data_dir: PathBuf) -> Self {
        let (list, problem) = Workspaces::load(&data_dir);
        Self(Rc::new(RefCell::new(State {
            data_dir,
            list,
            desks: Vec::new(),
            in_use: None,
            problem: problem.map(|error| strings::workspaces_load_failed(&error)),
        })))
    }

    /// Answer assistants, and this same program when it is started again,
    /// with the window used last.
    pub fn serve(&self, cx: &App) {
        let (sender, mut requests) = unbounded_channel::<PendingRequest>();
        if crate::bridge::start_pipe_server(sender).is_err() {
            let problem = &mut self.0.borrow_mut().problem;
            problem.get_or_insert(strings::mcp_taken().to_owned());
        }
        let windows = self.clone();
        cx.spawn(async move |cx| {
            while let Some(request) = requests.recv().await {
                if cx.update(|cx| windows.answer(request, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn answer(&self, request: PendingRequest, cx: &mut App) {
        let SessionRequest::OpenWindow { data_dir, path } = &request.command else {
            // Without a window the request is dropped, and that is told.
            return self.front(Errand::Ask(request));
        };
        let reply = if !same_file(data_dir, &self.0.borrow().data_dir) {
            SessionReply::Error {
                error: "the running application keeps its data in another place".into(),
            }
        } else {
            match path.clone() {
                Some(path) => self.front(Errand::Show(Some(path))),
                None => self.open(Start::Blank, cx),
            }
            SessionReply::Ok {
                result: serde_json::json!({}),
            }
        };
        // Whoever asked may have left.
        let _ = request.reply.send(reply);
    }

    /// Open another window.
    pub fn open(&self, start: Start, cx: &mut App) {
        if let Err(error) = crate::app::open_window(self.clone(), start, cx) {
            eprintln!("Window creation failed: {error}");
        }
    }

    /// The size a window had when it was used last.
    pub fn size_of(&self, start: &Start) -> Option<WindowSize> {
        match start {
            Start::Workspace(workspace) => workspace.size,
            Start::Launch(options) if options.plain() => self.last()?.size,
            _ => None,
        }
    }

    /// The workspace used last that has something to open.
    pub(super) fn last(&self) -> Option<Workspace> {
        let state = self.0.borrow();
        (state.list.iter())
            .find(|workspace| !workspace.files.is_empty())
            .cloned()
    }

    /// Something to do for the window used last.
    fn front(&self, errand: Errand) {
        if let Some(desk) = self.0.borrow().desks.last() {
            // One that is closing does nothing.
            let _ = desk.errands.send(errand);
        }
    }

    /// Something to do for a window. Gives it back if that one is closed.
    fn send(&self, id: WorkspaceId, errand: Errand) -> Result<(), Errand> {
        match self.0.borrow().desks.iter().find(|desk| desk.id == id) {
            Some(desk) => desk.errands.send(errand).map_err(|error| error.0),
            None => Err(errand),
        }
    }

    fn tell_others(&self, id: WorkspaceId, errand: impl Fn() -> Errand) {
        for desk in self.0.borrow().desks.iter().filter(|desk| desk.id != id) {
            // One that is closing does nothing.
            let _ = desk.errands.send(errand());
        }
    }

    /// Add a window. What it has to do arrives at the second part.
    fn enter(&self, id: Option<WorkspaceId>) -> (WorkspaceId, UnboundedReceiver<Errand>) {
        let (errands, inbox) = unbounded_channel();
        let state = &mut *self.0.borrow_mut();
        let id = id.unwrap_or_else(|| state.list.new_id());
        state.desks.push(Desk {
            id,
            errands,
            files: Vec::new(),
            label: String::new(),
        });
        (id, inbox)
    }

    /// The window that has a file in use, other than `id`.
    fn holder(&self, path: &Path, id: WorkspaceId) -> Option<WorkspaceId> {
        let state = self.0.borrow();
        (state.desks.iter())
            .find(|desk| desk.id != id && desk.files.iter().any(|own| same_file(own, path)))
            .map(|desk| desk.id)
    }

    /// Write the list, or tell why it could not be.
    fn save(&self) -> Option<SharedString> {
        let state = self.0.borrow();
        let result = state.list.save(&state.data_dir);
        let error = result.err()?;
        Some(strings::workspaces_save_failed(&error).into())
    }
}

/// What a window knows of its workspace.
pub(super) struct Desktop {
    windows: Windows,
    id: WorkspaceId,
    /// The name being written, and of which workspace.
    renaming: Option<(WorkspaceId, designer_ui::Entity<FieldView>)>,
    /// Every workspace is offered, not only the last ones.
    all: bool,
}

/// What a card tells of a workspace.
pub(super) struct Card {
    id: WorkspaceId,
    name: Option<String>,
    detail: String,
    /// Projects, and which one is shown.
    projects: (usize, usize),
    shown: Option<PathBuf>,
    /// It is this window, or another one that is open.
    here: bool,
    open: bool,
}

impl Card {
    pub(super) fn id(&self) -> WorkspaceId {
        self.id
    }

    pub(super) fn label(&self) -> String {
        let name = self.name.as_deref().unwrap_or(strings::unnamed_workspace());
        format!("{name}. {}", self.detail)
    }
}

impl Desktop {
    /// Take a place among the windows, and do what the others ask.
    pub(super) fn new(
        windows: &Windows,
        start: &Start,
        window: &Window,
        cx: &mut Context<Shell>,
    ) -> Self {
        let id = match start {
            Start::Workspace(workspace) => Some(workspace.id),
            Start::Launch(options) if options.plain() => windows.last().map(|last| last.id),
            _ => None,
        };
        let (id, mut inbox) = windows.enter(id);
        cx.spawn_in(window, async move |this, cx| {
            while let Some(errand) = inbox.recv().await {
                let done = this.update_in(cx, |this, window, cx| this.run(errand, window, cx));
                if done.is_err() {
                    break;
                }
            }
        })
        .detach();
        Self {
            windows: windows.clone(),
            id,
            renaming: None,
            all: false,
        }
    }

    /// What went wrong before there was a window.
    pub(super) fn problem(&self) -> Option<SharedString> {
        self.windows.0.borrow_mut().problem.take().map(Into::into)
    }

    /// The name of this workspace, if it has one.
    pub(super) fn name(&self) -> Option<String> {
        self.windows.0.borrow().list.get(self.id)?.name.clone()
    }

    /// Note that this is the window in use.
    pub(super) fn used(&self) {
        if self.windows.0.borrow().in_use == Some(self.id) {
            return;
        }
        let state = &mut *self.windows.0.borrow_mut();
        state.in_use = Some(self.id);
        if let Some(place) = state.desks.iter().position(|desk| desk.id == self.id) {
            let desk = state.desks.remove(place);
            state.desks.push(desk);
        }
        if let Some(mut own) = state.list.get(self.id).cloned() {
            own.used_unix_ms = now_unix_ms();
            let open: Vec<_> = state.desks.iter().map(|desk| desk.id).collect();
            state.list.put(own, &open);
            // What it has open is written apart, and that tells the problem.
            let _ = state.list.save(&state.data_dir);
        }
    }

    /// The other windows and how to call them.
    pub(super) fn others(&self) -> Vec<(WorkspaceId, String)> {
        let state = self.windows.0.borrow();
        (state.desks.iter().rev())
            .filter(|desk| desk.id != self.id)
            .map(|desk| (desk.id, desk.label.clone()))
            .collect()
    }

    /// Tell the other windows that the colors or the bar changed.
    pub(super) fn look_changed(&self) {
        self.windows.tell_others(self.id, || Errand::Look);
    }
}

impl Shell {
    fn run(&mut self, errand: Errand, window: &mut Window, cx: &mut Context<Self>) {
        match errand {
            // It takes a while, so it is answered later.
            Errand::Ask(PendingRequest {
                command: SessionRequest::Export(order),
                reply,
            }) => self.draw_for_assistant(order, reply, cx),
            Errand::Ask(request) => {
                let reply = self.handle_mcp_request(request.command, window, cx);
                // The assistant may have left.
                let _ = request.reply.send(reply);
            }
            Errand::Show(path) => {
                window.activate_window();
                self.desktop.used();
                if let Some(path) = path.filter(|_| !self.prompt_pending) {
                    self.settled(window, cx, move |this, window, cx| {
                        this.open_path(&path, window, cx);
                    });
                }
            }
            Errand::Give(project, to) => self.give_project(project, to, window, cx),
            Errand::Take(parked) => {
                self.add_parked(parked, window, cx);
                self.keep_workspace(window);
                window.activate_window();
            }
            Errand::Look => {
                let data_dir = self.desktop.windows.0.borrow().data_dir.clone();
                let chosen = Preferences::load(&data_dir).preferences;
                self.dark = chosen.theme != designer_engine::preferences::Theme::Light;
                self.accent = chosen.accent;
                self.pieces.inside.mine = chosen.mine;
                self.shelf.kept = chosen.kept_arrangements.0;
                self.wheel.wheel = chosen.wheel;
                self.interface = chosen.interface;
                if self.projects.bar != chosen.project_bar {
                    self.change_bar(chosen.project_bar);
                }
                self.redraw(cx);
            }
            Errand::Refresh => cx.notify(),
        }
    }

    // Keeping what is open.

    /// Keep what this window has open now, if it changed.
    pub(super) fn keep_workspace(&mut self, window: &Window) {
        if self.benchmark.is_some() {
            return;
        }
        let (files, active) = self.open_files();
        let in_use = self.files_in_use();
        let size = window.window_bounds().get_bounds().size;
        let id = self.desktop.id;
        let changed = {
            let state = &mut *self.desktop.windows.0.borrow_mut();
            let before = state.list.get(id);
            let name = before.and_then(|own| own.name.clone());
            let label = name.clone().unwrap_or_else(|| self.document_name());
            let workspace = Workspace {
                id,
                name,
                files,
                active,
                size: Some(WindowSize {
                    width: f32::from(size.width),
                    height: f32::from(size.height),
                }),
                used_unix_ms: before.map_or_else(now_unix_ms, |own| own.used_unix_ms),
            };
            if let Some(desk) = state.desks.iter_mut().find(|desk| desk.id == id) {
                desk.files = in_use;
                desk.label = label;
            }
            let open: Vec<_> = state.desks.iter().map(|desk| desk.id).collect();
            state.list.put(workspace, &open)
        };
        if changed && let Some(problem) = self.desktop.windows.save() {
            self.status = Some(Notice::lasting(problem));
        }
    }

    /// Keep the workspace of a window that closes.
    pub(super) fn leave_workspace(&mut self, window: &Window) {
        self.keep_workspace(window);
        let id = self.desktop.id;
        let windows = &self.desktop.windows;
        {
            let state = &mut *windows.0.borrow_mut();
            state.desks.retain(|desk| desk.id != id);
            state.in_use = None;
        }
        windows.tell_others(id, || Errand::Refresh);
    }

    // Other windows.

    /// Bring to the front the window that has a file open, if there is one.
    pub(super) fn show_elsewhere(&self, path: &Path) -> bool {
        let windows = &self.desktop.windows;
        windows.holder(path, self.desktop.id).is_some_and(|other| {
            let show = Errand::Show(Some(path.to_owned()));
            windows.send(other, show).is_ok()
        })
    }

    pub(super) fn new_window(&mut self, _: &NewWindow, _: &mut Window, cx: &mut Context<Self>) {
        self.desktop.windows.open(Start::Blank, cx);
    }

    /// Put a project in a window of its own.
    pub(super) fn move_to_new_window(&mut self, id: ProjectId, cx: &mut Context<Self>) {
        // It asks for the project once it is open, so nothing is in between.
        let start = Start::Project {
            from: self.desktop.id,
            project: id.0,
        };
        self.desktop.windows.open(start, cx);
    }

    /// Ask for the project this window was opened for.
    pub(super) fn ask_for_project(&self, from: WorkspaceId, project: u64) {
        let give = Errand::Give(ProjectId(project), self.desktop.id);
        // If that window closed there is nothing to take.
        let _ = self.desktop.windows.send(from, give);
    }

    /// Put a project, with its history, in another window.
    pub(super) fn give_project(
        &mut self,
        id: ProjectId,
        to: WorkspaceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.home || self.prompt_pending {
            return self.nothing_to_give(to);
        }
        self.settled(window, cx, move |this, window, cx| {
            // It has to be read to be moved.
            if !this.activate_project(id, window, cx) {
                return this.nothing_to_give(to);
            }
            if this.is_writing(id) {
                cx.spawn_in(window, async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(30))
                        .await;
                    // The window may have closed.
                    let _ = this.update_in(cx, |this, window, cx| {
                        this.give_project(id, to, window, cx);
                    });
                })
                .detach();
                return;
            }
            let Some(parked) = this.take_out(id, window, cx) else {
                return;
            };
            // The other window is told where the file is now, not at the
            // next look.
            this.keep_workspace(window);
            if let Err(Errand::Take(parked)) = this.desktop.windows.send(to, Errand::Take(parked)) {
                return this.add_parked(parked, window, cx);
            }
            // A window that is left with nothing to come back to closes.
            let (files, _) = this.open_files();
            if this.home
                && files.is_empty()
                && this.desktop.name().is_none()
                && this.finish_window(window)
            {
                this.close_approved = true;
                window.remove_window();
            }
        });
    }

    /// Leave the window that waits for a project with something to do.
    fn nothing_to_give(&self, to: WorkspaceId) {
        // If it closed there is nothing to do.
        let _ = self.desktop.windows.send(to, Errand::Show(None));
    }

    // The list.

    /// The workspaces to offer: this one, and the others by when they were
    /// used.
    pub(super) fn workspace_cards(&self) -> Vec<Card> {
        let state = self.desktop.windows.0.borrow();
        let own = self.desktop.id;
        let count = |n: usize| strings::project_count(n);
        let mut cards = Vec::new();
        if !self.home {
            let tabs = self.projects.slots.len();
            cards.push(Card {
                id: own,
                name: state.list.get(own).and_then(|own| own.name.clone()),
                detail: format!("{} · {}", count(tabs), strings::in_this_window()),
                projects: (tabs, self.projects.active),
                shown: self.session.path().map(Path::to_owned),
                here: true,
                open: true,
            });
        }
        let here = !self.home;
        cards.extend(
            (state.list.iter())
                .filter(|workspace| !(here && workspace.id == own))
                .map(|workspace| {
                    let open = workspace.id != own
                        && state.desks.iter().any(|desk| desk.id == workspace.id);
                    let when = if open {
                        strings::in_another_window().to_owned()
                    } else {
                        (workspace.used().elapsed()).map_or_else(|_| String::new(), strings::ago)
                    };
                    // A long row of names must not push out when it was used.
                    let detail = if workspace.name.is_some() {
                        format!("{} · {when}", count(workspace.files.len()))
                    } else {
                        let names: Vec<_> =
                            workspace.files.iter().map(|path| name_at(path)).collect();
                        format!("{when} · {}", names.join(", "))
                    };
                    Card {
                        id: workspace.id,
                        name: workspace.name.clone(),
                        detail,
                        projects: (workspace.files.len(), workspace.active),
                        shown: workspace.files.get(workspace.active).cloned(),
                        here: false,
                        open,
                    }
                }),
        );
        cards
    }

    /// Go to a workspace: to its window, or to a new one.
    pub(super) fn open_workspace(
        &mut self,
        id: WorkspaceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.prompt_pending {
            return;
        }
        if id == self.desktop.id && !self.home {
            return self.close_dialog(window, cx);
        }
        let windows = self.desktop.windows.clone();
        if id != self.desktop.id && windows.send(id, Errand::Show(None)).is_ok() {
            return;
        }
        let found = windows.0.borrow().list.get(id).cloned();
        let Some(workspace) = found else {
            return;
        };
        if !self.home {
            self.close_dialog(window, cx);
            return windows.open(Start::Workspace(workspace), cx);
        }
        // This window has nothing: it becomes that workspace.
        let own = std::mem::replace(&mut self.desktop.id, id);
        if let Some(desk) = (windows.0.borrow_mut().desks.iter_mut()).find(|desk| desk.id == own) {
            desk.id = id;
        }
        self.reopen(workspace.files, workspace.active, window, cx);
        self.desktop.used();
        cx.notify();
    }

    /// Take a workspace off the list. Its files stay.
    fn forget_workspace(&mut self, id: WorkspaceId, cx: &mut Context<Self>) {
        self.desktop.windows.0.borrow_mut().list.remove(id);
        self.list_changed(cx);
    }

    fn list_changed(&mut self, cx: &mut Context<Self>) {
        if let Some(problem) = self.desktop.windows.save() {
            self.status = Some(Notice::lasting(problem));
        }
        let windows = &self.desktop.windows;
        windows.tell_others(self.desktop.id, || Errand::Refresh);
        cx.notify();
    }

    /// Replace the name of a card with a field.
    fn rename_workspace(&mut self, id: WorkspaceId, window: &mut Window, cx: &mut Context<Self>) {
        // One with projects that have no file yet is not in the list.
        self.keep_workspace(window);
        let state = self.desktop.windows.0.borrow();
        let name = state.list.get(id).and_then(|own| own.name.clone());
        drop(state);
        let shell = cx.weak_entity();
        let palette = self.palette();
        let view = cx.new(|cx| {
            let name = name.unwrap_or_default();
            FieldView::new(name, palette, window, cx, move |text, _, cx| {
                let name = text.clone();
                // The window may have closed.
                let _ = shell.update(cx, |this, cx| this.commit_workspace_name(id, &name, cx));
                text
            })
        });
        window.focus(&view.read(cx).focus);
        self.desktop.renaming = Some((id, view));
        cx.notify();
    }

    fn commit_workspace_name(&mut self, id: WorkspaceId, name: &str, cx: &mut Context<Self>) {
        self.desktop.renaming = None;
        {
            let state = &mut *self.desktop.windows.0.borrow_mut();
            if state.list.get(id).is_none() && !name.trim().is_empty() {
                let mut own = Workspace::new(id);
                own.name = Some(name.to_owned());
                own.used_unix_ms = now_unix_ms();
                state.list.put(own, &[]);
            }
            state.list.rename(id, name);
        }
        self.list_changed(cx);
    }

    /// Put the card back once its field lost the focus with nothing to
    /// commit.
    pub(super) fn sync_workspace_field(&mut self, window: &Window, cx: &mut Context<Self>) {
        if let Some((_, view)) = &self.desktop.renaming {
            let view = view.read(cx);
            if !view.focus.is_focused(window) && !view.is_pending() {
                self.desktop.renaming = None;
            }
        }
    }

    /// The workspaces, in the documents window.
    pub(super) fn workspaces_section(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let mut cards = self.workspace_cards();
        let more = cards.len() >= ROW;
        if !self.desktop.all {
            cards.truncate(ROW - 1);
        }
        let all = self.desktop.all;
        let toggle = more.then(|| {
            let (icon, label) = if all {
                (Icon::ChevronUp, strings::fewer_workspaces())
            } else {
                (Icon::ChevronDown, strings::all_workspaces())
            };
            icon_button("all-workspaces", icon, label, palette, false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.desktop.all = !this.desktop.all;
                    cx.notify();
                },
            ))
        });
        let new = div()
            .id("new-workspace")
            .tab_index(0)
            .group(GROUP)
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(metrics::SPACE_XS))
            .w(px(CARD.0))
            .h(px(CARD.1))
            .rounded(px(metrics::SPACE_M))
            .border_2()
            .border_dashed()
            .border_color(rgb(palette.border))
            .cursor_pointer()
            .focus(|style| style.border_color(rgb(palette.focus_ring)))
            .child(motion::hover(palette.selected_soft, metrics::RADIUS_L))
            .child(icon_image(Icon::Plus, palette.text).size(px(22.0)))
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(designer_ui::FontWeight::SEMIBOLD)
                    .child(strings::new_workspace()),
            )
            .child(muted(strings::new_window_keys(), palette).text_size(px(metrics::TEXT_S)))
            .on_click(cx.listener(|this, _, window, cx| {
                this.new_window(&NewWindow, window, cx);
            }));
        div()
            .child(
                div()
                    .flex()
                    .items_center()
                    .px(px(metrics::SPACE_XS))
                    .pt(px(metrics::SPACE_L))
                    .pb(px(metrics::SPACE_S))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .font_weight(designer_ui::FontWeight::SEMIBOLD)
                                    .child(strings::your_workspaces()),
                            )
                            .child(
                                muted(strings::workspaces_hint(), palette)
                                    .truncate()
                                    .text_size(px(metrics::TEXT_S)),
                            ),
                    )
                    .children(toggle),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(GAP))
                    .px(px(metrics::SPACE_XS))
                    .children(
                        cards
                            .into_iter()
                            .map(|card| self.workspace_card(card, palette, cx)),
                    )
                    .child(new),
            )
    }

    fn workspace_card(
        &self,
        card: Card,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let Card { id, here, open, .. } = card;
        let field = (self.desktop.renaming.as_ref())
            .filter(|(renaming, _)| *renaming == id)
            .map(|(_, view)| view.clone());
        let miniature = self.window_miniature(&card, palette);
        let name = card.name.as_deref().unwrap_or(strings::unnamed_workspace());
        let small = |name: &'static str, icon, label: &'static str| {
            icon_button((name, id.0), icon, label, palette, false)
                .size(px(24.0))
                .min_h(px(24.0))
        };
        // In reach on the workspace of this window, and on the others when
        // the pointer is there.
        let buttons = div()
            .flex()
            .flex_none()
            .when(!here, |this| {
                this.opacity(0.0)
                    .group_hover(GROUP, |style| style.opacity(1.0))
            })
            .child(
                small(
                    "rename-workspace",
                    Icon::Pencil,
                    strings::rename_workspace(),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.rename_workspace(id, window, cx);
                })),
            )
            // An open window keeps itself: there is nothing to forget.
            .when(!open, |this| {
                this.child(
                    small("forget-workspace", Icon::Close, strings::forget_workspace()).on_click(
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.forget_workspace(id, cx);
                        }),
                    ),
                )
            });
        div()
            .id(("workspace", id.0))
            .tab_index(0)
            .group(GROUP)
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(CARD.0))
            .h(px(CARD.1))
            .p(px(metrics::SPACE_S))
            .overflow_hidden()
            .rounded(px(metrics::SPACE_M))
            .border_2()
            .border_color(rgb(if here { palette.accent } else { palette.border }))
            .cursor_pointer()
            .focus(|style| style.border_color(rgb(palette.focus_ring)))
            .child(motion::hover(palette.selected_soft, metrics::RADIUS_L))
            .child(miniature)
            .child(match field {
                Some(field) => div()
                    .flex()
                    .items_center()
                    .h(px(28.0))
                    .child(div().flex_1().min_w_0().child(field))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
                None => div()
                    .flex()
                    .items_center()
                    .h(px(28.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .pl(px(metrics::SPACE_XS))
                            .text_size(px(14.0))
                            .font_weight(designer_ui::FontWeight::SEMIBOLD)
                            .child(name.to_owned()),
                    )
                    .child(buttons),
            })
            .child(
                muted(card.detail, palette)
                    .px(px(metrics::SPACE_XS))
                    .truncate()
                    .text_size(px(metrics::TEXT_S)),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                if this.desktop.renaming.is_none() {
                    this.open_workspace(id, window, cx);
                }
            }))
    }

    /// A small window: its header, a mark for each project, and the page of
    /// the one shown, with its picture when it is at hand.
    fn window_miniature(&self, card: &Card, palette: &Palette) -> Div {
        const RAIL: f32 = 14.0;
        const HEADER: f32 = 10.0;
        const PANEL: f32 = 38.0;
        let mode = if card.here {
            self.screen
        } else {
            Screen::ALL[card.id.0 as usize % Screen::ALL.len()]
        };
        let hue = theme::hue(self.accent, mode);
        let part = || div().absolute();
        let (projects, active) = card.projects;
        let marks = (0..projects.min(7)).map(|index| {
            let color = if index == active {
                hue.band
            } else {
                palette.border
            };
            part()
                .left(px(3.0))
                .top(px(HEADER + 5.0 + index as f32 * 13.0))
                .size(px(8.0))
                .rounded(px(2.5))
                .bg(rgb(color))
        });
        let rows = (0..4).map(|index| {
            part()
                .left(px(RAIL + 6.0))
                .top(px(HEADER + 9.0 + index as f32 * 9.0))
                .w(px([24.0, 18.0, 21.0, 14.0][index]))
                .h(px(3.0))
                .rounded(px(1.5))
                .bg(rgb(palette.border))
        });
        let picture = if card.here {
            self.current_thumbnail.clone()
        } else {
            let known = card
                .shown
                .as_ref()
                .and_then(|path| self.thumbnails.get(path));
            match known {
                Some(thumbnails::Recent::Ready(picture, _)) => Some(picture.clone()),
                _ => None,
            }
        };
        let page = part()
            .left(px(RAIL + PANEL + 9.0))
            .right(px(9.0))
            .top(px(HEADER + 8.0))
            .bottom(px(8.0))
            .overflow_hidden()
            .rounded(px(3.0))
            .map(|this| match picture {
                Some(picture) => this.child(thumbnails::view(picture)),
                None => this.child(
                    part()
                        .top_0()
                        .bottom_0()
                        .left(px(38.0))
                        .w(px(56.0))
                        .rounded(px(3.0))
                        .bg(rgb(0xf6f4f8)),
                ),
            });
        div()
            .relative()
            .flex_none()
            .w_full()
            .h(px(MINIATURE))
            .overflow_hidden()
            .rounded(px(6.0))
            .bg(rgb(palette.app))
            .child(
                part()
                    .left(px(RAIL))
                    .top(px(HEADER))
                    .bottom_0()
                    .w(px(PANEL))
                    .bg(rgb(palette.panel)),
            )
            .children(rows)
            .child(page)
            .child(
                part()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(HEADER))
                    .bg(rgb(hue.band)),
            )
            .children(marks)
    }
}
