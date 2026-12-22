//! The application shell: navigation, the design workspace and its panels.

mod benchmark_run;
mod component_view;
mod font_view;
mod inspector_view;
mod library_view;
mod pages_view;
mod panels;
mod path_view;
mod splash;
mod text_view;
mod timeline_view;

use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};

use crate::accessibility::*;
use accesskit::{Action as A11yAction, ActionRequest, NodeId as A11yNodeId};
use accesskit::{Rect as A11yRect, TreeUpdate};
use designer_core::{
    Color, DEFAULT_PROTOTYPE_DURATION_MS, Document, Easing, FillOverride, INITIAL_STATE,
    MAX_PROTOTYPE_STATES, Node, NodeId, NodeKind, NodeOverride, Operation, Page, PageId,
    PrototypeState, PrototypeStateId, PrototypeTransition, PrototypeTrigger, Rect, SequenceId,
    sample_document,
};
use designer_engine::{
    Session,
    bridge::{SessionReply, SessionRequest, execute_session_request},
    dsg,
    import::{self, ImportReport, ImportResult},
    recovery::{AutosaveClock, Orphan, RecoveryStore},
};
use designer_gpu_bridge::SharedFrame;
use designer_render::document::hit_test;
use gpui::{
    AnyElement, App, Bounds, Context, Div, ElementId, ExternalFencePoint, ExternalTexture,
    FocusHandle, KeyDownEvent, KeyUpEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, PathPromptOptions, Pixels, Point, PromptLevel, ScrollWheelEvent, SharedString,
    Stateful, Window, actions, canvas, div, prelude::*, px, rgb, svg, transparent_black,
};

use crate::{
    LaunchOptions,
    canvas::CanvasHost,
    icons::Icon,
    prototype_preview::PrototypePreview,
    strings::{self, NarrowPanel, Screen, Tool},
    theme::{self, LayoutMode, Palette, layout_mode, metrics},
};

actions!(
    designer,
    [
        /// Show or hide the timeline.
        ToggleTimeline,
        /// Switch between the light and dark themes.
        ToggleTheme,
        /// Move the current layer selection up.
        MoveSelectionUp,
        /// Move the current layer selection down.
        MoveSelectionDown,
        /// Select the first item in the current list.
        MoveSelectionHome,
        /// Select the last item in the current list.
        MoveSelectionEnd,
        /// Move the current tab selection left.
        MoveTabLeft,
        /// Move the current tab selection right.
        MoveTabRight,
        /// Move keyboard focus to the next control.
        FocusNext,
        /// Move keyboard focus to the previous control.
        FocusPrevious,
        /// Undo the last change.
        Undo,
        /// Redo the change undone last.
        Redo,
        /// Save the document to its file.
        Save,
        /// Save the document to a new file.
        SaveAs,
        /// Open a document file.
        Open,
        /// Start a new, empty document.
        NewDocument,
        /// Delete the selected layer.
        DeleteSelection,
        /// Zoom the canvas in.
        ZoomIn,
        /// Zoom the canvas out.
        ZoomOut,
        /// Fit the page content in the canvas.
        ZoomFit,
        /// Show the canvas at 100%.
        ZoomReset,
        /// Choose image files and insert them on the page.
        InsertImage,
        /// Add or remove auto layout on the selected frame.
        ToggleAutoLayout,
        /// Make the selected frame a main component.
        CreateComponent,
        /// Cancel the current drag, or clear the selection.
        Cancel
    ]
);

/// Key context of the shell, used by the key bindings.
pub const KEY_CONTEXT: &str = "Shell";

/// Fill of a new rectangle or ellipse. Document data, not an interface token.
const SHAPE_FILL: Color = Color::rgb(196, 196, 196);
/// Fill of a new frame.
const FRAME_FILL: Color = Color::rgb(255, 255, 255);
/// Size of a shape created by a click without a drag, in document units.
const CLICK_SIZE: f64 = 100.0;
/// Zoom factor of one zoom-in step.
const ZOOM_STEP: f64 = 1.25;
/// Logical pixels one wheel line scrolls.
const WHEEL_LINE: f32 = 40.0;
/// Natural-log zoom change per wheel pixel: one 120-pixel notch is about 20%.
const WHEEL_ZOOM_RATE: f64 = 0.0015;
/// How often the UI checks whether the 30-second recovery autosave is due.
const AUTOSAVE_POLL_INTERVAL: Duration = Duration::from_secs(1);

/// A pointer drag on the canvas, in page coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    /// Drawing a new node with the current tool.
    Create {
        /// Where the drag started.
        start: (f64, f64),
    },
    /// Moving an existing node.
    Move {
        /// The node being moved.
        node: NodeId,
        /// Where the drag started.
        start: (f64, f64),
        /// Bounds of the node when the drag started.
        original: Rect,
    },
}

/// Something that replaces or closes the document, and so may need the user
/// to confirm losing unsaved changes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pending {
    New,
    Sample,
    Open,
    Import,
    Close,
}

#[derive(Clone, Copy)]
enum ListMove {
    Delta(isize),
    First,
    Last,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum FocusItem {
    Layer(NodeId),
    Recent(usize),
    State(PrototypeStateId),
    Sequence(Option<SequenceId>),
    Keyframe(u32),
    Section(usize),
    Panel(usize),
}

/// The rectangle between two points, snapped to whole document units.
fn drawn_rect(start: (f64, f64), end: (f64, f64)) -> Rect {
    let (left, right) = (start.0.min(end.0).round(), start.0.max(end.0).round());
    let (top, bottom) = (start.1.min(end.1).round(), start.1.max(end.1).round());
    Rect::new(left, top, right - left, bottom - top)
}

/// The operations a drag stands for at pointer position `point`, if any.
///
/// While the pointer is still down (`finished` is false) a drag that has not
/// moved produces nothing. A finished create drag that never moved produces
/// a shape of [`CLICK_SIZE`] at the click.
fn drag_operations(
    drag: Drag,
    point: (f64, f64),
    finished: bool,
    tool: Tool,
    page: PageId,
    next_node_id: u64,
) -> Option<Vec<Operation>> {
    match drag {
        Drag::Create { start } => {
            let (kind, fill) = match tool {
                Tool::Frame => (
                    NodeKind::Frame {
                        clips_content: true,
                    },
                    FRAME_FILL,
                ),
                Tool::Rectangle => (NodeKind::Rectangle { corner_radius: 0.0 }, SHAPE_FILL),
                Tool::Ellipse => (NodeKind::Ellipse, SHAPE_FILL),
                Tool::Move | Tool::Text | Tool::Pen => return None,
            };
            let mut bounds = drawn_rect(start, point);
            if bounds.width < 1.0 && bounds.height < 1.0 {
                if !finished {
                    return None;
                }
                bounds = Rect::new(bounds.x, bounds.y, CLICK_SIZE, CLICK_SIZE);
            }
            bounds.width = bounds.width.max(1.0);
            bounds.height = bounds.height.max(1.0);
            Some(vec![Operation::AddNode {
                page,
                parent: None,
                name: format!("{} {next_node_id}", strings::kind_label(&kind)),
                kind,
                bounds,
                fill: Some(fill),
            }])
        }
        Drag::Move {
            node,
            start,
            original,
        } => {
            let dx = (point.0 - start.0).round();
            let dy = (point.1 - start.1).round();
            (dx != 0.0 || dy != 0.0).then(|| {
                vec![Operation::SetBounds {
                    page,
                    node,
                    bounds: original.translated(dx, dy),
                }]
            })
        }
    }
}

/// Add the `.dsg` extension unless the path already has it.
fn with_extension(path: PathBuf) -> PathBuf {
    let has_it = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(dsg::EXTENSION));
    if has_it {
        return path;
    }
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".");
    name.push(dsg::EXTENSION);
    path.with_file_name(name)
}

/// Root view of the application.
pub struct Shell {
    /// The hardware benchmark, when the command line asked for one.
    benchmark: Option<benchmark_run::BenchmarkRun>,
    easing_target: Option<timeline_view::EasingTarget>,
    easing_fields: Vec<gpui::Entity<crate::text_field::view::FieldView>>,
    easing_draft: Option<(usize, Easing, Point<Pixels>)>,
    fields: Vec<(
        crate::inspector::Field,
        gpui::Entity<crate::text_field::view::FieldView>,
    )>,
    field_target: Option<(PageId, NodeId, Option<PrototypeStateId>)>,
    /// Installed font families, filled in the background after start.
    font_families: std::sync::Arc<std::sync::OnceLock<Vec<String>>>,
    /// Name and color fields of the Components screen's styles.
    style_fields: Vec<(
        designer_core::StyleId,
        library_view::StyleField,
        gpui::Entity<crate::text_field::view::FieldView>,
    )>,
    /// Drag adjustment of a numeric inspector field in progress.
    scrub: Option<inspector_view::Scrub>,
    /// Text being typed on the canvas.
    text_edit: Option<crate::text_edit::TextEdit>,
    /// Keyboard focus while typing on the canvas.
    text_focus: FocusHandle,
    /// The page whose name is being typed.
    renaming_page: Option<(PageId, gpui::Entity<crate::text_field::view::FieldView>)>,
    panel_sizes: designer_engine::preferences::PanelSizes,
    /// The panel edge being dragged.
    resize: Option<panels::Resize>,
    /// Where a press with the text tool started, in page coordinates.
    text_press: Option<(f64, f64)>,
    /// Layout used for the caret, selection and live measurement.
    text_ctx: RefCell<designer_render::RenderContext>,
    /// The open font picker.
    font_picker: Option<font_view::FontPicker>,
    /// The online font catalog, loaded on first use.
    catalog: font_view::Catalog,
    /// Catalog family being downloaded.
    font_download: Option<String>,
    session: Session,
    /// The uncommitted result of the drag in progress, shown instead of the
    /// session document.
    preview: Option<Document>,
    drag: Option<Drag>,
    pen: crate::path_edit::Draft,
    path_edit: Option<path_view::Editing>,
    /// Last pointer position of the pan drag in progress, in window pixels.
    pan: Option<(f32, f32)>,
    space_held: bool,
    prompt_pending: bool,
    a11y_focus: A11yNodeId,
    a11y_cache: Option<TreeUpdate>,
    /// What the cached tree was built from: the content generation, the
    /// session revision, the page and the rest of the snapshot.
    a11y_inputs: Option<(u64, u64, PageId, A11ySnapshot<'static>)>,
    /// Changes whenever the canvas content or the selection changes.
    generation: u64,
    /// Changes whenever the canvas view must be fitted again.
    view_epoch: u64,
    status: Option<SharedString>,
    import_preview: Option<ImportResult>,
    import_report: Option<ImportReport>,
    pending_import: Option<ImportResult>,
    recent_documents: Vec<PathBuf>,
    recent_selection: Option<usize>,
    item_focus: RefCell<HashMap<FocusItem, FocusHandle>>,
    /// Scroll position of the virtualized layer list.
    layers_scroll: gpui::UniformListScrollHandle,
    /// Focus of the layer list itself, which keeps its keyboard context when
    /// the focused row scrolls out of the virtualized list.
    layers_focus: FocusHandle,
    recovery: RecoveryStore,
    recovery_queue: VecDeque<Orphan>,
    autosave_clock: AutosaveClock,
    autosave_in_flight: bool,
    recovery_clear_pending: bool,
    close_after_autosave: bool,
    close_approved: bool,
    window_title: String,
    page: PageId,
    selection: Option<NodeId>,
    screen: Screen,
    tool: Tool,
    timeline_open: bool,
    components_open: bool,
    animation: crate::timeline::Timeline,
    prototype_preview: PrototypePreview,
    dark: bool,
    narrow_panel: NarrowPanel,
    canvas: Rc<RefCell<CanvasHost>>,
    splash: splash::Splash,
    focus: FocusHandle,
    accessibility_sender: tokio::sync::mpsc::UnboundedSender<ActionRequest>,
}

impl Shell {
    /// Create the shell with the document named on the command line, or the
    /// built-in sample document.
    pub fn new(options: &LaunchOptions, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let data_dir = designer_engine::identity::data_dir();
        let recovery = RecoveryStore::new(&data_dir);
        let recovery_queue = recovery.orphans().into();
        let mut preferences =
            designer_engine::preferences::Preferences::load(&designer_engine::identity::data_dir());
        let dark = if options.light {
            false
        } else {
            preferences.preferences.theme != designer_engine::preferences::Theme::Light
        };
        let timeline_open = options.timeline || preferences.preferences.timeline_open;
        let mut status = preferences
            .problem
            .as_ref()
            .map(|error| strings::preferences_load_failed(error).into());
        let benchmark = options.benchmark.as_ref().and_then(|options| {
            benchmark_run::BenchmarkRun::new(options)
                .inspect_err(|error| eprintln!("{error}"))
                .ok()
        });
        let mut session = match &options.open {
            _ if benchmark.is_some() => Session::new(
                benchmark
                    .as_ref()
                    .map(benchmark_run::BenchmarkRun::document)
                    .expect("a benchmark"),
            ),
            Some(path) => Session::open(path).unwrap_or_else(|error| {
                status = Some(strings::open_failed(path, &error).into());
                Session::new(Document::empty(strings::UNTITLED))
            }),
            None => Session::new(sample_document()),
        };
        crate::text_measurer::register(&mut session);
        if let Some(path) = session.path() {
            preferences.preferences.remember(path);
            if let Err(error) = preferences.preferences.save(&data_dir) {
                status = Some(strings::preferences_save_failed(&error).into());
            }
        }
        let document = session.document();
        let page = document
            .pages
            .get(options.page)
            .or(document.pages.first())
            .map(|page| page.id)
            .unwrap_or(PageId(0));
        let selection = options.select.map(NodeId).filter(|id| {
            document
                .page(page)
                .is_some_and(|page| page.node(*id).is_some())
        });
        let prototype_preview = PrototypePreview::new(
            document
                .page(page)
                .expect("a validated document has its selected page"),
        );
        let (bridge_sender, mut bridge_receiver) =
            tokio::sync::mpsc::unbounded_channel::<crate::bridge::PendingRequest>();
        if let Err(error) = crate::bridge::start_pipe_server(bridge_sender) {
            status = Some(strings::mcp_server_failed(&error).into());
        }
        cx.spawn(async move |this, cx| {
            while let Some(request) = bridge_receiver.recv().await {
                let reply = this
                    .update(cx, |this, cx| this.handle_mcp_request(request.command, cx))
                    .unwrap_or_else(|error| SessionReply::Error {
                        error: format!("the editor window is unavailable: {error}"),
                    });
                let _ = request.reply.send(reply);
            }
        })
        .detach();
        let (accessibility_sender, mut accessibility_receiver) =
            tokio::sync::mpsc::unbounded_channel();
        cx.spawn_in(window, async move |this, cx| {
            while let Some(action) = accessibility_receiver.recv().await {
                if let Err(error) = this.update_in(cx, |this, window, cx| {
                    this.handle_accessibility_action(action, window, cx)
                }) {
                    eprintln!("Screen-reader action could not reach Designer: {error}");
                    break;
                }
            }
        })
        .detach();
        let gpu = cx
            .background_executor()
            .spawn(async { crate::canvas::prepare_gpu() });
        cx.spawn(async move |this, cx| {
            let gpu = gpu.await;
            let _ = this.update(cx, |this, cx| {
                this.canvas.borrow_mut().set_gpu(gpu);
                this.leave_splash(cx);
                cx.notify();
            });
        })
        .detach();
        cx.observe_keystrokes(|this, _, _, cx| this.leave_splash(cx))
            .detach();
        let shell = Self {
            splash: if benchmark.is_some() {
                splash::Splash::Gone
            } else {
                splash::Splash::Shown
            },
            benchmark,
            session,
            easing_target: None,
            easing_fields: Vec::new(),
            easing_draft: None,
            fields: Vec::new(),
            field_target: None,
            font_families: {
                let families = std::sync::Arc::new(std::sync::OnceLock::new());
                let fill = families.clone();
                std::thread::spawn(move || {
                    let _ = fill.set(designer_render::text::system_font_families());
                });
                families
            },
            scrub: None,
            style_fields: Vec::new(),
            text_edit: None,
            text_focus: cx.focus_handle(),
            renaming_page: None,
            panel_sizes: preferences.preferences.panels,
            resize: None,
            text_press: None,
            text_ctx: RefCell::default(),
            font_picker: None,
            catalog: font_view::Catalog::default(),
            font_download: None,
            preview: None,
            drag: None,
            pen: crate::path_edit::Draft::default(),
            path_edit: None,
            pan: None,
            space_held: false,
            prompt_pending: false,
            a11y_focus: A11yNodeId(0),
            a11y_cache: None,
            a11y_inputs: None,
            generation: 0,
            view_epoch: 0,
            status,
            import_preview: None,
            import_report: None,
            pending_import: None,
            recent_documents: preferences.preferences.recent.clone(),
            recent_selection: None,
            item_focus: RefCell::new(HashMap::new()),
            layers_scroll: gpui::UniformListScrollHandle::new(),
            layers_focus: cx.focus_handle(),
            recovery,
            recovery_queue,
            autosave_clock: AutosaveClock::default(),
            autosave_in_flight: false,
            recovery_clear_pending: false,
            close_after_autosave: false,
            close_approved: false,
            window_title: String::new(),
            page,
            selection,
            screen: options.screen,
            tool: Tool::Move,
            timeline_open,
            components_open: preferences.preferences.components_open,
            animation: crate::timeline::Timeline::default(),
            prototype_preview,
            dark,
            narrow_panel: options.panel,
            canvas: Rc::new(RefCell::new(CanvasHost::new())),
            focus: cx.focus_handle(),
            accessibility_sender,
        };
        cx.spawn_in(window, async move |this, cx| {
            loop {
                // GPUI's executor has no Tokio runtime; use its own timer.
                cx.background_executor().timer(AUTOSAVE_POLL_INTERVAL).await;
                if this
                    .update_in(cx, |this, window, cx| this.autosave_recovery(window, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.defer_in(window, |this, window, cx| {
            this.offer_next_recovery(window, cx);
        });
        if let Some(options) = &options.benchmark
            && shell.benchmark.is_some()
        {
            shell.canvas.borrow_mut().start_benchmark(options.frames);
        }
        shell
    }

    /// Focus handle of the shell root, focused when the window opens.
    pub fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    fn palette(&self) -> Palette {
        if self.dark { theme::DARK } else { theme::LIGHT }
    }

    /// The document to show: the drag preview if there is one.
    fn document(&self) -> &Document {
        self.preview.as_ref().unwrap_or(self.session.document())
    }

    fn current_page(&self) -> Option<&Page> {
        self.document().page(self.page)
    }

    /// The selection to show. While a new node is being drawn it is the
    /// node of the preview.
    fn shown_selection(&self) -> Option<NodeId> {
        match (self.drag, &self.preview) {
            (Some(Drag::Create { .. }), Some(_)) => {
                Some(NodeId(self.session.document().next_node_id))
            }
            _ => self.selection,
        }
    }

    /// Repaint after the canvas content or the selection changed.
    fn redraw(&mut self, cx: &mut Context<Self>) {
        self.register_document_fonts();
        self.easing_draft = None;
        let is_path = self
            .selection
            .and_then(|id| self.current_page()?.node(id))
            .is_some_and(|n| matches!(n.kind, NodeKind::Path { .. }));
        self.animation.channel = self.animation.channel.for_selection(is_path);
        self.validate_path_edit();
        self.generation += 1;
        cx.notify();
    }

    fn title(&self) -> String {
        let name = match self.session.path().and_then(Path::file_name) {
            Some(file) => file.to_string_lossy().into_owned(),
            None => self.session.document().name.clone(),
        };
        let mark = if self.session.is_dirty() { " •" } else { "" };
        format!("{name}{mark}")
    }

    fn replace_session(&mut self, session: Session, cx: &mut Context<Self>) {
        self.discard_paths();
        self.request_recovery_clear();
        self.fields.clear();
        self.item_focus.borrow_mut().clear();
        self.field_target = None;
        self.animation = crate::timeline::Timeline::default();
        self.page = session
            .document()
            .pages
            .first()
            .map_or(PageId(0), |page| page.id);
        // `succeeding` keeps the previous session's text measurer.
        self.session = session.succeeding(&self.session);
        if let Some(page) = self.session.document().page(self.page) {
            self.prototype_preview = PrototypePreview::new(page);
        }
        self.selection = None;
        self.drag = None;
        self.preview = None;
        self.import_preview = None;
        self.tool = Tool::Move;
        self.view_epoch += 1;
        self.screen = Screen::Design;
        self.redraw(cx);
    }

    fn handle_mcp_request(
        &mut self,
        request: SessionRequest,
        cx: &mut Context<Self>,
    ) -> SessionReply {
        let replace_document = matches!(
            &request,
            SessionRequest::NewDocument { .. } | SessionRequest::ImportFigmaJson { .. }
        );
        let changes_session = !matches!(
            &request,
            SessionRequest::ReadDocument
                | SessionRequest::DescribeCapabilities
                | SessionRequest::RenderSnapshot { .. }
        );
        if changes_session && (self.drag.is_some() || self.prompt_pending) {
            return SessionReply::Error {
                error: concat!(
                    "the editor is busy with a canvas drag or unsaved-changes prompt; ",
                    "finish it before retrying"
                )
                .into(),
            };
        }
        match execute_session_request(&mut self.session, request) {
            Ok(result) => {
                if changes_session {
                    if replace_document {
                        self.page = self
                            .session
                            .document()
                            .pages
                            .first()
                            .map_or(PageId(0), |page| page.id);
                        self.selection = None;
                        self.animation = crate::timeline::Timeline::default();
                        self.screen = Screen::Design;
                        self.import_preview = None;
                        self.import_report = None;
                        self.pending_import = None;
                    }
                    self.status = Some(strings::MCP_UPDATED.into());
                    self.settle(cx);
                }
                SessionReply::Ok { result }
            }
            Err(error) => SessionReply::Error { error },
        }
    }

    fn handle_accessibility_action(
        &mut self,
        request: ActionRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.a11y_cache.as_ref().is_some_and(|tree| {
            tree.nodes.iter().any(|(id, node)| {
                *id == request.target_node && node.supports_action(request.action)
            })
        }) {
            return;
        }
        self.a11y_focus = request.target_node;
        if self.timeline_accessibility(&request, window, cx) {
            return;
        }
        if self.inspector_accessibility(&request, window, cx) {
            return;
        }
        if request.action == A11yAction::Focus {
            cx.notify();
            return;
        }
        if request.action != A11yAction::Click {
            return;
        }
        let target = request.target_node.0;
        match target {
            A11Y_NEW => {
                self.guarded(Pending::New, window, cx);
                return;
            }
            A11Y_OPEN => {
                self.guarded(Pending::Open, window, cx);
                return;
            }
            A11Y_SAVE_AS => {
                self.save_as(cx);
                return;
            }
            A11Y_SAMPLE => {
                self.guarded(Pending::Sample, window, cx);
                return;
            }
            A11Y_COMPONENTS => {
                self.toggle_components(window, cx);
                return;
            }
            A11Y_TIMELINE => {
                self.toggle_timeline(&ToggleTimeline, window, cx);
                return;
            }
            A11Y_PLAY => {
                self.play_animation(cx);
                return;
            }
            A11Y_HOVER => {
                self.create_prototype_state(PrototypeTrigger::Hover, cx);
                return;
            }
            A11Y_CLICK => {
                self.create_prototype_state(PrototypeTrigger::Click, cx);
                return;
            }
            A11Y_REMOVE_STATE => {
                self.remove_prototype_state(self.prototype_preview.state(), cx);
                return;
            }
            A11Y_IMPORT_PICK => {
                self.open_import(cx);
                return;
            }
            A11Y_IMPORT_APPLY => {
                self.apply_import(window, cx);
                return;
            }
            A11Y_THEME => {
                self.toggle_theme(&ToggleTheme, window, cx);
                return;
            }
            A11Y_PANEL_BASE..=A11Y_PANEL_LAST => {
                self.select_panel(NarrowPanel::ALL[(target - A11Y_PANEL_BASE) as usize], cx);
                return;
            }
            _ => {}
        }
        if let Some(id) = target.checked_sub(A11Y_STATE_BASE) {
            self.select_prototype_state(PrototypeStateId(id), cx);
            return;
        }
        if (A11Y_NAV_BASE..A11Y_NAV_BASE + Screen::ALL.len() as u64).contains(&target) {
            let screen = Screen::ALL[(target - A11Y_NAV_BASE) as usize];
            self.select_screen(screen, cx);
        } else if (A11Y_TOOL_BASE..A11Y_TOOL_BASE + Tool::ALL.len() as u64).contains(&target) {
            self.select_tool(Tool::ALL[(target - A11Y_TOOL_BASE) as usize], cx);
        } else if target == A11Y_UNDO {
            self.undo(&Undo, window, cx);
        } else if target == A11Y_REDO {
            self.redo(&Redo, window, cx);
        } else if target == A11Y_ZOOM_OUT {
            self.zoom_out(&ZoomOut, window, cx);
        } else if target == A11Y_ZOOM_RESET {
            self.zoom_reset(&ZoomReset, window, cx);
        } else if target == A11Y_ZOOM_IN {
            self.zoom_in(&ZoomIn, window, cx);
        } else if target == A11Y_ZOOM_FIT {
            self.zoom_fit(&ZoomFit, window, cx);
        } else if target == A11Y_DELETE {
            self.delete_selection(&DeleteSelection, window, cx);
        } else if let Some(id) = target
            .checked_sub(A11Y_LAYER_BASE)
            .map(NodeId)
            .filter(|id| {
                self.current_page()
                    .is_some_and(|page| page.node(*id).is_some())
            })
        {
            self.select_layer(id, cx);
        }
    }

    fn accessibility_snapshot(&self, window: &Window) -> A11ySnapshot<'_> {
        let bounds = window.bounds();
        A11ySnapshot {
            dark: self.dark,
            components: self.components_open,
            timeline: self.timeline_open,
            timeline_state: Some((
                self.animation.channel,
                self.animation.active_sequence,
                self.current_easing(),
            )),
            playing: self.animation.is_playing(),
            time_ms: self.animation.time_ms,
            can_play: self
                .current_page()
                .is_some_and(|p| timeline_view::has_tracks(&p.animation)),
            narrow: layout_mode(f32::from(window.bounds().size.width)) == LayoutMode::Narrow,
            panel: self.narrow_panel,
            prototype_state: self.prototype_preview.state(),
            can_import: self.import_preview.is_some(),
            import_summary: self
                .import_preview
                .as_ref()
                .map(|r| &r.report)
                .or(self.import_report.as_ref())
                .map_or_else(
                    || strings::IMPORT_NO_RESULT.to_owned(),
                    |r| strings::import_summary(r.imported_nodes, import_warning_count(r)),
                ),
            focus: self.a11y_focus,
            zoom: self.canvas.borrow().zoom(),
            screen: self.screen,
            tool: self.tool,
            selection: self.selection,
            page: self.current_page(),
            can_undo: self.session.can_undo(),
            can_redo: self.session.can_redo(),
            status: self.status.as_ref().map(|status| status.to_string()),
            title: format!("{} — {}", self.title(), strings::APP_NAME),
            bounds: A11yRect::new(
                f64::from(f32::from(bounds.origin.x)),
                f64::from(f32::from(bounds.origin.y)),
                f64::from(f32::from(bounds.origin.x + bounds.size.width)),
                f64::from(f32::from(bounds.origin.y + bounds.size.height)),
            ),
        }
    }

    /// Rebuild the screen-reader tree only when what it describes changed:
    /// building it walks every layer.
    fn update_accessibility(&mut self, window: &mut Window) {
        let snapshot = self.accessibility_snapshot(window);
        let inputs = (
            self.generation,
            self.session.revision(),
            self.page,
            snapshot.without_page(),
        );
        if self.a11y_inputs.as_ref() == Some(&inputs) {
            return;
        }
        let tree = build_accessibility_tree(snapshot);
        self.a11y_inputs = Some(inputs);
        if self.a11y_cache.as_ref() != Some(&tree) {
            self.a11y_cache = Some(tree.clone());
            window.update_accessibility_tree(tree);
        }
    }

    /// Drop a selection that no longer exists, as after undo.
    fn settle(&mut self, cx: &mut Context<Self>) {
        self.animation.pause();
        if self.session.document().page(self.page).is_none()
            && let Some(page) = self.session.document().pages.first()
        {
            self.page = page.id;
        }
        self.drag = None;
        self.preview = None;
        let exists = self.selection.is_some_and(|id| {
            self.current_page()
                .is_some_and(|page| page.node(id).is_some())
        });
        if !exists {
            self.selection = None;
        }
        if let Some(page) = self.current_page() {
            self.prototype_preview = PrototypePreview::new(page);
        }
        if self.animation.active_sequence.is_some_and(|id| {
            !self
                .current_page()
                .is_some_and(|page| page.animation.sequence(id).is_some())
        }) {
            self.animation.active_sequence = None;
        }
        self.redraw(cx);
    }

    fn undo(&mut self, _: &Undo, window: &mut Window, cx: &mut Context<Self>) {
        // Typing in progress becomes one step first, so undo removes it.
        self.finish_text_edit(Some(window), cx);
        self.a11y_focus = A11yNodeId(A11Y_UNDO);
        if self.session.undo() {
            self.status = None;
            self.refresh_path_edit();
        }
        self.settle(cx);
    }

    fn redo(&mut self, _: &Redo, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_text_edit(Some(window), cx);
        self.a11y_focus = A11yNodeId(A11Y_REDO);
        if self.session.redo() {
            self.status = None;
            self.refresh_path_edit();
        }
        self.settle(cx);
    }

    fn delete_selection(&mut self, _: &DeleteSelection, _: &mut Window, cx: &mut Context<Self>) {
        if self.path_delete(cx) {
            return;
        }
        self.a11y_focus = A11yNodeId(A11Y_DELETE);
        let Some(node) = self.selection else {
            return;
        };
        let page = self.page;
        if !self
            .current_page()
            .is_some_and(|p| crate::inspector::editable(&p.nodes, node))
        {
            return;
        }
        self.status = self
            .session
            .apply(&[Operation::DeleteNode { page, node }])
            .err()
            .map(|error| strings::change_failed(&error).into());
        self.settle(cx);
    }

    fn cancel(&mut self, _: &Cancel, _: &mut Window, cx: &mut Context<Self>) {
        if self.scrub_cancel(cx) {
            return;
        }
        if self.path_edit.is_some() || !self.pen.anchors.is_empty() {
            self.discard_paths();
            self.redraw(cx);
            return;
        }
        if self.drag.take().is_none() {
            self.selection = None;
        }
        self.preview = None;
        self.redraw(cx);
    }

    fn save(&mut self, _: &Save, _: &mut Window, cx: &mut Context<Self>) {
        match self.session.save() {
            Ok(true) => {
                self.status = Some(strings::saved(self.session.path()).into());
                self.clear_recovery_after_save();
                if let Some(path) = self.session.path().map(Path::to_owned) {
                    self.remember_document(&path);
                }
            }
            Ok(false) => return self.save_as(cx),
            Err(error) => self.status = Some(strings::save_failed(&error).into()),
        }
        cx.notify();
    }

    fn save_as_action(&mut self, _: &SaveAs, _: &mut Window, cx: &mut Context<Self>) {
        self.save_as(cx);
    }

    fn save_as(&mut self, cx: &mut Context<Self>) {
        self.a11y_focus = A11yNodeId(A11Y_SAVE_AS);
        let (directory, name) = match self.session.path() {
            Some(path) => (
                path.parent().map(Path::to_owned),
                path.file_name()
                    .map(|name| name.to_string_lossy().into_owned()),
            ),
            None => (None, None),
        };
        let directory = directory
            .or_else(std::env::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let name =
            name.unwrap_or_else(|| format!("{}.{}", self.session.document().name, dsg::EXTENSION));
        let chosen = cx.prompt_for_new_path(&directory, Some(&name));
        cx.spawn(async move |this, cx| {
            let result = chosen.await;
            this.update(cx, |this, cx| {
                this.status = match result {
                    Ok(Ok(Some(path))) => {
                        let path = with_extension(path);
                        match this.session.save_as(&path) {
                            Ok(()) => {
                                this.clear_recovery_after_save();
                                this.remember_document(&path);
                                Some(strings::saved(Some(&path)).into())
                            }
                            Err(error) => Some(strings::save_failed(&error).into()),
                        }
                    }
                    Ok(Ok(None)) | Err(_) => return,
                    Ok(Err(error)) => Some(strings::dialog_failed(&error).into()),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn open_dialog(&mut self, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let result = chosen.await;
            this.update(cx, |this, cx| match result {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.first() {
                        this.open_path(path, cx);
                    }
                }
                Ok(Ok(None)) | Err(_) => {}
                Ok(Err(error)) => {
                    this.status = Some(strings::dialog_failed(&error).into());
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Choose PNG or JPEG files and insert them centered in the view.
    pub(crate) fn insert_image_dialog(&mut self, cx: &mut Context<Self>) {
        if self.screen != Screen::Design {
            return;
        }
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(strings::INSERT_IMAGE_CONFIRM.into()),
        });
        cx.spawn(async move |this, cx| {
            let result = chosen.await;
            this.update(cx, |this, cx| match result {
                Ok(Ok(Some(paths))) => this.insert_images(paths, None, cx),
                Ok(Ok(None)) | Err(_) => {}
                Ok(Err(error)) => {
                    this.status = Some(strings::dialog_failed(&error).into());
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Insert image files as one transaction, centered on `at` (page
    /// coordinates) or on the visible canvas. Other files are skipped.
    pub(crate) fn insert_images(
        &mut self,
        paths: Vec<PathBuf>,
        at: Option<(f64, f64)>,
        cx: &mut Context<Self>,
    ) {
        use crate::image_insert;
        if self.screen != Screen::Design {
            return;
        }
        let mut status = None;
        let mut images = Vec::new();
        for path in &paths {
            if !image_insert::is_image_path(path) {
                status = Some(strings::NOT_AN_IMAGE.to_owned());
                continue;
            }
            match designer_engine::images::import_image_file(path) {
                Ok(image) => images.push((image_insert::layer_name(path), image)),
                Err(error) => status = Some(strings::image_failed(path, &error)),
            }
        }
        let viewport = self.canvas.borrow().visible_page_rect();
        if let (false, Some(page)) = (images.is_empty(), self.current_page().cloned()) {
            let viewport = viewport.unwrap_or(Rect::new(0.0, 0.0, 1000.0, 800.0));
            let center = at.unwrap_or((
                viewport.x + viewport.width / 2.0,
                viewport.y + viewport.height / 2.0,
            ));
            let first_id = self.session.document().next_node_id;
            let ops = image_insert::insert_operations(
                &page,
                self.page,
                self.selection,
                &images,
                viewport,
                center,
            );
            match self.session.apply(&ops) {
                Ok(_) => {
                    self.discard_paths();
                    self.tool = Tool::Move;
                    self.selection = Some(NodeId(first_id + images.len() as u64 - 1));
                }
                Err(error) => status = Some(strings::change_failed(&error)),
            }
        }
        self.status = status.map(Into::into);
        self.redraw(cx);
    }

    fn open_import(&mut self, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let result = chosen.await;
            match result {
                Ok(Ok(Some(paths))) => {
                    let Some(path) = paths.first().cloned() else {
                        return;
                    };
                    this.update(cx, |this, cx| {
                        this.status = Some(strings::IMPORT_LOADING.into());
                        this.import_preview = None;
                        this.import_report = None;
                        cx.notify();
                    })
                    .ok();
                    let imported = cx
                        .background_spawn(async move { import::import_figma_file(&path) })
                        .await;
                    this.update(cx, |this, cx| match imported {
                        Ok(imported) => {
                            this.status = Some(
                                strings::import_summary(
                                    imported.report.imported_nodes,
                                    import_warning_count(&imported.report),
                                )
                                .into(),
                            );
                            this.import_report = None;
                            this.import_preview = Some(imported);
                            this.screen = Screen::Import;
                            this.redraw(cx);
                        }
                        Err(error) => {
                            this.status = Some(strings::import_failed(&error).into());
                            cx.notify();
                        }
                    })
                    .ok();
                }
                Ok(Ok(None)) | Err(_) => {}
                Ok(Err(error)) => {
                    this.update(cx, |this, cx| {
                        this.status = Some(strings::dialog_failed(&error).into());
                        cx.notify();
                    })
                    .ok();
                }
            }
        })
        .detach();
    }

    fn open_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        match self.session.reopen(path) {
            Ok(session) => {
                self.status = None;
                self.replace_session(session, cx);
                self.remember_document(path);
            }
            // The current document stays open and untouched.
            Err(error) => {
                self.status = Some(strings::open_failed(path, &error).into());
                cx.notify();
            }
        }
    }

    fn perform(&mut self, pending: Pending, window: &mut Window, cx: &mut Context<Self>) {
        match pending {
            Pending::New => {
                self.status = None;
                self.replace_session(Session::new(Document::empty(strings::UNTITLED)), cx);
            }
            Pending::Sample => {
                self.status = None;
                self.replace_session(Session::new(sample_document()), cx);
            }
            Pending::Open => self.open_dialog(cx),
            Pending::Import => {
                if let Some(imported) = self.pending_import.take() {
                    let imported_count = imported.report.imported_nodes;
                    let warning_count = import_warning_count(&imported.report);
                    self.import_report = Some(imported.report);
                    self.import_preview = None;
                    self.replace_session(Session::new(imported.document), cx);
                    self.status =
                        Some(strings::import_applied(imported_count, warning_count).into());
                }
            }
            Pending::Close => {
                if self.autosave_in_flight {
                    self.request_recovery_clear();
                    self.close_after_autosave = true;
                    return;
                }
                self.request_recovery_clear();
                self.save_preferences(window);
                self.close_approved = true;
                window.remove_window();
            }
        }
    }

    /// Run `pending`, asking first if it would lose unsaved changes.
    fn guarded(&mut self, pending: Pending, window: &mut Window, cx: &mut Context<Self>) {
        if !self.session.is_dirty() {
            return self.perform(pending, window, cx);
        }
        self.prompt_pending = true;
        let answer = window.prompt(
            PromptLevel::Warning,
            strings::UNSAVED_TITLE,
            Some(strings::UNSAVED_DETAIL),
            &[strings::DISCARD, strings::KEEP_EDITING],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let answer = answer.await;
            this.update(cx, |this, _| this.prompt_pending = false).ok();
            if answer == Ok(0) {
                this.update_in(cx, |this, window, cx| this.perform(pending, window, cx))
                    .ok();
            } else if pending == Pending::Import {
                this.update(cx, |this, _| {
                    this.import_preview = this.pending_import.take();
                })
                .ok();
            }
        })
        .detach();
    }

    /// Whether the window may close now. With unsaved changes the user is
    /// asked, and the window closes later if they agree.
    pub fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.close_approved {
            self.close_approved = false;
            return true;
        }
        if !self.session.is_dirty() {
            if self.autosave_in_flight {
                self.request_recovery_clear();
                self.close_after_autosave = true;
                return false;
            }
            self.request_recovery_clear();
            self.save_preferences(window);
            return true;
        }
        cx.defer_in(window, |this, window, cx| {
            this.guarded(Pending::Close, window, cx);
        });
        false
    }

    fn new_document(&mut self, _: &NewDocument, window: &mut Window, cx: &mut Context<Self>) {
        self.guarded(Pending::New, window, cx);
    }

    fn open(&mut self, _: &Open, window: &mut Window, cx: &mut Context<Self>) {
        self.guarded(Pending::Open, window, cx);
    }

    fn zoom_canvas(&mut self, factor: f64, cx: &mut Context<Self>) {
        if self.canvas.borrow_mut().zoom_by(factor, None) {
            cx.notify();
        }
    }

    fn zoom_in(&mut self, _: &ZoomIn, _: &mut Window, cx: &mut Context<Self>) {
        self.zoom_canvas(ZOOM_STEP, cx);
    }

    fn zoom_out(&mut self, _: &ZoomOut, _: &mut Window, cx: &mut Context<Self>) {
        self.zoom_canvas(1.0 / ZOOM_STEP, cx);
    }

    fn zoom_fit(&mut self, _: &ZoomFit, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(page) = self.current_page().cloned() {
            self.canvas.borrow_mut().fit(&page);
        }
        cx.notify();
    }

    fn zoom_reset(&mut self, _: &ZoomReset, _: &mut Window, cx: &mut Context<Self>) {
        if self.canvas.borrow_mut().zoom_to(1.0, None) {
            cx.notify();
        }
    }

    /// Ctrl+wheel zooms about the pointer; the wheel alone pans, sideways
    /// with Shift.
    fn canvas_scroll(&mut self, event: &ScrollWheelEvent, _: &mut Window, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(px(WHEEL_LINE));
        let (mut dx, mut dy) = (f32::from(delta.x), f32::from(delta.y));
        let position = (f32::from(event.position.x), f32::from(event.position.y));
        let changed = if event.modifiers.control {
            let factor = (f64::from(dy) * WHEEL_ZOOM_RATE).exp();
            self.canvas.borrow_mut().zoom_by(factor, Some(position))
        } else {
            if event.modifiers.shift && dx == 0.0 {
                (dx, dy) = (dy, 0.0);
            }
            self.canvas.borrow_mut().pan(dx, dy)
        };
        if changed {
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn pan_start(&mut self, event: &MouseDownEvent, window: &mut Window, _: &mut Context<Self>) {
        window.focus(&self.focus);
        self.pan = Some((f32::from(event.position.x), f32::from(event.position.y)));
    }

    fn pan_end(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.pan = None;
    }

    /// Continue a pan drag. Returns whether the event belonged to one.
    fn pan_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        let Some(last) = self.pan else {
            return false;
        };
        if event.pressed_button.is_none() {
            // The button was released outside the window.
            self.pan = None;
            return false;
        }
        let now = (f32::from(event.position.x), f32::from(event.position.y));
        self.pan = Some(now);
        if self.canvas.borrow_mut().pan(now.0 - last.0, now.1 - last.1) {
            cx.notify();
        }
        true
    }

    /// Space held down turns a left drag on the canvas into a pan.
    fn track_space(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing_text() {
            return;
        }
        if self.focus.is_focused(window) && event.keystroke.key == "enter" {
            let text = self.selection.filter(|id| {
                self.current_page()
                    .and_then(|p| p.node(*id))
                    .is_some_and(|n| matches!(n.kind, NodeKind::Text { .. }))
            });
            if let Some(id) = text
                && self.screen == Screen::Design
                && !self.animation.preview
                && self.edit_text_node(id, window, cx)
            {
                return;
            }
            self.path_enter(cx);
            return;
        }
        self.space_held = event.keystroke.key == "space" && !event.keystroke.modifiers.modified();
    }

    fn release_space(&mut self, event: &KeyUpEvent, _: &mut Window, _: &mut Context<Self>) {
        if event.keystroke.key == "space" {
            self.space_held = false;
        }
    }

    fn pointer(&self, position: Point<Pixels>) -> Option<(f64, f64)> {
        self.canvas
            .borrow()
            .page_point(f32::from(position.x), f32::from(position.y))
    }

    fn pointer_operations(&self, point: (f64, f64), finished: bool) -> Option<Vec<Operation>> {
        if let Some(Drag::Move { node, .. }) = self.drag
            && !self.current_page().is_some_and(|p| {
                crate::inspector::editable(&p.nodes, node)
                    && !p.node(node).is_some_and(crate::inspector::is_copy)
            })
        {
            // Locked layers and layers inside an instance stay put.
            return None;
        }
        drag_operations(
            self.drag?,
            point,
            finished,
            self.tool,
            self.page,
            self.session.document().next_node_id,
        )
    }

    fn reset_prototype_preview(&mut self) {
        if let Some(page) = self.session.document().page(self.page) {
            self.prototype_preview = PrototypePreview::new(page);
        }
    }

    fn preview_page_at(&self, now: Instant) -> Option<Page> {
        let page = self.session.document().page(self.page)?;
        self.prototype_preview.page_at(page, now)
    }

    fn preview_hit(&self, position: Point<Pixels>) -> Option<NodeId> {
        let point = self.pointer(position)?;
        let page = self.preview_page_at(Instant::now())?;
        hit_test(&page, point.0, point.1)
    }

    fn create_prototype_state(&mut self, trigger: PrototypeTrigger, cx: &mut Context<Self>) {
        let Some(node_id) = self.selection else {
            self.status = Some(strings::PREVIEW_SELECT_NODE.into());
            cx.notify();
            return;
        };
        let Some(page) = self.session.document().page(self.page).cloned() else {
            return;
        };
        let Some(node) = page.node(node_id) else {
            self.selection = None;
            self.status = Some(strings::PREVIEW_SELECT_NODE.into());
            cx.notify();
            return;
        };
        if page.prototype.states.len() >= MAX_PROTOTYPE_STATES {
            self.status = Some(strings::PROTOTYPE_STATE_LIMIT.into());
            cx.notify();
            return;
        }
        let Some(id) = page
            .prototype
            .states
            .iter()
            .map(|state| state.id.0)
            .max()
            .unwrap_or(INITIAL_STATE.0)
            .checked_add(1)
        else {
            self.status = Some(strings::PROTOTYPE_STATE_LIMIT.into());
            cx.notify();
            return;
        };
        if page
            .prototype
            .transition(node_id, INITIAL_STATE, trigger)
            .is_some()
        {
            self.status = Some(strings::PROTOTYPE_TRIGGER_EXISTS.into());
            cx.notify();
            return;
        }
        let state = PrototypeStateId(id);
        let fill = node.fill.map(|mut color| {
            let shift: i16 = if trigger == PrototypeTrigger::Hover {
                36
            } else {
                -36
            };
            color.r = (i16::from(color.r) + shift).clamp(0, 255) as u8;
            color.g = (i16::from(color.g) + shift).clamp(0, 255) as u8;
            color.b = (i16::from(color.b) + shift).clamp(0, 255) as u8;
            FillOverride::Set(color)
        });
        let opacity = node
            .fill
            .is_none()
            .then_some((node.opacity * 0.72).max(0.12));
        let mut prototype = page.prototype.clone();
        let name = match trigger {
            PrototypeTrigger::Hover => format!("Al pasar {id}"),
            PrototypeTrigger::HoverLeave | PrototypeTrigger::Click => format!("Al pulsar {id}"),
        };
        prototype.states.push(PrototypeState {
            id: state,
            name,
            overrides: vec![NodeOverride {
                node: node_id,
                bounds: None,
                fill,
                opacity,
                visible: None,
            }],
        });
        let transition = PrototypeTransition {
            node: node_id,
            from: INITIAL_STATE,
            trigger,
            to: state,
            duration_ms: DEFAULT_PROTOTYPE_DURATION_MS,
            easing: Easing::EaseOut,
        };
        prototype.transitions.push(transition);
        if trigger == PrototypeTrigger::Hover {
            prototype.transitions.push(PrototypeTransition {
                node: node_id,
                from: state,
                trigger: PrototypeTrigger::HoverLeave,
                to: INITIAL_STATE,
                duration_ms: DEFAULT_PROTOTYPE_DURATION_MS,
                easing: Easing::EaseOut,
            });
        } else {
            prototype.transitions.push(PrototypeTransition {
                node: node_id,
                from: state,
                trigger: PrototypeTrigger::Click,
                to: INITIAL_STATE,
                duration_ms: DEFAULT_PROTOTYPE_DURATION_MS,
                easing: Easing::EaseOut,
            });
        }
        match self.session.apply(&[Operation::SetPrototype {
            page: self.page,
            prototype,
        }]) {
            Ok(_) => {
                self.status = Some(strings::PROTOTYPE_STATE_CREATED.into());
                self.reset_prototype_preview();
                self.redraw(cx);
            }
            Err(error) => {
                self.status = Some(strings::change_failed(&error).into());
                cx.notify();
            }
        }
    }

    fn remove_prototype_state(&mut self, state: PrototypeStateId, cx: &mut Context<Self>) {
        if state == INITIAL_STATE {
            return;
        }
        let Some(page) = self.session.document().page(self.page).cloned() else {
            return;
        };
        let mut prototype = page.prototype.clone();
        if !prototype.states.iter().any(|entry| entry.id == state) {
            return;
        }
        prototype.states.retain(|entry| entry.id != state);
        prototype
            .transitions
            .retain(|transition| transition.from != state && transition.to != state);
        match self.session.apply(&[Operation::SetPrototype {
            page: self.page,
            prototype,
        }]) {
            Ok(_) => {
                self.status = Some(strings::PROTOTYPE_STATE_REMOVED.into());
                self.reset_prototype_preview();
                self.redraw(cx);
            }
            Err(error) => {
                self.status = Some(strings::change_failed(&error).into());
                cx.notify();
            }
        }
    }

    fn canvas_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Keyboard shortcuts act on the canvas after a click on it. Without
        // this the canvas would then take the focus for typing.
        window.focus(&self.focus);
        window.prevent_default();
        if self.space_held {
            self.pan = Some((f32::from(event.position.x), f32::from(event.position.y)));
            return;
        }
        if self.screen == Screen::Preview {
            let hit = self.preview_hit(event.position);
            if let Some(page) = self.session.document().page(self.page) {
                self.prototype_preview.pointer_down(page, hit);
            }
            return;
        }
        if self.animation.preview {
            self.animation.pause();
            // Shape keys at the playhead stay editable on the canvas.
            let point = self.pointer(event.position);
            if let Some(point) = point
                && self.path_edit_allowed_in_preview(point, event.click_count)
                && self.path_down(point, event.click_count, cx)
            {
                return;
            }
            self.status = Some(strings::ANIMATION_EDIT_HINT.into());
            cx.notify();
            return;
        }
        let Some(point) = self.pointer(event.position) else {
            return;
        };
        if self.text_mouse_down(point, event.modifiers.shift, window, cx) {
            return;
        }
        self.status = None;
        self.preview = None;
        if self.path_down(point, event.click_count, cx) {
            return;
        }
        if self.tool == Tool::Move && event.click_count >= 2 {
            let text = self.session.document().page(self.page).and_then(|page| {
                let node = page.node(hit_test(page, point.0, point.1)?)?;
                matches!(node.kind, NodeKind::Text { .. }).then_some(node.id)
            });
            if let Some(id) = text
                && self.edit_text_node(id, window, cx)
            {
                return;
            }
        }
        self.drag = match self.tool {
            Tool::Move => {
                let page = self.session.document().page(self.page);
                let hit = page.and_then(|page| {
                    let node = page.node(hit_test(page, point.0, point.1)?)?;
                    Some((node.id, node.bounds))
                });
                self.selection = hit.map(|(node, _)| node);
                hit.map(|(node, original)| Drag::Move {
                    node,
                    start: point,
                    original,
                })
            }
            Tool::Frame | Tool::Rectangle | Tool::Ellipse => Some(Drag::Create { start: point }),
            Tool::Text => {
                self.text_press = Some(point);
                None
            }
            Tool::Pen => None,
        };
        self.redraw(cx);
    }

    fn canvas_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pan_move(event, cx) {
            return;
        }
        if self.screen == Screen::Preview {
            let page = self.session.document().page(self.page).cloned();
            if let Some(page) = page
                && self.prototype_preview.pointer_moved(
                    &page,
                    self.preview_hit(event.position),
                    Instant::now(),
                )
            {
                self.redraw(cx);
            }
            return;
        }
        if let Some(point) = self.pointer(event.position)
            && self.path_motion(point, cx)
        {
            return;
        }
        if self.drag.is_none() || !event.dragging() {
            return;
        }
        let Some(point) = self.pointer(event.position) else {
            return;
        };
        // An invalid preview is simply not shown; the commit reports it.
        self.preview = self
            .pointer_operations(point, false)
            .and_then(|operations| self.session.document().transact(&operations).ok())
            .map(|(document, _)| document);
        self.redraw(cx);
    }

    fn canvas_mouse_up(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pan.take().is_some() {
            return;
        }
        if let Some(start) = self.text_press.take() {
            let end = self.pointer(event.position).unwrap_or(start);
            let (point, width) = text_view::text_placement(start, end);
            let parent = self
                .session
                .document()
                .page(self.page)
                .and_then(|page| text_view::frame_at(page, point));
            let edit = crate::text_edit::TextEdit::new_text(point, width, parent);
            self.start_text_edit(edit, window, cx);
            return;
        }
        if self.screen == Screen::Preview {
            let page = self.session.document().page(self.page).cloned();
            if let Some(page) = page
                && self.prototype_preview.pointer_up(
                    &page,
                    self.preview_hit(event.position),
                    Instant::now(),
                )
            {
                self.redraw(cx);
            }
            return;
        }
        if let Some(point) = self.pointer(event.position) {
            self.path_motion(point, cx);
        }
        if self.path_up(cx) {
            return;
        }
        let Some(drag) = self.drag else {
            return;
        };
        let operations = self
            .pointer(event.position)
            .and_then(|point| self.pointer_operations(point, true));
        self.drag = None;
        self.preview = None;
        if let Some(operations) = operations {
            match self.session.apply(&operations) {
                Ok(affected) => {
                    if matches!(drag, Drag::Create { .. }) {
                        self.selection = affected.first().copied();
                        self.tool = Tool::Move;
                    }
                }
                Err(error) => self.status = Some(strings::change_failed(&error).into()),
            }
        }
        self.redraw(cx);
    }

    fn select_screen(&mut self, screen: Screen, cx: &mut Context<Self>) {
        self.finish_text_edit(None, cx);
        self.discard_paths();
        self.a11y_focus = A11yNodeId(
            A11Y_NAV_BASE + Screen::ALL.iter().position(|s| *s == screen).unwrap_or(0) as u64,
        );
        if screen == Screen::Preview {
            self.reset_prototype_preview();
        }
        self.drag = None;
        self.preview = None;
        self.screen = screen;
        self.redraw(cx);
    }
    fn select_tool(&mut self, tool: Tool, cx: &mut Context<Self>) {
        self.finish_text_edit(None, cx);
        self.discard_paths();
        self.a11y_focus = A11yNodeId(
            A11Y_TOOL_BASE + Tool::ALL.iter().position(|t| *t == tool).unwrap_or(0) as u64,
        );
        self.tool = tool;
        self.drag = None;
        self.preview = None;
        self.redraw(cx);
    }
    fn select_layer(&mut self, id: NodeId, cx: &mut Context<Self>) {
        self.a11y_focus = A11yNodeId(A11Y_LAYER_BASE.saturating_add(id.0));
        self.selection = Some(id);
        self.redraw(cx);
    }
    fn select_panel(&mut self, panel: NarrowPanel, cx: &mut Context<Self>) {
        self.a11y_focus = A11yNodeId(
            A11Y_PANEL_BASE
                + NarrowPanel::ALL
                    .iter()
                    .position(|p| *p == panel)
                    .unwrap_or(0) as u64,
        );
        self.narrow_panel = panel;
        cx.notify();
    }
    fn save_preferences(&mut self, window: &mut Window) {
        let data_dir = designer_engine::identity::data_dir();
        let mut preferences =
            designer_engine::preferences::Preferences::load(&data_dir).preferences;
        preferences.theme = if self.dark {
            designer_engine::preferences::Theme::Dark
        } else {
            designer_engine::preferences::Theme::Light
        };
        preferences.timeline_open = self.timeline_open;
        preferences.components_open = self.components_open;
        preferences.panels = self.panel_sizes;
        let viewport = window.window_bounds().get_bounds().size;
        preferences.window_size = Some(designer_engine::preferences::WindowSize {
            width: f32::from(viewport.width),
            height: f32::from(viewport.height),
        });
        if let Err(error) = preferences.save(&data_dir) {
            self.status = Some(strings::preferences_save_failed(&error).into());
        }
    }

    fn remember_document(&mut self, path: &Path) {
        let data_dir = designer_engine::identity::data_dir();
        let mut preferences =
            designer_engine::preferences::Preferences::load(&data_dir).preferences;
        preferences.remember(path);
        self.recent_documents.clone_from(&preferences.recent);
        self.recent_selection = Some(0);
        if let Err(error) = preferences.save(&data_dir) {
            self.status = Some(strings::preferences_save_failed(&error).into());
        }
    }

    fn clear_recovery_after_save(&mut self) {
        self.request_recovery_clear();
    }

    fn request_recovery_clear(&mut self) {
        if self.autosave_in_flight {
            self.recovery_clear_pending = true;
            return;
        }
        if let Err(error) = self.recovery.clear() {
            self.status = Some(strings::recovery_failed(&error).into());
        } else {
            self.autosave_clock.reset();
        }
    }

    fn autosave_recovery(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.session.is_dirty() {
            if self.autosave_in_flight {
                self.recovery_clear_pending = true;
                return;
            }
            if self.recovery.has_snapshot() {
                match self.recovery.clear() {
                    Ok(()) => self.autosave_clock.reset(),
                    Err(error) => {
                        self.status = Some(strings::recovery_failed(&error).into());
                    }
                }
            }
            return;
        }
        let now = Instant::now();
        let revision = self.session.revision();
        if self.autosave_in_flight
            || !self
                .autosave_clock
                .due(self.session.is_dirty(), revision, now)
        {
            return;
        }
        let target = match self.recovery.prepare() {
            Ok(target) => target,
            Err(error) => {
                self.autosave_clock.record(None, now);
                self.status = Some(strings::recovery_save_failed(&error).into());
                cx.notify();
                return;
            }
        };
        let document = self.session.document().clone();
        let original = self.session.path().map(Path::to_owned);
        self.autosave_in_flight = true;
        self.autosave_clock.record(Some(revision), now);
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move { target.write(&document, original.as_deref()) })
                .await;
            this.update_in(cx, |this, window, cx| {
                this.autosave_in_flight = false;
                if this.recovery_clear_pending {
                    this.recovery_clear_pending = false;
                    if let Err(error) = this.recovery.clear() {
                        this.status = Some(strings::recovery_failed(&error).into());
                    } else {
                        this.autosave_clock.reset();
                    }
                } else {
                    match result {
                        Ok(()) if !this.session.is_dirty() => {
                            if let Err(error) = this.recovery.clear() {
                                this.status = Some(strings::recovery_failed(&error).into());
                            } else {
                                this.autosave_clock.reset();
                            }
                        }
                        Ok(()) => {}
                        Err(error) => {
                            this.autosave_clock.record(None, Instant::now());
                            this.status = Some(strings::recovery_save_failed(&error).into());
                        }
                    }
                }
                if this.close_after_autosave {
                    this.close_after_autosave = false;
                    this.save_preferences(window);
                    this.close_approved = true;
                    window.remove_window();
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn offer_next_recovery(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(orphan) = self.recovery_queue.pop_front() else {
            return;
        };
        let answer = if let Err(error) = &orphan.document {
            window.prompt(
                PromptLevel::Warning,
                strings::RECOVERY_TITLE,
                Some(&strings::recovery_invalid(error)),
                &[strings::RECOVERY_DISCARD, strings::RECOVERY_KEEP],
                cx,
            )
        } else {
            let document_name = orphan.info.as_ref().ok().map_or_else(
                || {
                    orphan
                        .document
                        .as_ref()
                        .expect("checked valid document")
                        .name
                        .clone()
                },
                |info| info.document_name.clone(),
            );
            let original_path = orphan
                .info
                .as_ref()
                .ok()
                .and_then(|info| info.original_path.as_deref());
            window.prompt(
                PromptLevel::Warning,
                strings::RECOVERY_TITLE,
                Some(&strings::recovery_detail(&document_name, original_path)),
                &[
                    strings::RECOVER,
                    strings::RECOVERY_DISCARD,
                    strings::RECOVERY_KEEP,
                ],
                cx,
            )
        };
        cx.spawn_in(window, async move |this, cx| {
            let answer = answer.await.ok();
            this.update_in(cx, |this, window, cx| {
                this.resolve_recovery_prompt(orphan, answer, window, cx);
            })
            .ok();
        })
        .detach();
    }

    fn resolve_recovery_prompt(
        &mut self,
        orphan: Orphan,
        answer: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let invalid = orphan.document.is_err();
        let mut opened_recovery = false;
        match (invalid, answer) {
            (false, Some(0)) => {
                let info = orphan.info.ok();
                let original = info.and_then(|info| info.original_path);
                match orphan.document {
                    Ok(document) => {
                        let session = Session::recovered(document, original.as_deref());
                        opened_recovery = true;
                        self.replace_session(session, cx);
                        let result = self
                            .recovery
                            .prepare()
                            .map_err(designer_engine::DsgError::from)
                            .and_then(|target| {
                                target.write(self.session.document(), self.session.path())
                            });
                        match result {
                            Ok(()) => {
                                self.autosave_clock
                                    .record(Some(self.session.revision()), Instant::now());
                                if let Err(error) = self.recovery.discard(&orphan.id) {
                                    self.status = Some(strings::recovery_failed(&error).into());
                                }
                            }
                            Err(error) => {
                                self.status = Some(strings::recovery_save_failed(&error).into());
                            }
                        }
                    }
                    Err(error) => self.status = Some(strings::recovery_failed(&error).into()),
                }
            }
            (false, Some(1)) | (true, Some(0)) => {
                if let Err(error) = self.recovery.discard(&orphan.id) {
                    self.status = Some(strings::recovery_failed(&error).into());
                }
            }
            _ => {}
        }
        if !opened_recovery {
            self.offer_next_recovery(window, cx);
        }
    }

    fn set_theme(&mut self, dark: bool, cx: &mut Context<Self>) {
        self.a11y_focus = A11yNodeId(A11Y_THEME);
        self.dark = dark;
        cx.notify();
    }
    fn apply_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.a11y_focus = A11yNodeId(A11Y_IMPORT_APPLY);
        if let Some(imported) = self.import_preview.take() {
            self.import_report = Some(imported.report.clone());
            self.pending_import = Some(imported);
            self.guarded(Pending::Import, window, cx);
        }
    }
    fn select_prototype_state(&mut self, id: PrototypeStateId, cx: &mut Context<Self>) {
        self.a11y_focus = A11yNodeId(A11Y_STATE_BASE.saturating_add(id.0));
        if let Some(page) = self.session.document().page(self.page)
            && page.prototype.state(id).is_some()
        {
            self.prototype_preview.select_state(page, id);
            self.redraw(cx);
        }
    }
    fn play_animation(&mut self, cx: &mut Context<Self>) {
        self.a11y_focus = A11yNodeId(A11Y_PLAY);
        if let Some(page) = self.current_page() {
            let duration = page.animation.duration_ms;
            self.drag = None;
            self.preview = None;
            self.animation.toggle_play(Instant::now(), duration);
            self.redraw(cx);
        }
    }
    fn item_handle(&self, item: FocusItem, cx: &mut Context<Self>) -> FocusHandle {
        self.item_focus
            .borrow_mut()
            .entry(item)
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone()
    }

    fn move_focus(
        &mut self,
        items: &[FocusItem],
        movement: ListMove,
        wrap: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = items
            .iter()
            .position(|item| {
                self.item_focus
                    .borrow()
                    .get(item)
                    .is_some_and(|handle| handle.contains_focused(window, cx))
            })
            // A layer row scrolled out of the virtualized list is not built,
            // so it cannot hold focus: continue from the selected layer.
            .or_else(|| {
                let id = self.selection?;
                items.iter().position(|item| *item == FocusItem::Layer(id))
            });
        let next = if wrap {
            let ListMove::Delta(delta) = movement else {
                return;
            };
            next_tab_index(current, items.len(), delta)
        } else {
            next_list_index(current, items.len(), movement)
        };
        let Some(index) = next else { return };
        let item = items[index];
        match item {
            FocusItem::Layer(id) => {
                self.select_layer(id, cx);
                self.layers_scroll
                    .scroll_to_item(index, gpui::ScrollStrategy::Center);
            }
            FocusItem::Recent(_) => {}
            FocusItem::State(id) => self.select_prototype_state(id, cx),
            FocusItem::Sequence(sequence) => self.select_sequence(sequence, cx),
            FocusItem::Keyframe(time) => self.seek_animation(time, cx),
            FocusItem::Section(index) => self.select_screen(Screen::ALL[index], cx),
            FocusItem::Panel(index) => self.select_panel(NarrowPanel::ALL[index], cx),
        }
        window.focus(&self.item_handle(item, cx));
        cx.notify();
    }

    fn select_sequence(&mut self, sequence: Option<SequenceId>, cx: &mut Context<Self>) {
        self.animation.active_sequence = sequence;
        if let Some(id) = sequence {
            let offset = self
                .current_page()
                .and_then(|page| page.animation.sequence_timing(id))
                .map_or(0, |(offset, _, _)| offset);
            self.seek_animation(offset, cx);
        } else {
            self.animation.pause();
            self.redraw(cx);
        }
    }

    fn vertical_list(&self, items: Vec<FocusItem>, cx: &mut Context<Self>) -> Div {
        let items = Rc::new(items);
        let up = items.clone();
        let down = items.clone();
        let home = items.clone();
        div()
            .key_context("VerticalList")
            .on_action(cx.listener(move |this, _: &MoveSelectionUp, window, cx| {
                this.move_focus(&up, ListMove::Delta(-1), false, window, cx)
            }))
            .on_action(cx.listener(move |this, _: &MoveSelectionDown, window, cx| {
                this.move_focus(&down, ListMove::Delta(1), false, window, cx)
            }))
            .on_action(cx.listener(move |this, _: &MoveSelectionHome, window, cx| {
                this.move_focus(&home, ListMove::First, false, window, cx)
            }))
            .on_action(cx.listener(move |this, _: &MoveSelectionEnd, window, cx| {
                this.move_focus(&items, ListMove::Last, false, window, cx)
            }))
    }

    fn tab_list(&self, items: Vec<FocusItem>, cx: &mut Context<Self>) -> Div {
        let left = items.clone();
        div()
            .key_context("TabList")
            .on_action(cx.listener(move |this, _: &MoveTabLeft, window, cx| {
                this.move_focus(&left, ListMove::Delta(-1), true, window, cx)
            }))
            .on_action(cx.listener(move |this, _: &MoveTabRight, window, cx| {
                this.move_focus(&items, ListMove::Delta(1), true, window, cx)
            }))
    }

    fn toggle_timeline(&mut self, _: &ToggleTimeline, window: &mut Window, cx: &mut Context<Self>) {
        self.a11y_focus = A11yNodeId(A11Y_TIMELINE);
        self.timeline_open = !self.timeline_open;
        if !self.timeline_open {
            self.animation.pause();
            self.animation.preview = false;
            // Focus may sit on a timeline control that is about to vanish,
            // which would leave no key context for the shortcuts.
            window.focus(&self.focus);
        }
        self.save_preferences(window);
        self.redraw(cx);
    }

    fn toggle_theme(&mut self, _: &ToggleTheme, window: &mut Window, cx: &mut Context<Self>) {
        self.set_theme(!self.dark, cx);
        self.save_preferences(window);
    }

    fn focus_next(&mut self, _: &FocusNext, window: &mut Window, _: &mut Context<Self>) {
        window.focus_next();
    }

    fn focus_previous(&mut self, _: &FocusPrevious, window: &mut Window, _: &mut Context<Self>) {
        window.focus_prev();
    }
}

/// A keyboard-reachable control with hover, active and focus styles.
fn control(id: impl Into<ElementId>, palette: &Palette, active: bool) -> Stateful<Div> {
    let (hover, selected, selected_text) = (palette.hover, palette.selected, palette.selected_text);
    div()
        .id(id)
        .tab_index(0)
        .flex()
        .flex_none()
        .items_center()
        .min_h(px(metrics::ROW_HEIGHT))
        .px(px(metrics::SPACE_S))
        .rounded(px(metrics::RADIUS))
        .border_1()
        .border_color(transparent_black())
        .cursor_pointer()
        .focus(|style| style.border_color(rgb(palette.focus_ring)))
        .when(active, |this| {
            this.bg(rgb(selected)).text_color(rgb(selected_text))
        })
        .when(!active, |this| this.hover(|style| style.bg(rgb(hover))))
}

fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    palette: &Palette,
    active: bool,
) -> Stateful<Div> {
    control(id, palette, active).child(label.into())
}

/// A row of a list (a page or a layer). The selected row takes a quiet tint
/// of the accent, which stays for the active tool and commands.
fn list_row(id: impl Into<ElementId>, palette: &Palette, selected: bool) -> Stateful<Div> {
    // `control` already gives the unselected row its hover; the selected one
    // trades the accent for the tint.
    let (soft, text) = (palette.selected_soft, palette.text);
    control(id, palette, selected).when(selected, |this| this.bg(rgb(soft)).text_color(rgb(text)))
}

/// A navigation tab: the active one is raised out of the bar, the others
/// recede.
fn tab(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    palette: &Palette,
    active: bool,
) -> Stateful<Div> {
    control(id, palette, active)
        .child(label.into())
        .when(active, |this| {
            this.bg(rgb(palette.raised))
                .text_color(rgb(palette.text))
                .shadow(vec![raised_shadow(palette, 0.5)])
        })
        .when(!active, |this| this.text_color(rgb(palette.text_muted)))
}

/// The shadow under a raised surface; `weight` scales its reach.
fn raised_shadow(palette: &Palette, weight: f32) -> gpui::BoxShadow {
    gpui::BoxShadow {
        color: gpui::rgba(palette.shadow).into(),
        offset: gpui::point(px(0.0), px(metrics::SHADOW_OFFSET * weight)),
        blur_radius: px(metrics::SHADOW_BLUR * weight),
        spread_radius: px(0.0),
    }
}

/// Name of a control, shown while the pointer rests on it.
struct Tooltip {
    text: SharedString,
    palette: Palette,
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(metrics::SPACE_S))
            .py(px(metrics::SPACE_XS))
            .rounded(px(metrics::RADIUS))
            .border_1()
            .border_color(rgb(self.palette.border))
            .bg(rgb(self.palette.raised))
            .shadow(vec![raised_shadow(&self.palette, 1.0)])
            .text_color(rgb(self.palette.text))
            .text_size(px(metrics::TEXT_S))
            .child(self.text.clone())
    }
}

/// Builds the tooltip that names a control.
fn tooltip(
    label: impl Into<SharedString>,
    palette: &Palette,
) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView + 'static {
    let (text, palette) = (label.into(), *palette);
    move |_, cx| {
        cx.new(|_| Tooltip {
            text: text.clone(),
            palette,
        })
        .into()
    }
}

/// The mark before a layer's name that tells a main component (or a set)
/// from its instances, which share its name.
fn layer_role_icon(node: &Node) -> Option<Icon> {
    match node.component {
        Some(designer_core::ComponentRole::Main { .. } | designer_core::ComponentRole::Set) => {
            Some(Icon::Component)
        }
        Some(designer_core::ComponentRole::Instance { .. }) => Some(Icon::Instance),
        _ => None,
    }
}

/// An icon tinted with an interface color.
fn icon_image(icon: Icon, color: u32) -> gpui::Svg {
    svg()
        .path(icon.path())
        .flex_none()
        .size(px(metrics::ICON))
        .text_color(rgb(color))
}

/// A square button that shows an icon; its name appears as a tooltip.
fn icon_button(
    id: impl Into<ElementId>,
    icon: Icon,
    label: impl Into<SharedString>,
    palette: &Palette,
    active: bool,
) -> Stateful<Div> {
    let color = if active {
        palette.selected_text
    } else {
        palette.text
    };
    control(id, palette, active)
        .justify_center()
        .w(px(metrics::ROW_HEIGHT))
        .px(px(0.0))
        .child(icon_image(icon, color))
        .tooltip(tooltip(label, palette))
}

/// An icon command. When unavailable it is dimmed, cannot be focused and
/// does nothing, but still tells its name.
fn command(
    id: impl Into<ElementId>,
    icon: Icon,
    label: &'static str,
    available: bool,
    palette: &Palette,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    if available {
        icon_button(id, icon, label, palette, false)
            .on_click(on_click)
            .into_any_element()
    } else {
        div()
            .id(id)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(metrics::ROW_HEIGHT))
            .border_1()
            .border_color(transparent_black())
            .opacity(0.4)
            .child(icon_image(icon, palette.text_muted))
            .tooltip(tooltip(label, palette))
            .into_any_element()
    }
}

/// A command whose label is its current value, such as an easing preset.
fn text_command(
    id: impl Into<ElementId>,
    label: &'static str,
    available: bool,
    palette: &Palette,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    if available {
        button(id, label, palette, false)
            .on_click(on_click)
            .into_any_element()
    } else {
        div()
            .flex()
            .flex_none()
            .items_center()
            .min_h(px(metrics::ROW_HEIGHT))
            .px(px(metrics::SPACE_S))
            .border_1()
            .border_color(transparent_black())
            .text_color(rgb(palette.text_muted))
            .opacity(0.5)
            .child(label)
            .into_any_element()
    }
}

fn section_title(label: &'static str, palette: &Palette) -> Div {
    div()
        .flex_none()
        .px(px(metrics::SPACE_M))
        .pt(px(metrics::SPACE_M))
        .pb(px(metrics::SPACE_XS))
        .text_size(px(metrics::TEXT_S))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(rgb(palette.text_muted))
        .child(label)
}

fn muted(text: impl Into<SharedString>, palette: &Palette) -> Div {
    div().text_color(rgb(palette.text_muted)).child(text.into())
}

/// Icon of a canvas tool.
fn tool_icon(tool: Tool) -> Icon {
    match tool {
        Tool::Move => Icon::Move,
        Tool::Frame => Icon::Frame,
        Tool::Rectangle => Icon::Rectangle,
        Tool::Ellipse => Icon::Ellipse,
        Tool::Text => Icon::Text,
        Tool::Pen => Icon::Pen,
    }
}

fn import_warning_count(report: &import::ImportReport) -> usize {
    report.warnings.len() + report.omitted_warnings
}

fn next_list_index(current: Option<usize>, len: usize, movement: ListMove) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let last = len - 1;
    Some(match movement {
        ListMove::First => 0,
        ListMove::Last => last,
        ListMove::Delta(delta) => {
            let Some(current) = current else {
                return Some(if delta >= 0 { 0 } else { last });
            };
            (current as isize + delta).clamp(0, last as isize) as usize
        }
    })
}

fn next_tab_index(current: Option<usize>, len: usize, delta: isize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    Some((current.unwrap_or(0) as isize + delta).rem_euclid(len as isize) as usize)
}

fn flatten<'a>(nodes: &'a [Node], depth: usize, rows: &mut Vec<(usize, &'a Node)>) {
    // Topmost layer first, as painted last.
    for node in nodes.iter().rev() {
        rows.push((depth, node));
        flatten(&node.children, depth + 1, rows);
    }
}

fn to_external(frame: SharedFrame) -> ExternalTexture {
    ExternalTexture {
        id: frame.texture_id,
        shared_handle: frame.texture_handle,
        wait: Some(ExternalFencePoint {
            fence_id: frame.ready.fence_id,
            shared_handle: frame.ready.shared_handle,
            value: frame.ready.value,
        }),
        signal: Some(ExternalFencePoint {
            fence_id: frame.released.fence_id,
            shared_handle: frame.released.shared_handle,
            value: frame.released.value,
        }),
    }
}

impl Shell {
    fn navigation(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        self.tab_list((0..Screen::ALL.len()).map(FocusItem::Section).collect(), cx)
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap(px(metrics::SPACE_XS))
            .min_h(px(metrics::BAR_HEIGHT))
            .px(px(metrics::SPACE_S))
            .py(px(metrics::SPACE_XS))
            .bg(rgb(palette.chrome))
            .border_b_1()
            .border_color(rgb(palette.border))
            .child(
                div()
                    .px(px(metrics::SPACE_XS))
                    .child(splash::logo(metrics::LOGO)),
            )
            .children(Screen::ALL.into_iter().enumerate().map(|(index, screen)| {
                tab(
                    ("screen", index),
                    screen.label(),
                    palette,
                    self.screen == screen,
                )
                .track_focus(&self.item_handle(FocusItem::Section(index), cx))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_screen(screen, cx);
                }))
            }))
    }

    fn tool_bar(&self, mode: LayoutMode, palette: &Palette, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap(px(metrics::SPACE_XS))
            .min_h(px(metrics::BAR_HEIGHT))
            .px(px(metrics::SPACE_S))
            .py(px(metrics::SPACE_XS))
            .bg(rgb(palette.chrome))
            .border_b_1()
            .border_color(rgb(palette.border))
            .children(Tool::ALL.into_iter().enumerate().map(|(index, tool)| {
                icon_button(
                    ("tool", index),
                    tool_icon(tool),
                    tool.label(),
                    palette,
                    self.tool == tool,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_tool(tool, cx);
                }))
            }))
            .child(command(
                "insert-image",
                Icon::InsertImage,
                strings::INSERT_IMAGE,
                self.screen == Screen::Design,
                palette,
                cx.listener(|this, _, _, cx| this.insert_image_dialog(cx)),
            ))
            .child(
                div()
                    .flex_none()
                    .w(px(1.0))
                    .h(px(metrics::ROW_HEIGHT))
                    .mx(px(metrics::SPACE_XS))
                    .bg(rgb(palette.border)),
            )
            .child(command(
                "undo",
                Icon::Undo,
                strings::UNDO,
                self.session.can_undo(),
                palette,
                cx.listener(|this, _, window, cx| this.undo(&Undo, window, cx)),
            ))
            .child(command(
                "redo",
                Icon::Redo,
                strings::REDO,
                self.session.can_redo(),
                palette,
                cx.listener(|this, _, window, cx| this.redo(&Redo, window, cx)),
            ))
            .child(command(
                "save",
                Icon::Save,
                strings::SAVE,
                self.session.is_dirty() || self.session.path().is_none(),
                palette,
                cx.listener(|this, _, window, cx| this.save(&Save, window, cx)),
            ))
            .child(
                div()
                    .flex_none()
                    .w(px(1.0))
                    .h(px(metrics::ROW_HEIGHT))
                    .mx(px(metrics::SPACE_XS))
                    .bg(rgb(palette.border)),
            )
            .child(command(
                "zoom-out",
                Icon::ZoomOut,
                strings::ZOOM_OUT,
                true,
                palette,
                cx.listener(|this, _, window, cx| this.zoom_out(&ZoomOut, window, cx)),
            ))
            .child(
                button(
                    "zoom-reset",
                    strings::zoom_percent(self.canvas.borrow().zoom()),
                    palette,
                    false,
                )
                .justify_center()
                .min_w(px(metrics::ZOOM_LABEL_WIDTH))
                .tooltip(tooltip(strings::ZOOM_RESET, palette))
                .on_click(
                    cx.listener(|this, _, window, cx| this.zoom_reset(&ZoomReset, window, cx)),
                ),
            )
            .child(command(
                "zoom-in",
                Icon::ZoomIn,
                strings::ZOOM_IN,
                true,
                palette,
                cx.listener(|this, _, window, cx| this.zoom_in(&ZoomIn, window, cx)),
            ))
            .child(command(
                "zoom-fit",
                Icon::ZoomFit,
                strings::ZOOM_FIT,
                true,
                palette,
                cx.listener(|this, _, window, cx| this.zoom_fit(&ZoomFit, window, cx)),
            ))
            .when(mode == LayoutMode::Wide, |this| {
                this.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .pl(px(metrics::SPACE_M))
                        .text_size(px(metrics::TEXT_S))
                        .text_color(rgb(palette.text_muted))
                        // In the wide layout the bar has room for the last
                        // command's message, so no separate status row is
                        // kept; the document name is also in the title bar.
                        .child(self.status.clone().unwrap_or_else(|| self.title().into())),
                )
            })
    }

    /// Keep a fixed status row so messages cannot shift pointer coordinates.
    fn status_bar(&self, palette: &Palette) -> Div {
        div()
            .flex_none()
            .h(px(metrics::STATUS_HEIGHT))
            .overflow_hidden()
            .px(px(metrics::SPACE_M))
            .py(px(metrics::SPACE_XS))
            .bg(rgb(palette.chrome))
            .border_b_1()
            .border_color(rgb(palette.border))
            .text_size(px(metrics::TEXT_S))
            .text_color(rgb(palette.text_muted))
            .child(self.status.clone().unwrap_or_default())
    }
    fn layers_panel(&self, window: &Window, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let mut rows = Vec::new();
        if let Some(page) = self.current_page() {
            flatten(&page.nodes, 0, &mut rows);
        }
        let layer_items = rows
            .iter()
            .map(|(_, node)| FocusItem::Layer(node.id))
            .collect();
        // Only the rows in view are built: a page can have thousands of
        // layers, and every built row costs layout and paint on each frame.
        let layers = if rows.is_empty() {
            muted(strings::NO_LAYERS, palette)
                .px(px(metrics::SPACE_M))
                .py(px(metrics::SPACE_S))
                .into_any_element()
        } else {
            gpui::uniform_list(
                "layer-rows",
                rows.len(),
                cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                    let palette = this.palette();
                    let mut rows = Vec::new();
                    if let Some(page) = this.current_page() {
                        flatten(&page.nodes, 0, &mut rows);
                    }
                    let end = range.end.min(rows.len());
                    rows[range.start.min(end)..end]
                        .iter()
                        .map(|(depth, node)| {
                            // List items are sized to their content; the
                            // column makes the row span the panel width.
                            div()
                                .w_full()
                                .flex()
                                .flex_col()
                                .child(this.layer_row(*depth, node, &palette, cx))
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(self.layers_scroll.clone())
            .size_full()
            .into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(palette.panel))
            .child(self.pages_section(window, palette, cx))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .border_t_1()
                    .border_color(rgb(palette.border))
                    .child(section_title(strings::LAYERS, palette))
                    .child(self.layer_order_controls(palette, cx)),
            )
            .child(
                self.vertical_list(layer_items, cx)
                    .track_focus(&self.layers_focus)
                    .on_scroll_wheel(cx.listener(|this, _: &ScrollWheelEvent, window, cx| {
                        // The focused row may scroll out and stop being
                        // built; keep the arrows working from the list.
                        if this.layers_focus.contains_focused(window, cx)
                            && !this.layers_focus.is_focused(window)
                        {
                            window.focus(&this.layers_focus);
                        }
                    }))
                    .flex_1()
                    .min_h_0()
                    .child(layers),
            )
    }

    fn layer_row(
        &self,
        depth: usize,
        node: &Node,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = node.id;
        let selected = self.shown_selection() == Some(id);
        list_row(("layer", id.0), palette, selected)
            .track_focus(&self.item_handle(FocusItem::Layer(id), cx))
            .mx(px(metrics::SPACE_XS))
            .gap(px(metrics::SPACE_XS))
            .pl(px(metrics::SPACE_S + metrics::INDENT * depth as f32))
            .when(!node.visible && !selected, |this| {
                this.text_color(rgb(palette.text_muted))
            })
            .when_some(layer_role_icon(node), |this, icon| {
                this.child(icon_image(icon, palette.text_muted).size(px(metrics::ICON_SMALL)))
            })
            .child(
                // `min_w_0` lets a long name shrink and end in an ellipsis
                // instead of pushing the state labels out of the panel.
                div().flex_1().min_w_0().truncate().child(node.name.clone()),
            )
            .child(self.layer_toggle(node, crate::inspector::Field::Visible, palette, cx))
            .child(self.layer_toggle(node, crate::inspector::Field::Locked, palette, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.select_layer(id, cx);
            }))
            .into_any_element()
    }

    fn canvas_panel(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let panel = div()
            .relative()
            .size_full()
            .overflow_hidden()
            // Only while typing: a text field turns off Esc, Supr and the
            // letter shortcuts of the canvas.
            .when(self.editing_text(), |this| {
                this.track_focus(&self.text_focus)
                    .key_context("TextField")
                    .on_key_down(cx.listener(Self::text_key))
            })
            .on_mouse_down(MouseButton::Left, cx.listener(Self::canvas_mouse_down))
            .on_mouse_move(cx.listener(Self::canvas_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::canvas_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::canvas_mouse_up))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::pan_start))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::pan_end))
            .on_mouse_up_out(MouseButton::Middle, cx.listener(Self::pan_end))
            .on_scroll_wheel(cx.listener(Self::canvas_scroll))
            .on_drop(
                cx.listener(|this, paths: &gpui::ExternalPaths, window, cx| {
                    let point = window.mouse_position();
                    let point = this.pointer(point);
                    this.insert_images(paths.paths().to_vec(), point, cx);
                }),
            );
        let centered = |children: Vec<AnyElement>| {
            div()
                .absolute()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(metrics::SPACE_S))
                .p(px(metrics::SPACE_L))
                .children(children)
        };
        if let Some(error) = self.canvas.borrow().error() {
            return panel.child(centered(vec![
                div().child(strings::CANVAS_UNAVAILABLE).into_any_element(),
                muted(error.to_owned(), palette).into_any_element(),
            ]));
        }
        if self.canvas.borrow().preparing() {
            return panel.child(centered(vec![
                muted(strings::CANVAS_PREPARING, palette).into_any_element(),
            ]));
        }
        let Some(page) = (if self.screen == Screen::Preview {
            self.preview_page_at(Instant::now())
        } else {
            self.current_page().cloned()
        }) else {
            return panel;
        };
        let page = if self.screen == Screen::Design && self.animation.preview {
            page.at_time(self.animation.time_ms)
        } else {
            page
        };
        let mut page = page;
        self.show_path_edit(&mut page);
        let empty = page.nodes.is_empty();
        let selection = (self.screen != Screen::Preview)
            .then(|| self.shown_selection())
            .flatten();
        let mut overlay = self.path_overlay(selection);
        self.text_overlay(&mut overlay);
        let text_input = self
            .editing_text()
            .then(|| (cx.entity(), self.text_focus.clone()));
        let (generation, view_epoch) = (self.generation, self.view_epoch);
        let host = self.canvas.clone();
        let assets = self.session.document().assets.clone();
        let vello_canvas = canvas(
            |_, _, _| (),
            move |bounds: Bounds<Pixels>, (), window: &mut Window, cx: &mut App| {
                if let Some((entity, focus)) = &text_input {
                    Shell::register_text_input(entity.clone(), focus, bounds, window, cx);
                }
                let scale = window.scale_factor();
                let width = (f32::from(bounds.size.width) * scale).round() as u32;
                let height = (f32::from(bounds.size.height) * scale).round() as u32;
                if width == 0 || height == 0 {
                    return;
                }
                let mut host = host.borrow_mut();
                let zoom_before = host.zoom();
                host.set_placement(
                    f32::from(bounds.origin.x),
                    f32::from(bounds.origin.y),
                    scale,
                    width,
                    height,
                );
                match host.frame(
                    &page, &assets, &overlay, generation, view_epoch, width, height,
                ) {
                    Ok(result) => {
                        if let Some(frame) = result.frame {
                            window.paint_external_texture(bounds, to_external(frame));
                        }
                        if result.retry {
                            window.request_animation_frame();
                        }
                    }
                    Err(error) => {
                        log::error!("Canvas rendering failed: {error:#}");
                        // Render again so the panel shows the stored error.
                        // A refresh requested while drawing is ignored.
                        window.request_animation_frame();
                    }
                }
                // The tool bar shows the zoom, which a first or refitted
                // frame has just decided.
                if host.zoom() != zoom_before {
                    window.request_animation_frame();
                }
            },
        )
        .absolute()
        .size_full();
        panel.child(vello_canvas).when(empty, |this| {
            this.child(centered(vec![
                // The page background comes from the document, so use a
                // label with its own surface to stay readable on it.
                div()
                    .px(px(metrics::SPACE_M))
                    .py(px(metrics::SPACE_S))
                    .rounded(px(metrics::RADIUS))
                    .bg(rgb(palette.panel))
                    .text_color(rgb(palette.text_muted))
                    .child(strings::EMPTY_PAGE)
                    .into_any_element(),
            ]))
        })
    }

    fn timeline(&self, window: &Window, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let height = self.panel_size(panels::Panel::Timeline, window);
        let label = if self.timeline_open {
            strings::HIDE_TIMELINE
        } else {
            strings::SHOW_TIMELINE
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .relative()
            .when(self.timeline_open, |this| this.h(px(height)))
            .bg(rgb(palette.panel))
            .border_t_1()
            .border_color(rgb(palette.border))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .gap(px(metrics::SPACE_S))
                    .min_h(px(metrics::BAR_HEIGHT))
                    .px(px(metrics::SPACE_S))
                    .child(
                        div()
                            .px(px(metrics::SPACE_XS))
                            .text_size(px(metrics::TEXT_S))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(palette.text_muted))
                            .child(strings::TIMELINE),
                    )
                    .child(
                        icon_button(
                            "timeline-toggle",
                            Icon::Timeline,
                            label,
                            palette,
                            self.timeline_open,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.toggle_timeline(&ToggleTimeline, window, cx);
                        })),
                    ),
            )
            .when(self.timeline_open, |this| {
                this.child(self.timeline_editor(palette, cx))
                    .child(self.grip(panels::Panel::Timeline, height, palette, cx))
            })
    }

    fn workspace(
        &self,
        mode: LayoutMode,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let layers_width = self.panel_size(panels::Panel::Layers, window);
        let inspector_width = self.panel_size(panels::Panel::Inspector, window);
        let body = match mode {
            LayoutMode::Wide => div()
                .flex()
                .flex_1()
                .min_h_0()
                .child(
                    div()
                        .flex_none()
                        .relative()
                        .w(px(layers_width))
                        .h_full()
                        .border_r_1()
                        .border_color(rgb(palette.border))
                        .child(self.layers_panel(window, palette, cx))
                        .child(self.grip(panels::Panel::Layers, layers_width, palette, cx)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .child(self.canvas_panel(palette, cx)),
                )
                .child(
                    div()
                        .flex_none()
                        .relative()
                        .w(px(inspector_width))
                        .h_full()
                        .border_l_1()
                        .border_color(rgb(palette.border))
                        .child(self.inspector_column(window, palette, cx))
                        .child(self.grip(panels::Panel::Inspector, inspector_width, palette, cx)),
                ),
            LayoutMode::Narrow => {
                let switcher = self
                    .tab_list(
                        (0..NarrowPanel::ALL.len()).map(FocusItem::Panel).collect(),
                        cx,
                    )
                    .flex()
                    .flex_none()
                    .gap(px(metrics::SPACE_XS))
                    .px(px(metrics::SPACE_S))
                    .py(px(metrics::SPACE_XS))
                    .bg(rgb(palette.chrome))
                    .border_b_1()
                    .border_color(rgb(palette.border))
                    .children(
                        NarrowPanel::ALL
                            .into_iter()
                            .enumerate()
                            .map(|(index, panel)| {
                                tab(
                                    ("panel", index),
                                    panel.label(),
                                    palette,
                                    self.narrow_panel == panel,
                                )
                                .track_focus(&self.item_handle(FocusItem::Panel(index), cx))
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.select_panel(panel, cx);
                                    },
                                ))
                            }),
                    );
                let panel = match self.narrow_panel {
                    NarrowPanel::Layers => self.layers_panel(window, palette, cx),
                    NarrowPanel::Canvas => self.canvas_panel(palette, cx),
                    NarrowPanel::Inspector => self.inspector_column(window, palette, cx),
                };
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .child(switcher)
                    .child(div().flex_1().min_h_0().child(panel))
            }
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(self.tool_bar(mode, palette, cx))
            .when(mode == LayoutMode::Narrow, |this| {
                this.child(self.status_bar(palette))
            })
            .child(body)
            .child(self.timeline(window, palette, cx))
    }

    fn page_frame(&self, title: &'static str) -> Div {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(metrics::SPACE_M))
            .p(px(metrics::SPACE_L))
            .child(
                div()
                    .text_size(px(metrics::TEXT_L))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(title),
            )
    }

    fn documents(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let location = match self.session.path() {
            Some(path) => path.display().to_string(),
            None => strings::NOT_SAVED_YET.to_owned(),
        };
        let recent = self
            .recent_documents
            .iter()
            .enumerate()
            .map(|(index, path)| {
                let label = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());
                let path = path.clone();
                button(
                    ("recent-document", index),
                    label,
                    palette,
                    self.recent_selection == Some(index),
                )
                .track_focus(&self.item_handle(FocusItem::Recent(index), cx))
                .tooltip(tooltip(path.display().to_string(), palette))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.recent_selection = Some(index);
                    this.open_path(&path, cx);
                }))
            })
            .collect::<Vec<_>>();
        self.page_frame(Screen::Documents.label())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(metrics::SPACE_XS))
                    .child(muted(strings::CURRENT_DOCUMENT, palette))
                    .child(div().child(self.title()))
                    .child(muted(location, palette).text_size(px(metrics::TEXT_S))),
            )
            .children(self.status.clone().map(|status| div().child(status)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(metrics::SPACE_S))
                    .child(
                        icon_button(
                            "new-document",
                            Icon::FilePlus,
                            strings::NEW_DOCUMENT,
                            palette,
                            false,
                        )
                        .on_click(
                            cx.listener(|this, _, window, cx| {
                                this.guarded(Pending::New, window, cx)
                            }),
                        ),
                    )
                    .child(
                        icon_button(
                            "open-document",
                            Icon::FolderOpen,
                            strings::OPEN_DOCUMENT,
                            palette,
                            false,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.guarded(Pending::Open, window, cx)
                        })),
                    )
                    .child(
                        icon_button(
                            "save-document-as",
                            Icon::SaveAs,
                            strings::SAVE_AS,
                            palette,
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.save_as(cx))),
                    )
                    .child(
                        icon_button(
                            "open-sample",
                            Icon::Shapes,
                            strings::OPEN_SAMPLE,
                            palette,
                            false,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.guarded(Pending::Sample, window, cx)
                        })),
                    ),
            )
            .child(muted(strings::RECENT_DOCUMENTS, palette))
            .when(recent.is_empty(), |this| {
                this.child(muted(strings::NO_RECENT_DOCUMENTS, palette))
            })
            .child(
                self.vertical_list(
                    (0..self.recent_documents.len())
                        .map(FocusItem::Recent)
                        .collect(),
                    cx,
                )
                .flex()
                .flex_col()
                .children(recent),
            )
    }

    fn import_screen(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let report = self
            .import_preview
            .as_ref()
            .map(|result| &result.report)
            .or(self.import_report.as_ref());
        let summary = report.map_or_else(
            || strings::IMPORT_NO_RESULT.to_owned(),
            |report| strings::import_summary(report.imported_nodes, import_warning_count(report)),
        );
        let warnings: Vec<Div> = report
            .into_iter()
            .flat_map(|report| report.warnings.iter())
            .take(100)
            .map(|warning| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(metrics::SPACE_XS))
                    .child(warning.source_path.clone())
                    .child(muted(warning.detail.clone(), palette))
            })
            .collect();
        let can_apply = self.import_preview.is_some();
        self.page_frame(Screen::Import.label())
            .child(muted(strings::IMPORT_DESCRIPTION, palette))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(metrics::SPACE_S))
                    .child(
                        icon_button(
                            "import-pick-file",
                            Icon::Import,
                            strings::IMPORT_PICK_FILE,
                            palette,
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.open_import(cx))),
                    )
                    .child(command(
                        "import-apply",
                        Icon::Check,
                        strings::IMPORT_APPLY,
                        can_apply,
                        palette,
                        cx.listener(|this, _, window, cx| {
                            this.apply_import(window, cx);
                        }),
                    )),
            )
            .child(div().child(strings::IMPORT_REPORT))
            .child(div().child(summary))
            .child(div().child(strings::IMPORT_WARNINGS))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(metrics::SPACE_S))
                    .children(warnings)
                    .when(
                        report.is_some_and(|report| import_warning_count(report) > 100),
                        |this| {
                            this.child(muted(
                                report.map_or_else(String::new, |report| {
                                    strings::import_more_warnings(import_warning_count(report))
                                }),
                                palette,
                            ))
                        },
                    ),
            )
            .when(
                report.is_some_and(|report| {
                    report.warnings.is_empty() && report.omitted_warnings == 0
                }),
                |this| this.child(muted(strings::IMPORT_NO_WARNINGS, palette)),
            )
            .when(
                report.is_some_and(|report| report.omitted_warnings > 0),
                |this| {
                    this.child(muted(
                        strings::import_omitted_warnings(
                            report.map_or(0, |report| report.omitted_warnings),
                        ),
                        palette,
                    ))
                },
            )
            .when_some(self.status.clone(), |this, status| {
                this.child(div().child(status))
            })
    }

    fn preview(
        &self,
        mode: LayoutMode,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let controls_width = self.panel_size(panels::Panel::Inspector, window);
        let Some(page) = self.session.document().page(self.page) else {
            return self.page_frame(Screen::Preview.label());
        };
        let mut rows = Vec::new();
        flatten(&page.nodes, 0, &mut rows);
        let state_rows = page
            .prototype
            .states
            .iter()
            .enumerate()
            .map(|(index, state)| {
                let id = state.id;
                let label = if id == INITIAL_STATE {
                    strings::PREVIEW_INITIAL.to_owned()
                } else {
                    state.name.clone()
                };
                button(
                    ("prototype-state", index),
                    label,
                    palette,
                    self.prototype_preview.state() == id,
                )
                .track_focus(&self.item_handle(FocusItem::State(id), cx))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_prototype_state(id, cx);
                }))
            })
            .collect::<Vec<_>>();
        let selected = self
            .selection
            .and_then(|id| page.node(id))
            .map(|node| node.name.clone())
            .unwrap_or_else(|| strings::NO_SELECTED_LAYER.to_owned());
        let node_rows = if rows.is_empty() {
            div().child(muted(strings::NO_PROTOTYPE_STATES, palette))
        } else {
            div().flex().flex_col().gap(px(metrics::SPACE_XS)).children(
                rows.iter().enumerate().map(|(index, (depth, node))| {
                    let id = node.id;
                    let label = format!("{}{}", " ".repeat(depth.saturating_mul(2)), node.name);
                    button(
                        ("prototype-node", index),
                        label,
                        palette,
                        self.selection == Some(id),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_layer(id, cx);
                    }))
                }),
            )
        };
        let make_hover = command(
            "prototype-create-hover",
            Icon::PointerHover,
            strings::CREATE_HOVER_STATE,
            self.selection.is_some() && page.prototype.states.len() < MAX_PROTOTYPE_STATES,
            palette,
            cx.listener(|this, _, _, cx| {
                this.create_prototype_state(PrototypeTrigger::Hover, cx);
            }),
        );
        let make_click = command(
            "prototype-create-click",
            Icon::PointerClick,
            strings::CREATE_CLICK_STATE,
            self.selection.is_some() && page.prototype.states.len() < MAX_PROTOTYPE_STATES,
            palette,
            cx.listener(|this, _, _, cx| {
                this.create_prototype_state(PrototypeTrigger::Click, cx);
            }),
        );
        let remove_state = command(
            "prototype-remove-state",
            Icon::Trash,
            strings::REMOVE_PROTOTYPE_STATE,
            self.prototype_preview.state() != INITIAL_STATE,
            palette,
            cx.listener(|this, _, _, cx| {
                let state = this.prototype_preview.state();
                this.remove_prototype_state(state, cx);
            }),
        );
        let controls = div()
            .id("prototype-controls")
            .flex()
            .flex_col()
            .flex_none()
            .min_h_0()
            .gap(px(metrics::SPACE_S))
            .when(mode == LayoutMode::Wide, |this| {
                this.w_full()
                    .h_full()
                    .pl(px(metrics::SPACE_S))
                    .overflow_y_scroll()
            })
            .when(mode == LayoutMode::Narrow, |this| {
                this.w_full()
                    .max_h(px(metrics::PREVIEW_CONTROLS_MAX_HEIGHT))
                    .overflow_y_scroll()
            })
            .child(div().child(strings::PROTOTYPE_STATES))
            .child(
                self.vertical_list(
                    page.prototype
                        .states
                        .iter()
                        .map(|state| FocusItem::State(state.id))
                        .collect(),
                    cx,
                )
                .flex()
                .flex_wrap()
                .gap(px(metrics::SPACE_XS))
                .children(state_rows),
            )
            .child(remove_state)
            .child(div().child(strings::SELECTED_LAYER))
            .child(muted(selected, palette))
            .child(make_hover)
            .child(make_click)
            .child(div().child(strings::PROTOTYPE_LAYERS))
            .child(
                // Its own scroll keeps the properties within reach on pages
                // with many layers.
                div()
                    .id("prototype-layers")
                    .flex_none()
                    .max_h(px(metrics::PREVIEW_LAYERS_MAX_HEIGHT))
                    .overflow_y_scroll()
                    .child(node_rows),
            )
            .child(self.inspector(palette, cx));
        let canvas = div()
            .relative()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .border_1()
            .border_color(rgb(palette.border))
            .child(self.canvas_panel(palette, cx));
        let body = match mode {
            LayoutMode::Wide => div()
                .flex()
                .flex_1()
                .min_h_0()
                .gap(px(metrics::SPACE_M))
                .child(canvas)
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .w(px(controls_width))
                        .h_full()
                        .child(controls)
                        .child(self.grip(panels::Panel::Inspector, controls_width, palette, cx)),
                ),
            LayoutMode::Narrow => div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .gap(px(metrics::SPACE_M))
                .child(controls)
                .child(canvas),
        };
        self.page_frame(Screen::Preview.label())
            .child(muted(strings::PREVIEW_HELP, palette))
            .child(body)
    }

    fn preferences(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let heading = |label: &'static str| {
            div()
                .pt(px(metrics::SPACE_M))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(label)
        };
        let themes = [(strings::THEME_DARK, true), (strings::THEME_LIGHT, false)];
        let host = self.canvas.borrow();
        let adapter = match (host.adapter(), host.error()) {
            (Some(name), _) => div().child(name.to_owned()),
            (None, None) => muted(strings::CANVAS_PREPARING, palette),
            (None, error) => div()
                .flex()
                .flex_col()
                .gap(px(metrics::SPACE_XS))
                .child(strings::GRAPHICS_UNAVAILABLE)
                .children(error.map(|error| muted(error.to_owned(), palette))),
        };
        self.page_frame(Screen::Preferences.label())
            .child(heading(strings::APPEARANCE))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(metrics::SPACE_S))
                    .child(muted(strings::THEME, palette))
                    .children(
                        themes
                            .into_iter()
                            .enumerate()
                            .map(|(index, (label, dark))| {
                                icon_button(
                                    ("theme", index),
                                    if dark { Icon::Moon } else { Icon::Sun },
                                    label,
                                    palette,
                                    self.dark == dark,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.set_theme(dark, cx);
                                    },
                                ))
                            }),
                    ),
            )
            .child(heading(strings::GRAPHICS))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(metrics::SPACE_S))
                    .child(muted(strings::GRAPHICS_ADAPTER, palette))
                    .child(adapter),
            )
            .child(heading(strings::AGENTS))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(metrics::SPACE_XS))
                    .child(muted(strings::AGENT_PIPE, palette))
                    .child(div().child(designer_engine::identity::session_pipe())),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(metrics::SPACE_XS))
                    .child(muted(strings::AGENT_CONNECT, palette))
                    .child(div().child(strings::AGENT_CONNECT_COMMAND)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(metrics::SPACE_XS))
                    .child(muted(strings::AGENT_OPEN, palette))
                    .child(div().child(strings::AGENT_OPEN_COMMAND)),
            )
            .child(heading(strings::SHORTCUTS))
            .children(strings::SHORTCUT_LIST.into_iter().map(|(keys, action)| {
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(metrics::SPACE_S))
                    .child(div().child(keys))
                    .child(muted(action, palette))
            }))
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let accessibility_sender = self.accessibility_sender.clone();
        window.init_accessibility(move |request| {
            if accessibility_sender.send(request).is_err() {
                eprintln!("Screen-reader action channel is closed");
            }
        });
        let accessibility_began = Instant::now();
        self.update_accessibility(window);
        let accessibility = accessibility_began.elapsed();
        if self.screen != Screen::Design || !self.timeline_open {
            self.animation.pause();
        }
        let duration = self
            .session
            .document()
            .page(self.page)
            .map_or(2000, |page| page.animation.duration_ms);
        let previous_time = self.animation.time_ms;
        self.animation.tick(std::time::Instant::now(), duration);
        if previous_time != self.animation.time_ms {
            self.generation += 1;
        }
        if self.animation.is_playing() {
            window.request_animation_frame();
        }
        self.benchmark_tick(window, cx);
        let now = Instant::now();
        if self.screen == Screen::Preview && self.prototype_preview.has_transition() {
            self.generation += 1;
            if self.prototype_preview.is_animating(now) {
                window.request_animation_frame();
            } else {
                self.prototype_preview.finish_transition(now);
            }
        }
        let title = format!("{} — {}", self.title(), strings::APP_NAME);
        if title != self.window_title {
            window.set_window_title(&title);
            self.window_title = title;
        }
        let build_began = Instant::now();
        let palette = self.palette();
        let mode = layout_mode(f32::from(window.viewport_size().width));
        self.register_document_fonts();
        self.sync_fields(window, cx);
        self.sync_easing_fields(window, cx);
        self.sync_style_fields(window, cx);
        self.sync_page_field(window, cx);
        let content = match self.screen {
            Screen::Documents => self.documents(&palette, cx),
            Screen::Design => self.workspace(mode, window, &palette, cx),
            Screen::Preview => self.preview(mode, window, &palette, cx),
            Screen::Import => self.import_screen(&palette, cx),
            Screen::Preferences => self.preferences(&palette, cx),
        };
        if let Some(recorder) = self.canvas.borrow_mut().benchmark_mut() {
            recorder.record_ui(accessibility, build_began.elapsed());
        }
        let splash = self.splash_view(&palette, cx);
        // Under an opaque start screen there is nothing to draw.
        let covered = self.splash == splash::Splash::Shown;
        div()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::toggle_timeline))
            .on_action(cx.listener(Self::toggle_theme))
            .on_action(cx.listener(Self::focus_next))
            .on_action(cx.listener(Self::focus_previous))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_action(cx.listener(Self::save))
            .on_action(cx.listener(Self::save_as_action))
            .on_action(cx.listener(Self::open))
            .on_action(cx.listener(Self::new_document))
            .on_action(cx.listener(Self::delete_selection))
            .on_action(cx.listener(Self::cancel))
            .on_action(cx.listener(Self::zoom_in))
            .on_action(cx.listener(Self::zoom_out))
            .on_action(cx.listener(Self::zoom_fit))
            .on_action(cx.listener(Self::zoom_reset))
            .on_action(cx.listener(|this, _: &InsertImage, _, cx| this.insert_image_dialog(cx)))
            .on_action(cx.listener(|this, _: &CreateComponent, _, cx| {
                if let Some(id) = this.selection
                    && this.screen == Screen::Design
                    && !this.editing_text()
                {
                    this.create_component(id, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleAutoLayout, _, cx| {
                if let Some(id) = this.selection
                    && this.screen == Screen::Design
                    && !this.editing_text()
                {
                    this.toggle_auto_layout(id, cx);
                }
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                this.resize_move(event, window, cx);
                this.scrub_move(event, cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, window, cx| {
                    this.resize_end(window, cx);
                    this.scrub_end(event, window, cx);
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, window, cx| {
                    this.resize_end(window, cx);
                    this.scrub_end(event, window, cx);
                }),
            )
            .on_key_down(cx.listener(Self::track_space))
            .on_key_up(cx.listener(Self::release_space))
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(palette.app))
            .text_color(rgb(palette.text))
            .text_size(px(metrics::TEXT_M))
            .when(!covered, |this| {
                this.child(self.navigation(&palette, cx)).child(content)
            })
            .children(splash)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_wrap_in_both_directions() {
        assert_eq!(next_tab_index(Some(0), 0, 1), None);
        assert_eq!(next_tab_index(Some(0), 1, -1), Some(0));
        assert_eq!(next_tab_index(Some(0), 4, -1), Some(3));
        assert_eq!(next_tab_index(Some(3), 4, 1), Some(0));
        assert_eq!(next_tab_index(Some(1), 4, 1), Some(2));
    }

    #[test]
    fn list_navigation_clamps_and_supports_endpoints() {
        assert_eq!(next_list_index(None, 0, ListMove::First), None);
        assert_eq!(next_list_index(None, 4, ListMove::First), Some(0));
        assert_eq!(next_list_index(None, 4, ListMove::Last), Some(3));
        assert_eq!(next_list_index(Some(1), 4, ListMove::Delta(-1)), Some(0));
        assert_eq!(next_list_index(Some(3), 4, ListMove::Delta(1)), Some(3));
        assert_eq!(next_list_index(None, 4, ListMove::Delta(-1)), Some(3));
    }

    #[test]
    fn layer_rows_list_the_topmost_layer_first_with_depth() {
        let document = sample_document();
        let page = &document.pages[0];
        let mut rows = Vec::new();
        flatten(&page.nodes, 0, &mut rows);
        assert_eq!(rows.len(), page.node_count());
        // The last top-level node is painted on top, so it is listed first.
        assert_eq!(rows[0].1.id, page.nodes.last().expect("nodes").id);
        assert_eq!(rows[0].0, 0);
        assert!(rows.iter().any(|(depth, _)| *depth == 2));
    }

    #[test]
    fn layers_mark_mains_sets_and_instances_apart() {
        use designer_core::ComponentRole;
        let mut node = sample_document().pages[0].nodes[0].clone();
        assert_eq!(layer_role_icon(&node), None);
        node.component = Some(ComponentRole::Main {
            properties: Default::default(),
        });
        assert_eq!(layer_role_icon(&node), Some(Icon::Component));
        node.component = Some(ComponentRole::Set);
        assert_eq!(layer_role_icon(&node), Some(Icon::Component));
        node.component = Some(ComponentRole::Instance {
            main: NodeId(1),
            overridden: Default::default(),
        });
        assert_eq!(layer_role_icon(&node), Some(Icon::Instance));
    }

    const PAGE: PageId = PageId(1);

    #[test]
    fn a_create_drag_becomes_one_named_node_in_whole_units() {
        let drag = Drag::Create {
            start: (10.4, 20.6),
        };
        // Dragging up and to the left still gives a positive size.
        let operations = drag_operations(drag, (-29.6, 0.4), false, Tool::Ellipse, PAGE, 7)
            .expect("a drag that moved");
        assert_eq!(
            operations,
            [Operation::AddNode {
                page: PAGE,
                parent: None,
                name: "Elipse 7".into(),
                kind: NodeKind::Ellipse,
                bounds: Rect::new(-30.0, 0.0, 40.0, 21.0),
                fill: Some(SHAPE_FILL),
            }]
        );
        // A straight line still gets a visible thickness.
        let Some(Operation::AddNode { bounds, .. }) =
            drag_operations(drag, (60.4, 20.6), true, Tool::Frame, PAGE, 7)
                .and_then(|operations| operations.into_iter().next())
        else {
            panic!("expected a node");
        };
        assert_eq!(bounds, Rect::new(10.0, 21.0, 50.0, 1.0));
    }

    #[test]
    fn a_click_creates_a_default_shape_only_when_released() {
        let drag = Drag::Create { start: (5.0, 5.0) };
        assert_eq!(
            drag_operations(drag, (5.2, 5.1), false, Tool::Rectangle, PAGE, 1),
            None
        );
        let Some(Operation::AddNode { bounds, .. }) =
            drag_operations(drag, (5.2, 5.1), true, Tool::Rectangle, PAGE, 1)
                .and_then(|operations| operations.into_iter().next())
        else {
            panic!("expected a node");
        };
        assert_eq!(bounds, Rect::new(5.0, 5.0, CLICK_SIZE, CLICK_SIZE));
        // Tools that cannot create anything yet never produce operations.
        for tool in [Tool::Move, Tool::Text, Tool::Pen] {
            assert_eq!(
                drag_operations(drag, (90.0, 90.0), true, tool, PAGE, 1),
                None
            );
        }
    }

    #[test]
    fn a_move_drag_offsets_the_original_bounds_and_ignores_no_movement() {
        let drag = Drag::Move {
            node: NodeId(3),
            start: (100.0, 100.0),
            original: Rect::new(1.0, 2.0, 30.0, 40.0),
        };
        assert_eq!(
            drag_operations(drag, (100.3, 99.8), true, Tool::Move, PAGE, 9),
            None
        );
        assert_eq!(
            drag_operations(drag, (112.4, 95.0), true, Tool::Move, PAGE, 9),
            Some(vec![Operation::SetBounds {
                page: PAGE,
                node: NodeId(3),
                bounds: Rect::new(13.0, -3.0, 30.0, 40.0),
            }])
        );
    }

    #[test]
    fn drawn_shapes_are_accepted_by_the_document_and_can_be_undone() {
        let mut session = Session::new(Document::empty(strings::UNTITLED));
        let next = session.document().next_node_id;
        let drag = Drag::Create { start: (0.0, 0.0) };
        let operations =
            drag_operations(drag, (80.0, 40.0), true, Tool::Rectangle, PAGE, next).expect("ops");
        let created = session.apply(&operations).expect("valid");
        assert_eq!(created, [NodeId(next)]);
        assert_eq!(session.document().pages[0].nodes[0].name, "Rectángulo 1");
        assert!(session.undo());
        assert!(session.document().pages[0].nodes.is_empty());
    }

    #[test]
    fn the_file_extension_is_added_once() {
        for (given, expected) in [
            ("a/b/logo", "a/b/logo.dsg"),
            ("a/b/logo.dsg", "a/b/logo.dsg"),
            ("a/b/logo.DSG", "a/b/logo.DSG"),
            ("a/b/logo.v2", "a/b/logo.v2.dsg"),
        ] {
            assert_eq!(
                with_extension(PathBuf::from(given)),
                PathBuf::from(expected)
            );
        }
    }
}
