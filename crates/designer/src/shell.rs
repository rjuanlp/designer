//! The application shell: navigation, the design workspace and its panels.

mod all_pages;
mod arrange_view;
mod arrangements_view;
mod benchmark_run;
mod beside_view;
mod clear_view;
mod clipboard_view;
mod color_view;
mod component_view;
mod crash_view;
mod dialogs;
mod effects_view;
mod export_view;
mod film_view;
mod floating;
mod focus_view;
mod font_search;
mod font_view;
mod header;
mod import_view;
mod inspector_view;
mod layer_search;
mod library_view;
mod marks;
mod notice;
mod pages_view;
mod panels;
mod path_view;
mod pdf_view;
mod pieces;
mod pieces_body;
mod project_bar;
mod project_names;
mod projects;
mod prototype_view;
mod selection_view;
mod sides;
mod space_view;
mod splash;
mod stage_view;
mod text_view;
mod thumbnails;
mod timeline_view;
mod transform_view;
mod wheel_view;
pub mod workspaces;

use notice::Notice;
use std::{
    cell::{Cell, RefCell},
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
    SharedNode, SharedPage, sample_document,
};
use designer_engine::{
    Session,
    bridge::{SessionReply, SessionRequest, execute_session_request},
    dsg,
    import::{self, ImportResult},
    language::Language,
    preferences::{Accent, Interface, PanelKind, ToolbarPlace},
    recovery::{AutosaveClock, Orphan, RecoveryStore},
};
use designer_render::document::hit_test;
use designer_ui::{
    AnyElement, App, Bounds, Context, Div, ElementId, FocusHandle, KeyDownEvent, KeyUpEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathPromptOptions, Pixels, Point,
    PromptLevel, ScrollWheelEvent, SharedString, Stateful, Window, actions, canvas, div,
    prelude::*, px, rgb, svg, transparent_black,
};
pub(crate) use font_search::FontState;
use workspaces::{Start, Windows};

use crate::{
    LaunchOptions,
    canvas::CanvasHost,
    icons::Icon,
    motion,
    prototype_preview::PrototypePreview,
    strings::{self, Dialog, NarrowPanel, Screen, SettingsTab, Tool},
    theme::{self, LayoutMode, Palette, layout_mode, metrics},
};

actions!(
    designer,
    [
        /// Switch between designing and animating.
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
        /// Take pictures of what is selected out of the program.
        Export,
        /// Open a document file.
        Open,
        /// Start a new, empty document.
        NewDocument,
        /// Show the next open project.
        NextProject,
        /// Show the previous open project.
        PreviousProject,
        /// Close the project shown.
        CloseProject,
        /// Play the animation, or stop it.
        PlayAnimation,
        /// Open another window.
        NewWindow,
        /// Delete the selected layer.
        DeleteSelection,
        /// Copy the selected layers to the clipboard.
        Copy,
        /// Move the selected layers to the clipboard.
        Cut,
        /// Add the layers of the clipboard.
        Paste,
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
        /// Select every layer beside the selected one, or on the page.
        SelectAll,
        /// Copy the selected layers.
        DuplicateSelection,
        /// Put the selected layers in a group.
        GroupSelection,
        /// Take what the selected groups hold out of them.
        UngroupSelection,
        /// Type a new name for the selected layer.
        RenameLayer,
        /// Fold the selected layer in the tree.
        FoldLayer,
        /// Unfold the selected layer in the tree.
        UnfoldLayer,
        /// Open the menu of the selected layer beside its row.
        OpenLayerMenu,
        /// Open the menu of the panel of a tab.
        OpenTabMenu,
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
/// Name of the hover group of a layer row.
const LAYER_ROW: &str = "layer-row";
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
    },
    /// Resizing the selected layers.
    Resize {
        /// The part of the selection being dragged.
        handle: crate::transform::Handle,
        /// Where the drag started.
        start: (f64, f64),
    },
    /// Turning the selected layers around their center.
    Turn {
        /// Where the drag started.
        start: (f64, f64),
    },
}

/// Something that opens a project beside the ones already open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pending {
    New,
    /// A document with one frame, in the mode of the task.
    Task(Screen),
    Sample,
    Open,
    /// The recent document at this position.
    Recent(usize),
}

/// What a drag preview was worked out from.
struct DragBase {
    page: SharedPage,
    /// The layers that move.
    nodes: Vec<NodeId>,
    /// The operations that put them in other frames.
    moves: Vec<Operation>,
}

#[derive(Clone, Copy)]
enum ListMove {
    Delta(isize),
    First,
    Last,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum FocusItem {
    Project(projects::ProjectId),
    Layer(NodeId),
    Recent(usize),
    State(PrototypeStateId),
    Sequence(Option<SequenceId>),
    Keyframe(u32),
    Section(usize),
    Panel(usize),
    /// The tab of a panel.
    Tab(designer_engine::preferences::PanelKind),
}

/// The rectangle between two points, snapped to whole document units.
fn drawn_rect(start: (f64, f64), end: (f64, f64)) -> Rect {
    let (left, right) = (start.0.min(end.0).round(), start.0.max(end.0).round());
    let (top, bottom) = (start.1.min(end.1).round(), start.1.max(end.1).round());
    Rect::new(left, top, right - left, bottom - top)
}

/// The operation that a drag with a drawing tool from `start` stands for at
/// pointer position `point`, if any.
///
/// While the pointer is still down (`finished` is false) a drag that has not
/// moved produces nothing. A finished drag that never moved produces a shape
/// of [`CLICK_SIZE`] at the click.
fn drawn_operations(
    start: (f64, f64),
    point: (f64, f64),
    finished: bool,
    tool: Tool,
    page: PageId,
    next_node_id: u64,
) -> Option<Vec<Operation>> {
    let (kind, fill) = match tool {
        Tool::Frame => (
            NodeKind::Frame {
                clips_content: true,
                corner_radius: 0.0,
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
    easing_fields: Vec<designer_ui::Entity<crate::text_field::view::FieldView>>,
    easing_draft: Option<(usize, Easing, Point<Pixels>)>,
    fields: Vec<(
        crate::inspector::Field,
        designer_ui::Entity<crate::text_field::view::FieldView>,
    )>,
    field_target: Option<inspector_view::Target>,
    /// Installed font families, filled in the background after start.
    font_families: std::sync::Arc<std::sync::OnceLock<Vec<String>>>,
    /// The panels that float over the canvas or are docked in the properties.
    pieces: pieces::Pieces,
    /// The wheel of the right button.
    wheel: wheel_view::WheelState,
    /// How the window is arranged.
    interface: Interface,
    /// Whether its quick choice is open.
    interface_menu: bool,
    /// The arrangements that the person kept.
    shelf: arrangements_view::Shelf,
    /// When it was last changed.
    interface_since: Option<Instant>,
    /// The notice that it closed badly the last time.
    crash: Option<crash_view::CrashNotice>,
    /// The panel with all the pages, while it is open.
    all_pages: Option<all_pages::AllPages>,
    /// The miniatures of the pages, and the page they were last moved to.
    strip_scroll: designer_ui::ScrollHandle,
    strip_page: Cell<Option<PageId>>,
    /// Whether the properties of the page were asked for, with nothing
    /// selected.
    page_card: bool,
    /// The bar beside the selection.
    beside: beside_view::Beside,
    /// What is looked at alone, in the interface for that.
    focused: focus_view::Focused,
    /// Drag adjustment of a numeric inspector field in progress.
    scrub: Option<inspector_view::Scrub>,
    /// Text being typed on the canvas.
    text_edit: Option<crate::text_edit::TextEdit>,
    /// Keyboard focus while typing on the canvas.
    text_focus: FocusHandle,
    /// The page whose name is being typed.
    renaming_page: Option<(
        PageId,
        designer_ui::Entity<crate::text_field::view::FieldView>,
    )>,
    /// The focus of the field where it is typed.
    page_name_focus: Option<FocusHandle>,
    /// The panel edge being dragged.
    resize: Option<panels::Resize>,
    /// Where a press with the text tool started, in page coordinates.
    text_press: Option<(f64, f64)>,
    /// Layout used for the caret, selection and live measurement.
    text_ctx: RefCell<designer_render::RenderContext>,
    /// The open font picker.
    font_picker: Option<font_view::FontPicker>,
    /// The fonts that show the names in the picker.
    font_previews: font_view::Previews,
    /// The open color palette.
    picker: Option<color_view::Picker>,
    /// Room left between arranged layers, and its field.
    arrange_gap: f64,
    arrange_field: Option<designer_ui::Entity<crate::text_field::view::FieldView>>,
    /// Fields for the numbers of shadows and blurs.
    effect_fields: effects_view::EffectFields,
    /// What the drag preview was worked out from, if its layers may be moved
    /// in it directly.
    drag_base: Option<DragBase>,
    /// The online font catalogs, loaded on first use.
    catalogs: [font_view::Catalog; 2],
    /// Catalog family being downloaded.
    font_download: Option<String>,
    /// The open projects. The fields that describe a document belong to the
    /// one shown.
    projects: projects::Projects,
    session: Session,
    /// The uncommitted result of the drag in progress, shown instead of the
    /// session document.
    preview: Option<Document>,
    drag: Option<Drag>,
    /// Where the pointer took the canvas drag since the last frame. The
    /// result is worked out once per frame, not on every mouse event.
    dragged_to: Option<(f64, f64)>,
    pen: crate::path_edit::Draft,
    path_edit: Option<path_view::Editing>,
    /// Last pointer position of the pan drag in progress, in window pixels.
    pan: Option<(f32, f32)>,
    space_held: bool,
    /// Whether letting go of it plays the animation: it moved nothing.
    space_plays: bool,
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
    status: Option<Notice>,
    /// Which notice has a timer already, and where it is painted.
    notice_waits: Option<Instant>,
    notice_area: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    importing: import_view::Importing,
    /// The fonts of the documents that were imported.
    font_searches: Vec<font_search::FontSearch>,
    font_search_id: u64,
    font_menu: Option<font_search::FontMenu>,
    /// The family drawn in place of one that is not there.
    fallback_font: Option<String>,
    recent_documents: Vec<PathBuf>,
    /// The place of this window among the others.
    desktop: workspaces::Desktop,
    /// What is known of the recent documents, for their miniatures.
    thumbnails: HashMap<PathBuf, thumbnails::Recent>,
    /// Miniature of the open document, while the documents are shown.
    current_thumbnail: Option<std::sync::Arc<thumbnails::Thumbnail>>,
    item_focus: RefCell<HashMap<FocusItem, FocusHandle>>,
    /// Scroll position of the virtualized layer list.
    layers_scroll: designer_ui::UniformListScrollHandle,
    /// Focus of the layer list itself, which keeps its keyboard context when
    /// the focused row scrolls out of the virtualized list.
    layers_focus: FocusHandle,
    layer_search: layer_search::LayerSearch,
    recovery: RecoveryStore,
    recovery_queue: VecDeque<Orphan>,
    autosave_clock: AutosaveClock,
    exporting: export_view::Exporting,
    autosave_in_flight: bool,
    recovery_clear_pending: bool,
    close_after_autosave: bool,
    close_approved: bool,
    window_title: String,
    page: PageId,
    /// The selected layer, or the main one of several.
    selection: Option<NodeId>,
    others: selection_view::Others,
    selection_box: Option<selection_view::SelectionBox>,
    /// What the drag of layers in progress lines up with.
    dragged: transform_view::Dragged,
    /// The handle of the selection under the pointer.
    hovered_handle: Option<transform_view::Grip>,
    row_drag: Option<selection_view::RowDrag>,
    /// Layers whose content is hidden in the tree.
    folded: std::collections::HashSet<NodeId>,
    pages_scroll: designer_ui::ScrollHandle,
    page_drag: Option<pages_view::PageDrag>,
    /// The page menu: its page, if any, and where it is open.
    page_menu: Option<(Option<PageId>, Point<Pixels>)>,
    /// The canvas color field of a page, while no layer is selected.
    canvas_field: Option<(
        PageId,
        designer_ui::Entity<crate::text_field::view::FieldView>,
    )>,
    /// Where the layer menu is open, in window coordinates.
    layer_menu: Option<Point<Pixels>>,
    /// The focus of a menu opened with the keyboard.
    menu_focus: FocusHandle,
    screen: Screen,
    /// No document is open: only the documents window is offered.
    home: bool,
    /// The window floating over the project.
    dialog: Option<Dialog>,
    /// When it came in; in the future while the start screen leaves.
    dialog_since: Instant,
    dialog_leaving: Option<(Dialog, Instant)>,
    dialog_focus: FocusHandle,
    settings_tab: SettingsTab,
    /// Whether the menu under the document's name is open.
    file_menu: bool,
    recolor: Option<header::Recolor>,
    mode_slide: Option<header::ModeSlide>,
    /// Where the tool bar rests over the canvas.
    toolbar: ToolbarPlace,
    /// Layers keep their proportions when they change size.
    proportional: bool,
    bar_drag: Option<floating::BarDrag>,
    bar_drop: Option<floating::BarDrop>,
    /// The interaction whose details are shown.
    interaction: Option<prototype_view::InteractionKey>,
    /// Left edge and width of the ruler while the playhead is dragged.
    playhead_drag: Option<(f32, f32)>,
    /// Whether the prototype is being tried: then the canvas answers as the
    /// design would, and nothing is chosen.
    testing: bool,
    /// Where the zoom was left, or in the corner that is free.
    zoom_at: Option<(f32, f32)>,
    zoom_drag: Option<floating::ZoomDrag>,
    tool: Tool,
    animation: crate::timeline::Timeline,
    prototype_preview: PrototypePreview,
    accent: Accent,
    dark: bool,
    narrow_panel: NarrowPanel,
    canvas: Rc<RefCell<CanvasHost>>,
    splash: splash::Splash,
    /// Whether the start screen has been drawn; its entrance starts then.
    splash_drawn: bool,
    focus: FocusHandle,
    accessibility_sender: tokio::sync::mpsc::UnboundedSender<ActionRequest>,
}

impl Shell {
    /// Create the shell of a window with what it starts with. A plain launch
    /// opens the workspace used last, with the documents window over it.
    pub fn new(
        start: Start,
        windows: &Windows,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let desktop = workspaces::Desktop::new(windows, &start, window, cx);
        let first = matches!(start, Start::Launch(_));
        let options = &match &start {
            Start::Launch(options) => LaunchOptions::clone(options),
            _ => LaunchOptions::default(),
        };
        let data_dir = designer_engine::identity::data_dir();
        let recovery = RecoveryStore::new(&data_dir);
        // Only one window asks about what was left.
        let recovery_queue = if first {
            recovery.orphans().into()
        } else {
            VecDeque::new()
        };
        let mut preferences =
            designer_engine::preferences::Preferences::load(&designer_engine::identity::data_dir());
        let dark = if options.light {
            false
        } else {
            preferences.preferences.theme != designer_engine::preferences::Theme::Light
        };
        let accent = preferences.preferences.accent;
        designer_engine::language::set(preferences.preferences.language);
        let screen = options
            .screen
            .unwrap_or(if preferences.preferences.timeline_open {
                Screen::Animate
            } else {
                Screen::Design
            });
        let mut home = false;
        let mut status = preferences
            .problem
            .as_ref()
            .map(|error| Notice::lasting(strings::preferences_load_failed(error)))
            .or_else(|| desktop.problem().map(Notice::lasting));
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
                status = Some(Notice::lasting(strings::open_failed(path, &error)));
                Session::new(Document::empty(strings::untitled()))
            }),
            // Its files are opened below.
            None if !first || (options.plain() && windows.last().is_some()) => {
                home = true;
                Session::new(Document::empty(strings::untitled()))
            }
            None if options.plain() => {
                // Skip documents that moved or that another window has open.
                let last = preferences
                    .preferences
                    .recent
                    .iter()
                    .find_map(|path| Session::open(path).ok());
                home = last.is_none();
                last.unwrap_or_else(|| Session::new(Document::empty(strings::untitled())))
            }
            None => Session::new(sample_document()),
        };
        let dialog = options
            .dialog
            .or((first && options.plain()).then_some(Dialog::Documents));
        crate::text_measurer::register(&mut session);
        if let Some(path) = session.path() {
            preferences.preferences.remember(path);
            if let Err(error) = preferences.preferences.save(&data_dir) {
                status = Some(Notice::lasting(strings::preferences_save_failed(&error)));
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
        Self::prepare_canvas(window, cx);
        cx.observe_keystrokes(|this, _, _, cx| this.leave_splash(cx))
            .detach();
        let hue = theme::Palette::new(
            preferences.preferences.accent,
            Screen::Design,
            preferences.preferences.theme == designer_engine::preferences::Theme::Dark,
        );
        let layer_search = layer_search::LayerSearch::new(hue, window, cx);
        let mut shell = Self {
            splash: if benchmark.is_some() || !first {
                splash::Splash::Gone
            } else {
                splash::Splash::Shown(Instant::now())
            },
            splash_drawn: false,
            benchmark,
            projects: projects::Projects::new(preferences.preferences.project_bar),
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
            wheel: wheel_view::WheelState::new(preferences.preferences.wheel.clone()),
            interface: preferences.preferences.interface,
            interface_menu: false,
            shelf: arrangements_view::Shelf {
                kept: preferences.preferences.kept_arrangements.0.clone(),
                ..Default::default()
            },
            interface_since: None,
            crash: (first && options.benchmark.is_none())
                .then(crate::crash::left)
                .flatten()
                .map(crash_view::CrashNotice::new),
            all_pages: None,
            strip_scroll: designer_ui::ScrollHandle::new(),
            strip_page: Cell::new(None),
            page_card: false,
            beside: beside_view::Beside::default(),
            focused: focus_view::Focused::default(),
            pieces: pieces::Pieces::new(
                preferences.preferences.arrangements.clone(),
                preferences.preferences.mine.clone(),
            ),
            text_edit: None,
            text_focus: cx.focus_handle(),
            renaming_page: None,
            page_name_focus: None,
            resize: None,
            text_press: None,
            text_ctx: RefCell::default(),
            font_picker: None,
            font_previews: Default::default(),
            picker: None,
            arrange_gap: arrange_view::DEFAULT_GAP,
            arrange_field: None,
            effect_fields: Default::default(),
            drag_base: None,
            catalogs: Default::default(),
            font_download: None,
            preview: None,
            drag: None,
            dragged_to: None,
            pen: crate::path_edit::Draft::default(),
            path_edit: None,
            pan: None,
            space_held: false,
            space_plays: false,
            prompt_pending: false,
            a11y_focus: A11yNodeId(0),
            a11y_cache: None,
            a11y_inputs: None,
            generation: 0,
            view_epoch: 0,
            status,
            importing: Default::default(),
            font_searches: Vec::new(),
            font_search_id: 0,
            font_menu: None,
            fallback_font: None,
            recent_documents: preferences.preferences.recent.clone(),
            desktop,
            thumbnails: HashMap::new(),
            current_thumbnail: None,
            item_focus: RefCell::new(HashMap::new()),
            layers_scroll: designer_ui::UniformListScrollHandle::new(),
            layers_focus: cx.focus_handle(),
            layer_search,
            recovery,
            recovery_queue,
            autosave_clock: AutosaveClock::default(),
            exporting: export_view::Exporting::new(dialog == Some(Dialog::Export)),
            autosave_in_flight: false,
            recovery_clear_pending: false,
            close_after_autosave: false,
            close_approved: false,
            window_title: String::new(),
            page,
            selection,
            others: Default::default(),
            selection_box: None,
            dragged: transform_view::Dragged::default(),
            hovered_handle: None,
            row_drag: None,
            folded: Default::default(),
            pages_scroll: designer_ui::ScrollHandle::new(),
            page_drag: None,
            page_menu: None,
            canvas_field: None,
            layer_menu: None,
            menu_focus: cx.focus_handle(),
            screen,
            home,
            dialog,
            dialog_since: Instant::now(),
            dialog_leaving: None,
            dialog_focus: cx.focus_handle(),
            settings_tab: SettingsTab::Appearance,
            file_menu: false,
            recolor: None,
            mode_slide: None,
            toolbar: preferences.preferences.toolbar,
            proportional: preferences.preferences.proportional,
            bar_drag: None,
            bar_drop: None,
            interaction: None,
            playhead_drag: None,
            testing: false,
            notice_waits: None,
            notice_area: Default::default(),
            zoom_at: preferences.preferences.zoom,
            zoom_drag: None,
            tool: Tool::Move,
            animation: crate::timeline::Timeline::default(),
            prototype_preview,
            accent,
            dark,
            narrow_panel: options.panel,
            canvas: Rc::new(RefCell::new(CanvasHost::new())),
            focus: cx.focus_handle(),
            accessibility_sender,
        };
        cx.spawn_in(window, async move |this, cx| {
            loop {
                // The executor of the interface has no Tokio runtime; use its own timer.
                cx.background_executor().timer(AUTOSAVE_POLL_INTERVAL).await;
                if this
                    .update_in(cx, |this, window, cx| {
                        this.autosave_projects(window, cx);
                        this.keep_workspace(window);
                        this.rest_exporter(cx);
                        this.note_doing();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        match start {
            Start::Launch(_) if shell.home => {
                if let Some(last) = windows.last() {
                    shell.reopen(last.files, last.active, window, cx);
                }
                shell.dialog = Some(Dialog::Documents);
            }
            Start::Launch(_) => {}
            Start::Workspace(workspace) => {
                if !shell.reopen(workspace.files, workspace.active, window, cx) {
                    shell.dialog = Some(Dialog::Documents);
                }
            }
            Start::Blank => shell.dialog = Some(Dialog::Documents),
            Start::Project { from, project } => shell.ask_for_project(from, project),
        }
        cx.defer_in(window, |this, window, cx| {
            if let Some(dialog) = this.dialog {
                this.show_dialog(dialog, window, cx);
            }
            this.offer_next_recovery(window, cx);
        });
        if let Some(options) = &options.benchmark
            && shell.benchmark.is_some()
        {
            shell
                .canvas
                .borrow_mut()
                .start_benchmark(options.frames, options.zoom);
        }
        shell
    }

    /// Whether a window floats over the project.
    pub fn has_dialog(&self) -> bool {
        self.dialog.is_some()
    }

    /// Focus handle of the shell root, focused when the window opens.
    pub fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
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
        self.touch();
        cx.notify();
    }

    /// Note that the canvas content or the selection changed.
    fn touch(&mut self) {
        self.register_document_fonts();
        self.easing_draft = None;
        let is_path = self
            .selection
            .and_then(|id| self.current_page()?.node(id))
            .is_some_and(|n| matches!(n.kind, NodeKind::Path { .. }));
        self.animation.channel = self.animation.channel.for_selection(is_path);
        self.validate_path_edit();
        self.generation += 1;
    }

    /// Name of the document: its file's, without the extension.
    fn document_name(&self) -> String {
        projects::name_of(&self.session)
    }

    fn title(&self) -> String {
        let mark = if self.session.is_dirty() { " •" } else { "" };
        format!("{}{mark}", self.document_name())
    }

    /// Text of the window's title bar.
    fn full_title(&self) -> String {
        let project = (!self.home).then(|| self.title());
        let parts = [project, self.desktop.name()];
        let mut title = String::new();
        for part in parts.into_iter().flatten() {
            title.push_str(&part);
            title.push_str(" — ");
        }
        title + strings::APP_NAME
    }

    /// Change the mode, moving the colors and the switcher to it.
    fn set_mode(&mut self, screen: Screen) {
        if self.screen == screen {
            return;
        }
        self.recolor(false);
        self.mode_slide = Some(header::ModeSlide {
            from: self.screen,
            since: Instant::now(),
        });
        self.screen = screen;
        if self.interface == Interface::ByHand {
            // The panels of each mode leave another room.
            self.canvas.borrow_mut().glide();
        }
        if screen != Screen::Animate {
            // The other modes show the base values, not a moment.
            self.animation.pause();
        }
        self.testing = false;
        if screen == Screen::Preview {
            self.tool = Tool::Move;
        }
    }

    /// Leave the state without a document.
    fn leave_home(&mut self) {
        if std::mem::take(&mut self.home) {
            self.dismiss_dialog();
        }
    }

    fn handle_mcp_request(
        &mut self,
        request: SessionRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> SessionReply {
        let replace_document = matches!(
            &request,
            SessionRequest::NewDocument { .. } | SessionRequest::ImportFigmaJson { .. }
        );
        let changes_session = !matches!(
            &request,
            SessionRequest::ReadDocument
                | SessionRequest::ListProjects
                | SessionRequest::DescribeCapabilities
                | SessionRequest::RenderSnapshot { .. }
        );
        if changes_session
            && (self.drag.is_some() || self.selection_box.is_some() || self.prompt_pending)
        {
            return SessionReply::Error {
                error: concat!(
                    "the editor is busy with a canvas drag or unsaved-changes prompt; ",
                    "finish it before retrying"
                )
                .into(),
            };
        }
        let request = match self.project_request(request, window, cx) {
            Ok(Ok(mut result)) => {
                self.name_project(&mut result);
                return SessionReply::Ok { result };
            }
            Ok(Err(error)) => return SessionReply::Error { error },
            Err(request) => request,
        };
        match execute_session_request(&mut self.session, request) {
            Ok(mut result) => {
                if changes_session {
                    if replace_document {
                        self.page = self
                            .session
                            .document()
                            .pages
                            .first()
                            .map_or(PageId(0), |page| page.id);
                        self.selection = None;
                        self.folded.clear();
                        self.end_layer_search(cx);
                        self.animation = crate::timeline::Timeline::default();
                        self.set_mode(Screen::Design);
                    }
                    self.status = Some(strings::mcp_updated().into());
                    if replace_document {
                        let document = self.session.document().clone();
                        let project = Some(self.projects.current());
                        self.look_for_fonts(&document, project, cx);
                    }
                    self.leave_home();
                    self.settle(cx);
                    if self.dialog == Some(Dialog::Documents) {
                        self.load_thumbnails(cx);
                    }
                }
                self.name_project(&mut result);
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
        if request.target_node.0 == A11Y_LAYER_SEARCH {
            return self.layer_search_accessibility(&request, window, cx);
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
                self.begin(Pending::New, window, cx);
                return;
            }
            A11Y_OPEN => {
                self.begin(Pending::Open, window, cx);
                return;
            }
            A11Y_PROJECT_ADD => {
                self.begin(Pending::New, window, cx);
                return;
            }
            A11Y_SAVE => {
                self.save(&Save, window, cx);
                return;
            }
            A11Y_DOCUMENTS => {
                self.show_dialog(Dialog::Documents, window, cx);
                return;
            }
            A11Y_SETTINGS => {
                self.show_dialog(Dialog::Settings, window, cx);
                return;
            }
            A11Y_IMPORT => {
                self.show_dialog(Dialog::Import, window, cx);
                return;
            }
            A11Y_CLOSE => {
                self.close_dialog(window, cx);
                return;
            }
            A11Y_SAVE_AS => {
                self.save_as(window, cx);
                return;
            }
            A11Y_SAMPLE => {
                self.begin(Pending::Sample, window, cx);
                return;
            }
            A11Y_LAYER_KIND_BASE..=A11Y_LAYER_KIND_LAST => {
                let kind = crate::layers::Kind::ALL[(target - A11Y_LAYER_KIND_BASE) as usize];
                self.toggle_layer_kind(kind, cx);
                return;
            }
            A11Y_FOLD_ALL => {
                self.toggle_fold_all(cx);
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
                self.open_import(window, cx);
                return;
            }
            A11Y_IMPORT_APPLY => {
                self.apply_import(window, cx);
                return;
            }
            A11Y_EXPORT => {
                self.show_export(&Export, window, cx);
                return;
            }
            A11Y_EXPORT_GO => {
                self.export_files(window, cx);
                return;
            }
            A11Y_EXPORT_BASE..=A11Y_EXPORT_LAST => {
                self.choose_export((target - A11Y_EXPORT_BASE) as usize, cx);
                return;
            }
            A11Y_FILM_BASE..=A11Y_FILM_LAST => {
                self.choose_film_at((target - A11Y_FILM_BASE) as usize, cx);
                return;
            }
            A11Y_THEME => {
                self.toggle_theme(&ToggleTheme, window, cx);
                return;
            }
            A11Y_LANGUAGE_BASE..=A11Y_LANGUAGE_LAST => {
                let language = Language::ALL[(target - A11Y_LANGUAGE_BASE) as usize];
                self.set_language(language, window, cx);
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
        if let Some(id) = target.checked_sub(A11Y_PROJECT_CLOSE_BASE) {
            self.close_project(projects::ProjectId(id), window, cx);
            return;
        }
        if let Some(id) = target.checked_sub(A11Y_PROJECT_BASE) {
            self.settled(window, cx, move |this, window, cx| {
                this.activate_project(projects::ProjectId(id), window, cx);
            });
            return;
        }
        // The position of the target in a range of identities.
        let within = |base: u64, len: usize| {
            target
                .checked_sub(base)
                .map(|index| index as usize)
                .filter(|index| *index < len)
        };
        if let Some(index) = within(A11Y_PIECE_BASE, PanelKind::LISTED.len()) {
            self.toggle_piece(PanelKind::LISTED[index], cx);
        } else if let Some(index) = within(A11Y_TAB_BASE, PanelKind::LISTED.len()) {
            self.show_tab(PanelKind::LISTED[index], cx);
            self.focus_tab(PanelKind::LISTED[index], window, cx);
        } else if let Some(index) = within(A11Y_ACCENT_BASE, Accent::ALL.len()) {
            self.set_accent(Accent::ALL[index], cx);
            self.save_preferences(window);
        } else if let Some(index) = within(A11Y_INTERFACE_BASE, Interface::ALL.len()) {
            self.a11y_focus = A11yNodeId(target);
            self.choose_interface(Interface::ALL[index], cx);
        } else if let Some(index) = within(A11Y_TASK_BASE, Screen::ALL.len()) {
            self.begin(Pending::Task(Screen::ALL[index]), window, cx);
        } else if target == A11Y_WORKSPACE_NEW {
            self.new_window(&NewWindow, window, cx);
        } else if let Some(index) = within(A11Y_WORKSPACE_BASE, MAX_WORKSPACES) {
            let id = self.workspace_cards().get(index).map(workspaces::Card::id);
            if let Some(id) = id {
                self.open_workspace(id, window, cx);
            }
        } else if let Some(index) = within(A11Y_RECENT_BASE, self.recent_documents.len()) {
            self.begin(Pending::Recent(index), window, cx);
        } else if (A11Y_NAV_BASE..A11Y_NAV_BASE + Screen::ALL.len() as u64).contains(&target) {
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
            match request.action {
                A11yAction::Collapse => self.set_folded(id, true, cx),
                A11yAction::Expand => self.set_folded(id, false, cx),
                _ => self.select_layer(id, cx),
            }
        }
    }

    fn accessibility_snapshot(&self, window: &Window) -> A11ySnapshot<'_> {
        let bounds = window.bounds();
        A11ySnapshot {
            dark: self.dark,
            proportional: self.proportional,
            pieces: self.pieces_told(),
            tabs: self.tabs_told(),
            dialog: self.dialog,
            can_close: self.can_close_dialog(),
            export: (self.dialog == Some(Dialog::Export)).then(|| self.export_told()),
            accent: self.accent,
            interface: self.interface,
            workspaces: if self.dialog == Some(Dialog::Documents) {
                let cards = self.workspace_cards();
                (cards.iter().take(MAX_WORKSPACES))
                    .map(workspaces::Card::label)
                    .collect()
            } else {
                Vec::new()
            },
            recent: self
                .recent_documents
                .iter()
                .map(|path| {
                    path.file_stem().map_or_else(
                        || path.display().to_string(),
                        |name| name.to_string_lossy().into_owned(),
                    )
                })
                .collect(),
            projects: {
                let current = self.projects.current();
                let named = |tab: projects::Tab| {
                    let mark = if tab.dirty {
                        strings::unsaved_mark()
                    } else {
                        ""
                    };
                    (tab.id.0, format!("{}{mark}", tab.name), tab.id == current)
                };
                self.tabs().into_iter().map(named).collect()
            },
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
            narrow: layout_mode(self.free_area(window).2) == LayoutMode::Narrow,
            panel: self.narrow_panel,
            prototype_state: self.prototype_preview.state(),
            can_import: self.importing.is_ready(),
            import_summary: self.import_told(),
            focus: self.a11y_focus,
            zoom: self.canvas.borrow().zoom(),
            screen: self.screen,
            tool: self.tool,
            selection: self.selection,
            others: self.selected_nodes().into_iter().skip(1).collect(),
            folded: self.folded.clone(),
            filter: self.layer_search.filter.clone(),
            search: self.layer_search.text.clone(),
            page: self.current_page(),
            can_undo: self.session.can_undo(),
            can_redo: self.session.can_redo(),
            status: self.status.as_ref().map(|status| status.to_string()),
            title: self.full_title(),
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
        // A drag changes it on every frame; its result is described at the end.
        if self.preview.is_some()
            && (self.drag.is_some() || self.scrub.is_some())
            && self.a11y_cache.is_some()
        {
            return;
        }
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
        self.selection_box = None;
        self.prune_selection();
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

    /// Whether the document is out of reach: a window is over it, or there is
    /// none.
    fn covered(&self) -> bool {
        self.home || self.dialog.is_some()
    }

    fn undo(&mut self, _: &Undo, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered() {
            return;
        }
        // Typing in progress becomes one step first, so undo removes it.
        self.finish_text_edit(Some(window), cx);
        self.a11y_focus = A11yNodeId(A11Y_UNDO);
        if self.session.undo() {
            self.fonts_follow();
            self.status = None;
            self.refresh_path_edit();
        }
        self.settle(cx);
    }

    fn redo(&mut self, _: &Redo, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered() {
            return;
        }
        self.finish_text_edit(Some(window), cx);
        self.a11y_focus = A11yNodeId(A11Y_REDO);
        if self.session.redo() {
            self.fonts_follow();
            self.status = None;
            self.refresh_path_edit();
        }
        self.settle(cx);
    }

    fn delete_selection(&mut self, _: &DeleteSelection, _: &mut Window, cx: &mut Context<Self>) {
        if self.covered() || self.path_delete(cx) {
            return;
        }
        self.a11y_focus = A11yNodeId(A11Y_DELETE);
        self.delete_layers(cx);
    }

    fn cancel(&mut self, _: &Cancel, window: &mut Window, cx: &mut Context<Self>) {
        if self.layer_menu.is_some() && self.menu_focus.contains_focused(window, cx) {
            self.focus_selected_row(window, cx);
        }
        if let Some((kind, _)) = self.pieces.tab_menu {
            self.focus_tab(kind, window, cx);
        }
        self.leave_kept_name(cx);
        if std::mem::take(&mut self.file_menu)
            || self.layer_menu.take().is_some()
            || self.page_menu.take().is_some()
            || self.projects.menu.take().is_some()
            || self.pieces.tab_menu.take().is_some()
            || self.shelf.menu.take().is_some()
            || self.cancel_tab_drag()
            || self.cancel_list_drag()
            || self.bar_drag.take().is_some()
            || self.zoom_drag.take().is_some()
            || self.cancel_turn()
            || std::mem::take(&mut self.interface_menu)
            || self.all_pages.take().is_some()
            || self.cancel_piece()
            || self.cancel_carry()
            || std::mem::take(&mut self.pieces.menu)
            || self.font_menu.take().is_some()
            || self.cancel_weight()
            || self.close_beside()
        {
            cx.notify();
            return;
        }
        if self.dialog.is_some() {
            self.close_dialog(window, cx);
            return;
        }
        if self.cancel_pick(window, cx) || self.scrub_cancel(cx) {
            return;
        }
        if self.testing {
            return self.set_testing(false, cx);
        }
        if self.path_edit.is_some() || !self.pen.anchors.is_empty() {
            self.discard_paths();
            self.redraw(cx);
            return;
        }
        if self.cancel_selection_box() {
            self.redraw(cx);
            return;
        }
        if self.drag.take().is_none() && !self.focus_out() {
            self.selection = None;
            self.page_card = false;
        }
        self.preview = None;
        self.redraw(cx);
    }

    fn save(&mut self, _: &Save, window: &mut Window, cx: &mut Context<Self>) {
        self.save_and(None, window, cx);
    }

    /// Save the project shown and then, if it was saved, do something else.
    fn save_and(
        &mut self,
        then: Option<projects::Then>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.home {
            return;
        }
        match self.session.save() {
            Ok(true) => {
                self.status = Some(strings::saved(self.session.path()).into());
                self.request_recovery_clear();
                if let Some(path) = self.session.path().map(Path::to_owned) {
                    self.remember_document(&path);
                }
                if let Some(then) = then {
                    then(self, window, cx);
                }
            }
            Ok(false) => return self.save_as_and(then, window, cx),
            Err(error) => self.status = Some(Notice::lasting(strings::save_failed(&error))),
        }
        cx.notify();
    }

    fn save_as_action(&mut self, _: &SaveAs, window: &mut Window, cx: &mut Context<Self>) {
        self.save_as(window, cx);
    }

    fn save_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_as_and(None, window, cx);
    }

    fn save_as_and(
        &mut self,
        then: Option<projects::Then>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.home {
            return;
        }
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
        // Another project may be shown by the time a file is chosen.
        let project = self.projects.current();
        cx.spawn_in(window, async move |this, cx| {
            let result = chosen.await;
            this.update_in(cx, |this, window, cx| {
                let path = match result {
                    Ok(Ok(Some(path))) => with_extension(path),
                    Ok(Ok(None)) | Err(_) => return,
                    Ok(Err(error)) => {
                        this.status = Some(Notice::lasting(strings::dialog_failed(&error)));
                        return cx.notify();
                    }
                };
                let saved = this.on_project(project, |this| match this.session.save_as(&path) {
                    Ok(()) => {
                        this.request_recovery_clear();
                        this.remember_document(&path);
                        this.status = Some(strings::saved(Some(&path)).into());
                        true
                    }
                    Err(error) => {
                        this.status = Some(Notice::lasting(strings::save_failed(&error)));
                        false
                    }
                });
                if let (Some(true), Some(then)) = (saved, then) {
                    then(this, window, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn open_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = chosen.await;
            this.update_in(cx, |this, window, cx| match result {
                Ok(Ok(Some(paths))) => {
                    for path in paths {
                        this.open_path(&path, window, cx);
                    }
                }
                Ok(Ok(None)) | Err(_) => {}
                Ok(Err(error)) => {
                    this.status = Some(Notice::lasting(strings::dialog_failed(&error)));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Choose PNG or JPEG files and insert them centered in the view.
    pub(crate) fn insert_image_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.covered() || !self.screen.edits() {
            return;
        }
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(strings::insert_image_confirm().into()),
        });
        let project = self.projects.current();
        cx.spawn_in(window, async move |this, cx| {
            let result = chosen.await;
            this.update_in(cx, |this, window, cx| match result {
                Ok(Ok(Some(paths))) => {
                    // The project they were chosen for.
                    this.activate_project(project, window, cx);
                    if this.projects.current() == project {
                        this.insert_images(paths, None, cx);
                    }
                }
                Ok(Ok(None)) | Err(_) => {}
                Ok(Err(error)) => {
                    this.status = Some(Notice::lasting(strings::dialog_failed(&error)));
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
        if self.covered() || !self.screen.edits() {
            return;
        }
        let mut status = None;
        let mut images = Vec::new();
        for path in &paths {
            if !image_insert::is_image_path(path) {
                status = Some(strings::not_an_image().to_owned());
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

    /// Open a file in a tab of its own, or go to the one it already has.
    fn open_path(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.project_at(path).filter(|_| !self.home) {
            self.activate_project(id, window, cx);
            return;
        }
        if self.show_elsewhere(path) {
            return;
        }
        match Session::open(path) {
            Ok(session) => {
                self.show_document(session, window, cx);
                self.remember_document(path);
            }
            // The open projects stay as they are.
            Err(error) => {
                self.status = Some(Notice::lasting(strings::open_failed(path, &error)));
                cx.notify();
            }
        }
    }

    /// Open something once what is being typed is in its document.
    fn begin(&mut self, pending: Pending, window: &mut Window, cx: &mut Context<Self>) {
        if self.prompt_pending {
            return;
        }
        self.settled(window, cx, move |this, window, cx| match pending {
            Pending::New => {
                let session = Session::new(Document::empty(strings::untitled()));
                this.add_project(session, window, cx);
            }
            Pending::Task(mode) => this.start_task(mode, window, cx),
            Pending::Recent(index) => {
                if let Some(path) = this.recent_documents.get(index).cloned() {
                    this.open_path(&path, window, cx);
                }
            }
            Pending::Sample => {
                this.show_document(Session::new(sample_document()), window, cx);
            }
            Pending::Open => this.open_dialog(window, cx),
        });
    }

    /// Give the canvas a GPU, once there is one.
    fn prepare_canvas(window: &Window, cx: &mut Context<Self>) {
        let gpu = crate::engine::prepare_gpu(window, cx);
        cx.spawn(async move |this, cx| {
            let gpu = gpu.await;
            let _ = this.update(cx, |this, cx| {
                // The start screen leaves by itself once it sees this.
                this.canvas.borrow_mut().set_gpu(gpu);
                cx.notify();
            });
        })
        .detach();
    }

    fn new_document(&mut self, _: &NewDocument, window: &mut Window, cx: &mut Context<Self>) {
        self.begin(Pending::New, window, cx);
    }

    fn open(&mut self, _: &Open, window: &mut Window, cx: &mut Context<Self>) {
        self.begin(Pending::Open, window, cx);
    }

    fn next_project(&mut self, _: &NextProject, window: &mut Window, cx: &mut Context<Self>) {
        self.step_project(1, window, cx);
    }

    fn previous_project(
        &mut self,
        _: &PreviousProject,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.step_project(-1, window, cx);
    }

    fn close_current(&mut self, _: &CloseProject, window: &mut Window, cx: &mut Context<Self>) {
        if !self.covered() {
            self.close_project(self.projects.current(), window, cx);
        }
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
        if self.editing_text() || self.covered() {
            return;
        }
        if self.focus.is_focused(window) && event.keystroke.key == "enter" {
            let text = self.selection.filter(|id| {
                self.current_page()
                    .and_then(|p| p.node(*id))
                    .is_some_and(|n| matches!(n.kind, NodeKind::Text { .. }))
            });
            if let Some(id) = text
                && self.screen.edits()
                && self.edit_text_node(id, window, cx)
            {
                return;
            }
            self.path_enter(cx);
            return;
        }
        self.space_held = event.keystroke.key == "space" && !event.keystroke.modifiers.modified();
    }

    /// When animating, space plays wherever the focus is, and enter is what
    /// presses a button. It waits for the release, as holding it moves the
    /// canvas.
    fn play_with_space(&mut self, _: &PlayAnimation, _: &mut Window, cx: &mut Context<Self>) {
        let menu = self.file_menu
            || self.layer_menu.is_some()
            || self.page_menu.is_some()
            || self.projects.menu.is_some()
            || self.pieces.tab_menu.is_some()
            || self.pieces.menu
            || self.shelf.menu.is_some()
            || self.interface_menu
            || self.all_pages.is_some()
            || self.font_menu.is_some();
        if self.screen != Screen::Animate || self.covered() || self.editing_text() || menu {
            cx.propagate();
            return;
        }
        // The key repeats while it is down.
        if !self.space_held {
            self.space_held = true;
            self.space_plays = true;
        }
    }

    fn release_space(&mut self, event: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "space" {
            self.space_held = false;
            let plays = std::mem::take(&mut self.space_plays) && self.screen == Screen::Animate;
            let page = self.current_page().filter(|_| plays);
            if page.is_some_and(|page| timeline_view::has_tracks(&page.animation)) {
                self.play_animation(cx);
            }
        }
    }

    fn pointer(&self, position: Point<Pixels>) -> Option<(f64, f64)> {
        self.canvas
            .borrow()
            .page_point(f32::from(position.x), f32::from(position.y))
    }

    fn pointer_operations(&self, point: (f64, f64), finished: bool) -> Option<Vec<Operation>> {
        match self.drag? {
            Drag::Create { start } => drawn_operations(
                start,
                point,
                finished,
                self.tool,
                self.page,
                self.session.document().next_node_id,
            ),
            _ => self.dragged_operations(point),
        }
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
            self.status = Some(strings::preview_select_node().into());
            cx.notify();
            return;
        };
        let Some(page) = self.session.document().page(self.page).cloned() else {
            return;
        };
        if page.node(node_id).is_none() {
            self.selection = None;
            self.status = Some(strings::preview_select_node().into());
            cx.notify();
            return;
        }
        if page.prototype.states.len() >= MAX_PROTOTYPE_STATES {
            self.status = Some(strings::prototype_state_limit().into());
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
            self.status = Some(strings::prototype_state_limit().into());
            cx.notify();
            return;
        };
        if page
            .prototype
            .transition(node_id, INITIAL_STATE, trigger)
            .is_some()
        {
            self.status = Some(strings::prototype_trigger_exists().into());
            cx.notify();
            return;
        }
        let state = PrototypeStateId(id);
        let mut prototype = page.prototype.clone();
        let name = strings::state_name(trigger, id);
        prototype.states.push(PrototypeState {
            id: state,
            name,
            // It starts like the first one, to change this layer or others.
            overrides: Vec::new(),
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
                self.status = Some(strings::prototype_state_created().into());
                self.testing = false;
                self.reset_prototype_preview();
                if let Some(page) = self.session.document().page(self.page) {
                    self.prototype_preview.select_state(page, state);
                }
                self.redraw(cx);
            }
            Err(error) => {
                self.status = Some(Notice::lasting(strings::change_failed(&error)));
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
                self.status = Some(strings::prototype_state_removed().into());
                self.reset_prototype_preview();
                self.redraw(cx);
            }
            Err(error) => {
                self.status = Some(Notice::lasting(strings::change_failed(&error)));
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
        self.pieces.menu = false;
        self.font_menu = None;
        self.close_beside();
        if self.space_held {
            self.space_plays = false;
            self.pan = Some((f32::from(event.position.x), f32::from(event.position.y)));
            return;
        }
        if self.testing {
            let hit = self.preview_hit(event.position);
            if let Some(page) = self.session.document().page(self.page) {
                self.prototype_preview.pointer_down(page, hit);
            }
            return;
        }
        // What moves by itself stops to be touched.
        self.animation.pause();
        self.prototype_preview.stop();
        let Some(point) = self.pointer(event.position) else {
            return;
        };
        if self.text_mouse_down(point, event.modifiers.shift, window, cx) {
            return;
        }
        self.status = None;
        self.preview = None;
        self.page_card = false;
        // A state changes where things are and how they look, not what they
        // are.
        let designs = self.screen.edits();
        if designs && self.path_down(point, event.click_count, cx) {
            return;
        }
        if designs && self.tool == Tool::Move && event.click_count >= 2 {
            let text = self.staged().and_then(|page| {
                let node = page.node(self.hit(&page, point)?)?;
                matches!(node.kind, NodeKind::Text { .. }).then_some(node.id)
            });
            if let Some(id) = text
                && self.edit_text_node(id, window, cx)
            {
                return;
            }
        }
        self.drag = match self.tool {
            Tool::Move => self
                .press_handle(event)
                .or_else(|| self.press_layers(point, &event.modifiers, event.click_count >= 2)),
            Tool::Frame | Tool::Rectangle | Tool::Ellipse => Some(Drag::Create { start: point }),
            Tool::Text => {
                self.text_press = Some(point);
                None
            }
            Tool::Pen => None,
        };
        self.begin_drag();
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
        if self.testing {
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
        if self.hover_handle(event) {
            cx.notify();
        }
        if self.move_selection_box(event, cx) || self.drag.is_none() || !event.dragging() {
            return;
        }
        let Some(point) = self.pointer(event.position) else {
            return;
        };
        self.drag_instance(point);
        self.dragged.modifiers = event.modifiers;
        self.dragged_to = Some(point);
        cx.notify();
    }

    /// Show the result of the drags in progress for the latest pointer.
    fn preview_drags(&mut self) {
        self.preview_scrub();
        self.preview_pick();
        self.preview_carry();
        let Some(point) = self.dragged_to.take() else {
            return;
        };
        if self.drag.is_none() {
            return;
        }
        self.find_guides(point);
        let operations = self.pointer_operations(point, false);
        let moved = |operation: &Operation| match operation {
            Operation::SetBounds { node, .. } | Operation::SetRotation { node, .. } => Some(*node),
            _ => None,
        };
        let base = operations.as_ref().and_then(|operations| {
            let (moves, bounds): (Vec<_>, Vec<_>) = operations
                .iter()
                .partition(|operation| matches!(operation, Operation::MoveNode { .. }));
            let nodes: Option<Vec<_>> = bounds.into_iter().map(moved).collect();
            let mut pages = self.session.document().pages.iter();
            Some(DragBase {
                page: pages.find(|page| page.id == self.page)?.clone(),
                nodes: nodes?,
                moves: moves.into_iter().cloned().collect(),
            })
        });
        let same = match (&base, &self.drag_base) {
            (Some(new), Some(known)) => {
                new.page.is_same(&known.page)
                    && new.nodes == known.nodes
                    && new.moves == known.moves
            }
            _ => false,
        };
        // Moving the same layers a bit further needs no new transaction.
        let shifted = same
            && match (&mut self.preview, &operations, &base) {
                (Some(preview), Some(operations), Some(base)) => {
                    let bounds = &operations[..base.nodes.len()];
                    preview.shift(&crate::layers::rehomed(&base.page, bounds, &base.moves))
                }
                _ => false,
            };
        if !shifted {
            // An invalid preview is simply not shown; the commit reports it.
            self.preview = operations
                .and_then(|operations| self.session.document().transact(&operations).ok())
                .map(|(document, _)| document);
        }
        self.drag_base = base;
        self.touch();
    }

    fn canvas_mouse_up(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pan.take().is_some() || self.carrying() || self.pieces.drag.is_some() {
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
        if self.testing {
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
        if self.end_selection_box(cx) {
            return;
        }
        let Some(drag) = self.drag else {
            return;
        };
        self.dragged.modifiers = event.modifiers;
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
                Err(error) => self.status = Some(Notice::lasting(strings::change_failed(&error))),
            }
            if let Some(id) = self.selection {
                self.reveal_layer(id);
            }
        } else if let Drag::Move { node, .. } = drag {
            // A click on one of several selected layers keeps only that one.
            self.set_selected(vec![node]);
        }
        self.redraw(cx);
    }

    /// Take the whole instance when only a part of it is being dragged.
    fn drag_instance(&mut self, point: (f64, f64)) {
        let Some(Drag::Move { node, start }) = self.drag else {
            return;
        };
        let zoom = self.canvas.borrow().zoom().unwrap_or(1.0);
        if (point.0 - start.0).hypot(point.1 - start.1) * zoom < 3.0 {
            return;
        }
        let whole = self
            .session
            .document()
            .page(self.page)
            .and_then(|page| crate::layers::instance_of(page, node));
        if let Some(whole) = whole {
            self.set_selected(vec![whole]);
            self.drag = Some(Drag::Move { node: whole, start });
            self.begin_drag();
        }
    }

    fn select_screen(&mut self, screen: Screen, cx: &mut Context<Self>) {
        self.finish_text_edit(None, cx);
        self.discard_paths();
        self.a11y_focus = A11yNodeId(A11Y_NAV_BASE + screen.index() as u64);
        if screen == Screen::Preview {
            self.reset_prototype_preview();
        }
        self.drag = None;
        self.preview = None;
        self.set_mode(screen);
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
        self.set_selected(vec![id]);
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
        let look = |of: &designer_engine::preferences::Preferences| {
            (of.theme, of.accent, of.language, of.project_bar)
        };
        let before = look(&preferences);
        preferences.theme = if self.dark {
            designer_engine::preferences::Theme::Dark
        } else {
            designer_engine::preferences::Theme::Light
        };
        preferences.accent = self.accent;
        preferences.language = designer_engine::language::current();
        preferences.toolbar = self.toolbar;
        preferences.zoom = self.zoom_at;
        preferences.proportional = self.proportional;
        preferences.project_bar = self.projects.bar;
        preferences.timeline_open = self.screen == Screen::Animate;
        preferences.arrangements.clone_from(&self.pieces.all);
        let viewport = window.window_bounds().get_bounds().size;
        preferences.window_size = Some(designer_engine::preferences::WindowSize {
            width: f32::from(viewport.width),
            height: f32::from(viewport.height),
        });
        if let Err(error) = preferences.save(&data_dir) {
            self.status = Some(Notice::lasting(strings::preferences_save_failed(&error)));
        } else if look(&preferences) != before {
            self.desktop.look_changed();
        }
    }

    fn remember_document(&mut self, path: &Path) {
        let data_dir = designer_engine::identity::data_dir();
        let mut preferences =
            designer_engine::preferences::Preferences::load(&data_dir).preferences;
        preferences.remember(path);
        self.recent_documents.clone_from(&preferences.recent);
        if let Err(error) = preferences.save(&data_dir) {
            self.status = Some(Notice::lasting(strings::preferences_save_failed(&error)));
        }
    }

    fn request_recovery_clear(&mut self) {
        if self.autosave_in_flight {
            self.recovery_clear_pending = true;
            return;
        }
        if let Err(error) = self.recovery.clear() {
            self.status = Some(Notice::lasting(strings::recovery_failed(&error)));
        } else {
            self.autosave_clock.reset();
        }
    }

    /// Write the snapshot of a project, which is the one in the shell now, if
    /// it is due. Returns whether it is being written.
    fn autosave_recovery(
        &mut self,
        project: projects::ProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.session.is_dirty() {
            if self.autosave_in_flight || self.recovery.has_snapshot() {
                self.request_recovery_clear();
            }
            return false;
        }
        let now = Instant::now();
        let revision = self.session.revision();
        if self.autosave_in_flight || !self.autosave_clock.due(true, revision, now) {
            return false;
        }
        let target = match self.recovery.prepare() {
            Ok(target) => target,
            Err(error) => {
                self.autosave_clock.record(None, now);
                self.status = Some(Notice::lasting(strings::recovery_save_failed(&error)));
                cx.notify();
                return false;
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
                this.autosave_ended(project, result, window, cx);
            })
            .ok();
        })
        .detach();
        true
    }

    fn offer_next_recovery(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(orphan) = self.recovery_queue.pop_front() else {
            return;
        };
        let answer = if let Err(error) = &orphan.document {
            window.prompt(
                PromptLevel::Warning,
                strings::recovery_title(),
                Some(&strings::recovery_invalid(error)),
                &[strings::recovery_discard(), strings::recovery_keep()],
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
                strings::recovery_title(),
                Some(&strings::recovery_detail(&document_name, original_path)),
                &[
                    strings::recover(),
                    strings::recovery_discard(),
                    strings::recovery_keep(),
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
        match (invalid, answer) {
            (false, Some(0)) => {
                let info = orphan.info.ok();
                let original = info.and_then(|info| info.original_path);
                match orphan.document {
                    Ok(document) => {
                        // The file may be open as it was last saved. Its tab
                        // gives way, and with it the lock on the file.
                        let saved = (original.as_deref())
                            .and_then(|path| self.project_at(path))
                            .filter(|_| !self.home);
                        if let Some(id) = saved {
                            self.give_way(id);
                        }
                        let session = Session::recovered(document, original.as_deref());
                        self.show_document(session, window, cx);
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
                                    self.status =
                                        Some(Notice::lasting(strings::recovery_failed(&error)));
                                }
                            }
                            Err(error) => {
                                self.status =
                                    Some(Notice::lasting(strings::recovery_save_failed(&error)));
                            }
                        }
                    }
                    Err(error) => {
                        self.status = Some(Notice::lasting(strings::recovery_failed(&error)))
                    }
                }
            }
            (false, Some(1)) | (true, Some(0)) => {
                if let Err(error) = self.recovery.discard(&orphan.id) {
                    self.status = Some(Notice::lasting(strings::recovery_failed(&error)));
                }
            }
            _ => {}
        }
        self.offer_next_recovery(window, cx);
    }

    fn set_theme(&mut self, dark: bool, cx: &mut Context<Self>) {
        self.a11y_focus = A11yNodeId(A11Y_THEME);
        if self.dark != dark {
            self.recolor(false);
            self.dark = dark;
        }
        cx.notify();
    }
    fn set_language(&mut self, language: Language, window: &mut Window, cx: &mut Context<Self>) {
        self.a11y_focus = A11yNodeId(A11Y_LANGUAGE_BASE + language as u64);
        designer_engine::language::set(language);
        // It was written in the language before.
        self.status = None;
        self.save_preferences(window);
        cx.notify();
    }
    fn set_accent(&mut self, accent: Accent, cx: &mut Context<Self>) {
        self.a11y_focus = A11yNodeId(A11Y_ACCENT_BASE + accent as u64);
        if self.accent != accent {
            self.recolor(true);
            self.accent = accent;
        }
        cx.notify();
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
            self.note_doing();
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
                self.rows_scroll()
                    .scroll_to_item(index, designer_ui::ScrollStrategy::Center);
            }
            FocusItem::Recent(_) => {}
            FocusItem::Project(id) => {
                self.settled(window, cx, move |this, window, cx| {
                    this.activate_project(id, window, cx);
                    window.focus(&this.item_handle(item, cx));
                });
                return;
            }
            FocusItem::State(id) => self.select_prototype_state(id, cx),
            FocusItem::Sequence(sequence) => self.select_sequence(sequence, cx),
            FocusItem::Keyframe(time) => self.seek_animation(time, cx),
            FocusItem::Section(index) => self.select_screen(Screen::ALL[index], cx),
            FocusItem::Panel(index) => self.select_panel(NarrowPanel::ALL[index], cx),
            FocusItem::Tab(kind) => self.show_tab(kind, cx),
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
        if self.covered() {
            return;
        }
        let next = if self.screen == Screen::Animate {
            Screen::Design
        } else {
            Screen::Animate
        };
        self.select_screen(next, cx);
        // Focus may sit on a control that is about to vanish, which would
        // leave no key context for the shortcuts.
        window.focus(&self.focus);
        self.save_preferences(window);
        self.redraw(cx);
    }

    fn toggle_theme(&mut self, _: &ToggleTheme, window: &mut Window, cx: &mut Context<Self>) {
        self.set_theme(!self.dark, cx);
        self.save_preferences(window);
    }

    fn focus_next(&mut self, _: &FocusNext, window: &mut Window, cx: &mut Context<Self>) {
        self.step_focus(Window::focus_next, window, cx);
    }

    fn focus_previous(&mut self, _: &FocusPrevious, window: &mut Window, cx: &mut Context<Self>) {
        self.step_focus(Window::focus_prev, window, cx);
    }

    /// Move the focus one control without leaving what this one holds.
    fn step_inside(
        &self,
        inside: &FocusHandle,
        step: fn(&mut Window),
        window: &mut Window,
        cx: &Context<Self>,
    ) {
        // More controls than any workspace builds.
        for _ in 0..1000 {
            step(window);
            if inside.contains_focused(window, cx) && !inside.is_focused(window) {
                return;
            }
        }
        window.focus(inside);
    }

    /// Move the focus one control; it stays inside an open window.
    fn step_focus(&self, step: fn(&mut Window), window: &mut Window, cx: &mut Context<Self>) {
        if self.layer_menu.is_some() && self.menu_focus.contains_focused(window, cx) {
            return self.step_inside(&self.menu_focus, step, window, cx);
        }
        if self.dialog.is_some() {
            return self.step_inside(&self.dialog_focus, step, window, cx);
        }
        step(window);
    }
}

/// A keyboard-reachable control with hover, active and focus styles.
fn control(id: impl Into<ElementId>, palette: &Palette, active: bool) -> Stateful<Div> {
    let (hover, selected, selected_text) = (palette.hover, palette.selected, palette.selected_text);
    div()
        .id(id)
        .tab_index(0)
        .relative()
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
        .when(!active, |this| {
            this.child(motion::hover(hover, metrics::RADIUS))
        })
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

/// Room before the first thing in the row of a layer.
const ROW_START: f32 = 1.0;

/// A row of the list of pages or of layers: apart from the edges and from the
/// others, without lines.
fn full_row(id: impl Into<ElementId>, palette: &Palette, selected: bool) -> Stateful<Div> {
    let (hover, soft) = (palette.hover, palette.selected_soft);
    div()
        .id(id)
        .tab_index(0)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .mx(px(metrics::SPACE_S))
        .my(px((metrics::ROW_STEP - metrics::ROW_HEIGHT) / 2.0))
        .h(px(metrics::ROW_HEIGHT))
        .px(px(metrics::SPACE_XS))
        .rounded(px(metrics::RADIUS))
        .border_1()
        .border_color(transparent_black())
        .cursor_pointer()
        .focus(|style| style.border_color(rgb(palette.focus_ring)))
        .when(selected, |this| {
            this.bg(rgb(soft))
                .font_weight(designer_ui::FontWeight::SEMIBOLD)
        })
        .when(!selected, |this| {
            this.child(motion::hover(hover, metrics::RADIUS))
        })
}

/// The line that shows where dragged rows would go, over a row placed
/// relative.
fn drop_line(left: f32, after: bool, palette: &Palette) -> Div {
    div()
        .absolute()
        .left(px(left))
        .right_0()
        .h(px(2.0))
        .map(|this| if after { this.bottom_0() } else { this.top_0() })
        .bg(rgb(palette.accent))
}

/// How far a list scrolls in this frame while something is dragged near its
/// edges, or past them.
fn edge_scroll(y: Pixels, bounds: Bounds<Pixels>, elapsed: Duration) -> f32 {
    const EDGE: f32 = 28.0;
    /// Pixels per second for each pixel into the edge.
    const SPEED: f32 = 16.0;
    let (above, below) = (
        f32::from(bounds.top()) + EDGE - f32::from(y),
        f32::from(y) - f32::from(bounds.bottom()) + EDGE,
    );
    let into = if above > 0.0 {
        above.min(2.0 * EDGE)
    } else if below > 0.0 {
        -below.min(2.0 * EDGE)
    } else {
        return 0.0;
    };
    into * SPEED * elapsed.as_secs_f32().min(0.05)
}

/// Move a list by that much. Returns whether it moved.
fn scroll_by(handle: &designer_ui::ScrollHandle, by: f32) -> bool {
    let at = handle.offset();
    let y = f32::from(at.y);
    let to = (y + by).clamp(-f32::from(handle.max_offset().height), 0.0);
    if to != y {
        handle.set_offset(designer_ui::point(at.x, px(to)));
    }
    to != y
}

/// One option of a group shown side by side in a well.
fn segment(id: impl Into<ElementId>, palette: &Palette, active: bool) -> Stateful<Div> {
    control(id, palette, false)
        .justify_center()
        .when(active, |this| {
            this.bg(rgb(palette.raised))
                .font_weight(designer_ui::FontWeight::SEMIBOLD)
                .shadow(vec![raised_shadow(palette, 0.25)])
        })
        .when(!active, |this| this.text_color(rgb(palette.text_muted)))
}

/// The shadow under a raised surface; `weight` scales its reach.
fn raised_shadow(palette: &Palette, weight: f32) -> designer_ui::BoxShadow {
    designer_ui::BoxShadow {
        color: designer_ui::rgba(palette.shadow).into(),
        offset: designer_ui::point(px(0.0), px(metrics::SHADOW_OFFSET * weight)),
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
) -> impl Fn(&mut Window, &mut App) -> designer_ui::AnyView + 'static {
    let (text, palette) = (label.into(), *palette);
    move |_, cx| {
        cx.new(|_| Tooltip {
            text: text.clone(),
            palette,
        })
        .into()
    }
}

/// The mark before a layer's name. A main component, a set and an instance
/// have their own, as they share a name.
fn layer_icon(node: &Node) -> Icon {
    match node.component {
        Some(designer_core::ComponentRole::Main { .. } | designer_core::ComponentRole::Set) => {
            return Icon::Component;
        }
        Some(designer_core::ComponentRole::Instance { .. }) => return Icon::Instance,
        _ => {}
    }
    match node.kind {
        NodeKind::Frame { .. } => Icon::Frame,
        NodeKind::Group => Icon::Shapes,
        NodeKind::Rectangle { .. } => Icon::Rectangle,
        NodeKind::Ellipse => Icon::Ellipse,
        NodeKind::Path { .. } => Icon::Pen,
        NodeKind::Text { .. } => Icon::Text,
        NodeKind::Image { .. } => Icon::ImageFill,
    }
}

/// An icon tinted with an interface color.
fn icon_image(icon: Icon, color: u32) -> designer_ui::Svg {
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
    on_click: impl Fn(&designer_ui::ClickEvent, &mut Window, &mut App) + 'static,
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

fn section_title(label: &'static str, palette: &Palette) -> Div {
    div()
        .flex_none()
        .px(px(metrics::SPACE_M))
        .pt(px(metrics::SPACE_M))
        .pb(px(metrics::SPACE_XS))
        .text_size(px(metrics::TEXT_S))
        .font_weight(designer_ui::FontWeight::SEMIBOLD)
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

fn flatten<'a>(nodes: &'a [SharedNode], depth: usize, rows: &mut Vec<(usize, &'a Node)>) {
    // Topmost layer first, as painted last.
    for node in nodes.iter().rev() {
        rows.push((depth, node));
        flatten(&node.children, depth + 1, rows);
    }
}

impl Shell {
    /// Keep a fixed status row so messages cannot shift pointer coordinates.
    fn status_bar(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        div()
            .flex_none()
            .h(px(metrics::STATUS_HEIGHT))
            .overflow_hidden()
            .px(px(metrics::SPACE_M))
            .py(px(metrics::SPACE_XS))
            .bg(rgb(palette.panel))
            .border_b_1()
            .border_color(rgb(palette.border))
            .text_size(px(metrics::TEXT_S))
            .text_color(rgb(palette.text_muted))
            .truncate()
            .children(self.notice_view(palette, cx))
    }
    /// The rows of the layers, filling what is left of their panel.
    fn layer_list(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let rows = self.layer_rows();
        let missing = rows.is_empty() && self.layer_search.filter.is_on();
        let layer_items = rows
            .iter()
            .map(|row| FocusItem::Layer(row.node.id))
            .collect();
        // Only the rows in view are built: a page can have thousands of
        // layers, and every built row costs layout and paint on each frame.
        let layers = designer_ui::uniform_list(
            "layer-rows",
            rows.len(),
            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                let palette = this.palette();
                let rows = this.layer_rows();
                let end = range.end.min(rows.len());
                (range.start.min(end)..end)
                    .map(|index| this.layer_item(index, rows[index], &palette, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(self.rows_scroll().clone())
        .size_full();

        self.vertical_list(layer_items, cx)
            .key_context("VerticalList LayerTree")
            .on_action(cx.listener(Self::fold_selected))
            .on_action(cx.listener(Self::unfold_selected))
            .on_action(cx.listener(Self::open_layer_menu))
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
            .when(missing, |this| this.child(self.nothing_found(palette)))
            .child(layers)
    }

    fn layers_panel(&self, window: &Window, palette: &Palette, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(palette.panel))
            .child(if self.screen == Screen::Preview {
                self.states_section(palette, cx)
            } else {
                self.pages_section(palette, cx)
            })
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .border_t_1()
                    .border_color(rgb(palette.border))
                    .child(section_title(strings::layers(), palette))
                    .child(self.layer_order_controls(palette, cx)),
            )
            .child(self.layer_tree(window, palette, cx))
    }

    fn layer_row(
        &self,
        depth: usize,
        node: &Node,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = node.id;
        let selected = self.shown_selection() == Some(id) || self.selected_nodes().contains(&id);
        full_row(("layer", id.0), palette, selected)
            .group(LAYER_ROW)
            .track_focus(&self.item_handle(FocusItem::Layer(id), cx))
            .gap(px(metrics::SPACE_XS))
            .pl(px(ROW_START + metrics::INDENT * depth as f32))
            .when(!node.visible && !selected, |this| {
                this.text_color(rgb(palette.text_muted))
            })
            .children(node.mark.map(marks::line))
            .child(self.fold_toggle(node, palette, cx))
            .child(
                // Dragging the name moves the layer; dragging the empty
                // part of the row selects a range.
                div()
                    .id(("layer-name", id.0))
                    .flex()
                    .items_center()
                    .h_full()
                    .min_w_0()
                    .gap(px(metrics::SPACE_XS))
                    .child(
                        icon_image(
                            layer_icon(node),
                            node.mark.map_or(palette.text_muted, marks::ink),
                        )
                        .flex_none(),
                    )
                    // `min_w_0` lets a long name shrink and end in an
                    // ellipsis instead of pushing the toggles out.
                    .child(self.layer_name(node, palette))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, _| {
                            this.press_row(id, true, event);
                        }),
                    ),
            )
            .child(div().flex_1())
            .child(self.layer_toggle(
                node,
                crate::inspector::Field::Visible,
                selected,
                palette,
                cx,
            ))
            .child(self.layer_toggle(node, crate::inspector::Field::Locked, selected, palette, cx))
    }

    fn canvas_panel(
        &self,
        origin: (f32, f32),
        size: (f32, f32),
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        self.staged_canvas(origin, ((0.0, 0.0), size), size, None, window, palette, cx)
    }

    /// The canvas, with what floats over it inside a part of it, the stage.
    #[allow(clippy::too_many_arguments)]
    fn staged_canvas(
        &self,
        origin: (f32, f32),
        (corner, stage): ((f32, f32), (f32, f32)),
        size: (f32, f32),
        // Where the panels float, in the window, if it is not the same.
        yard: Option<((f32, f32), (f32, f32))>,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        self.canvas.borrow_mut().set_stage([
            corner.0,
            corner.1,
            (size.0 - corner.0 - stage.0).max(0.0),
            (size.1 - corner.1 - stage.1).max(0.0),
        ]);
        let inside = (origin.0 + corner.0, origin.1 + corner.1);
        self.pieces.stage.set(Some((inside, stage)));
        let (yard, room) = yard.unwrap_or((inside, stage));
        self.pieces.canvas.set(Some((yard, room)));
        let [bar, list] = self.beside_views(inside, stage, palette, cx);
        self.canvas_view(palette, cx)
            .children(self.measures(origin, palette))
            .child(
                div()
                    .absolute()
                    .left(px(corner.0))
                    .top(px(corner.1))
                    .w(px(stage.0))
                    .h(px(stage.1))
                    .children(bar)
                    .children(self.floating(inside, stage, palette, cx))
                    // Its lists open over the tools.
                    .children(list)
                    .children(
                        (self.arrangement_notice(stage.0, palette, cx))
                            .or_else(|| self.font_notice(stage.0, palette, cx))
                            .or_else(|| self.crash_notice(stage.0, palette, cx)),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .left(px(yard.0 - origin.0))
                    .top(px(yard.1 - origin.1))
                    .children(self.piece_views(window, palette, cx)),
            )
    }

    fn canvas_view(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let panel = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .when_some(self.canvas_cursor(), |this, cursor| this.cursor(cursor))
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
            .on_mouse_down(MouseButton::Right, cx.listener(Self::turn_press))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::pan_start))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::pan_end))
            .on_mouse_up_out(MouseButton::Middle, cx.listener(Self::pan_end))
            .on_scroll_wheel(cx.listener(Self::canvas_scroll))
            .on_drop(
                cx.listener(|this, paths: &designer_ui::ExternalPaths, window, cx| {
                    if let [path] = paths.paths()
                        && path
                            .extension()
                            .is_some_and(|extension| extension.eq_ignore_ascii_case("fig"))
                    {
                        if !this.covered() {
                            this.read_import(path.clone(), window, cx);
                        }
                        return;
                    }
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
                div()
                    .child(strings::canvas_unavailable())
                    .into_any_element(),
                muted(error.to_owned(), palette).into_any_element(),
            ]));
        }
        if self.canvas.borrow().preparing() {
            return panel.child(centered(vec![
                muted(strings::canvas_preparing(), palette).into_any_element(),
            ]));
        }
        // Without a transition, also what is being moved now.
        let running = self.testing || self.prototype_preview.has_transition();
        let Some(mut page) = (if self.screen == Screen::Preview && running {
            self.preview_page_at(Instant::now()).map(SharedPage::from)
        } else {
            // Shared, not copied: a page can hold thousands of layers.
            self.staged_now()
        }) else {
            return panel;
        };
        if self.path_edit.is_some() {
            self.show_path_edit(&mut page);
        }
        let selection = (!self.testing).then(|| self.shown_selection()).flatten();
        let mut overlay = self.path_overlay(selection);
        if selection == self.selection {
            self.selection_overlay(&mut overlay);
            self.transform_overlay(&mut overlay);
        }
        self.text_overlay(&mut overlay);
        overlay.veil = self.veil(page.background);
        let text_input = self
            .editing_text()
            .then(|| (cx.entity(), self.text_focus.clone()));
        let (generation, view_epoch) = (self.generation, self.view_epoch);
        let changing = self.preview.is_some() || self.animation.is_playing();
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
                    &page, &assets, &overlay, changing, generation, view_epoch, width, height,
                ) {
                    Ok(result) => {
                        if let Some(frame) = result.frame {
                            crate::engine::paint(window, bounds, frame);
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
                if host.is_flying() {
                    window.request_animation_frame();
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
        panel.child(vello_canvas)
    }

    fn workspace(
        &self,
        mode: LayoutMode,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        if mode == LayoutMode::Narrow && self.narrow_panel != NarrowPanel::Inspector {
            self.no_properties_area();
        }
        // The panels of the three interfaces are moved in the same way.
        self.pieces
            .whole
            .set(mode == LayoutMode::Wide && !self.home);
        if self.is_clear(mode) {
            self.pieces.room.set(None);
            return self.clear_space(window, palette, cx);
        }
        if self.is_focus(mode) {
            self.pieces.room.set(None);
            return self.focus_space(window, palette, cx);
        }
        if mode == LayoutMode::Wide {
            return self.hand_space(window, palette, cx);
        }
        self.pieces.room.set(None);
        let (left, top, window_width, window_height) = self.free_area(window);
        let top = top + metrics::HEADER_HEIGHT;
        let animating = self.screen == Screen::Animate;
        let timeline = if animating {
            self.timeline_height(window)
        } else {
            0.0
        };
        let height = window_height - metrics::HEADER_HEIGHT - timeline;
        let body = {
            {
                let above = 2.0 * metrics::BAR_HEIGHT + metrics::STATUS_HEIGHT;
                let panel = match self.narrow_panel {
                    NarrowPanel::Layers => self.layers_panel(window, palette, cx),
                    NarrowPanel::Canvas => self.canvas_panel(
                        (left, top + above),
                        (window_width, height - above),
                        window,
                        palette,
                        cx,
                    ),
                    NarrowPanel::Inspector => self.inspector_column(palette, cx),
                };
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .justify_center()
                            .h(px(metrics::BAR_HEIGHT))
                            .bg(rgb(palette.band))
                            .child(self.mode_switch(&palette.on_band(), cx)),
                    )
                    .child(self.status_bar(palette, cx))
                    .child(self.panel_switch(palette, cx))
                    .child(div().flex_1().min_h_0().child(panel))
            }
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(body)
            .when(animating, |this| {
                this.child(self.timeline(mode, timeline, palette, cx))
            })
    }

    /// The properties, with what is docked in them.
    fn inspector_column(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        div()
            .relative()
            .size_full()
            // What is typed on the canvas counts before anything here
            // changes it.
            .capture_any_mouse_down(cx.listener(|this, _, window, cx| {
                this.settle_text(window, cx);
            }))
            .child(self.inspector(None, palette, cx))
            .child(self.properties_area())
    }

    /// Chooses the panel shown in the narrow layout.
    fn panel_switch(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        self.tab_list(
            (0..NarrowPanel::ALL.len()).map(FocusItem::Panel).collect(),
            cx,
        )
        .flex()
        .flex_none()
        .items_center()
        .h(px(metrics::BAR_HEIGHT))
        .px(px(metrics::SPACE_S))
        .bg(rgb(palette.panel))
        .border_b_1()
        .border_color(rgb(palette.border))
        .child(
            div()
                .flex()
                .flex_1()
                .p(px(2.0))
                .rounded(px(metrics::RADIUS))
                .bg(rgb(palette.well))
                .children(
                    NarrowPanel::ALL
                        .into_iter()
                        .enumerate()
                        .map(|(index, panel)| {
                            segment(("panel", index), palette, self.narrow_panel == panel)
                                .flex_1()
                                .child(panel.label())
                                .track_focus(&self.item_handle(FocusItem::Panel(index), cx))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.select_panel(panel, cx);
                                }))
                        }),
                ),
        )
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.canvas.borrow_mut().forget_lost_gpu() {
            Self::prepare_canvas(window, cx);
        }
        let accessibility_sender = self.accessibility_sender.clone();
        window.init_accessibility(move |request| {
            if accessibility_sender.send(request).is_err() {
                eprintln!("Screen-reader action channel is closed");
            }
        });
        self.preview_drags();
        self.follow_notice(window, cx);
        self.follow_row_drag(window);
        self.follow_page_drag(window);
        let accessibility_began = Instant::now();
        self.update_accessibility(window);
        let accessibility = accessibility_began.elapsed();
        self.splash_tick(window, cx);
        // Each keeps its own clock, so none may be skipped.
        let moving = [
            self.header_moving(),
            self.bar_moving(),
            self.dialog_moving(),
            self.export_moving(cx),
            self.font_names_moving(),
            self.fonts_moving(),
            self.import_moving(window, cx),
            self.pieces_moving(),
            self.wheel_moving(),
            self.interface_moving(),
            self.all_pages_moving(),
            self.crash_moving() || self.arrangement_moving(),
            self.focus_moving(window),
            self.beside_moving(window),
        ];
        if moving.contains(&true) {
            window.request_animation_frame();
        }
        if self.screen != Screen::Animate || self.covered() {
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
        if window.is_window_active() {
            self.desktop.used();
        }
        let title = self.full_title();
        if title != self.window_title {
            window.set_window_title(&title);
            self.window_title = title;
        }
        let build_began = Instant::now();
        let palette = self.palette();
        let mode = layout_mode(self.free_area(window).2);
        self.register_document_fonts();
        self.sync_fields(window, cx);
        self.sync_easing_fields(window, cx);
        self.sync_pieces(window, cx);
        self.sync_page_field(window, cx);
        self.sync_workspace_field(window, cx);
        self.sync_kept_name(window, cx);
        self.sync_canvas_field(window, cx);
        self.sync_arrange_field(window, cx);
        self.sync_effect_fields(window, cx);
        self.sync_picker(window, cx);
        self.keep_text_focus(window, cx);
        // Under the opaque start screen there is nothing to draw.
        let shown = !self.splash.covers();
        let content = shown.then(|| {
            if self.home {
                div().flex_1()
            } else {
                self.workspace(mode, window, &palette, cx)
            }
        });
        let header =
            (shown && !self.is_clear(mode)).then(|| self.header(mode, window, &palette, cx));
        let bar = (shown.then(|| self.project_bar(window, &palette, cx))).flatten();
        let (bar_left, bar_top) = self.bar_room();
        let menu = self.file_menu_view(mode, &palette, cx);
        let layer_menu = self
            .layer_menu_view(window, &palette, cx)
            .or_else(|| self.page_menu_view(window, &palette, cx))
            .or_else(|| self.project_menu_view(window, &palette, cx))
            .or_else(|| self.tab_menu_view(window, &palette, cx))
            .or_else(|| self.kept_menu_view(window, &palette, cx));
        let dragged = self.dragged_label(&palette);
        let interfaces = self.arrangements_view(mode, window, &palette, cx);
        let all_pages = self.all_pages_view(window, &palette, cx);
        let wheel = self
            .turn_view(window, &palette)
            .or_else(|| self.wheel_carried(&palette, cx));
        let carried = self
            .carried_piece(window, &palette, cx)
            .or_else(|| self.carried_label(&palette));
        let picker = self.picker_view(&palette, cx).filter(|_| shown);
        let dialog = if shown {
            self.dialog_view(window, &palette, cx)
        } else {
            None
        };
        if let Some(recorder) = self.canvas.borrow_mut().benchmark_mut() {
            recorder.record_ui(accessibility, build_began.elapsed());
        }
        let flight = self.import_flight(&palette).filter(|_| shown);
        let splash = self.splash_view(window, cx);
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
            .on_action(cx.listener(Self::show_export))
            .on_action(cx.listener(Self::open))
            .on_action(cx.listener(Self::new_document))
            .on_action(cx.listener(Self::next_project))
            .on_action(cx.listener(Self::previous_project))
            .on_action(cx.listener(Self::play_with_space))
            .on_action(cx.listener(Self::close_current))
            .on_action(cx.listener(Self::new_window))
            .on_action(cx.listener(Self::delete_selection))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::duplicate))
            .on_action(cx.listener(Self::copy_action))
            .on_action(cx.listener(Self::cut_action))
            .on_action(cx.listener(Self::paste_action))
            .on_action(cx.listener(Self::group_action))
            .on_action(cx.listener(Self::ungroup_action))
            .on_action(cx.listener(Self::rename_action))
            .on_action(cx.listener(Self::cancel))
            .on_action(cx.listener(Self::zoom_in))
            .on_action(cx.listener(Self::zoom_out))
            .on_action(cx.listener(Self::zoom_fit))
            .on_action(cx.listener(Self::zoom_reset))
            .on_action(cx.listener(|this, _: &InsertImage, window, cx| {
                this.insert_image_dialog(window, cx);
            }))
            .on_action(cx.listener(|this, _: &CreateComponent, _, cx| {
                if let Some(id) = this.selection
                    && this.screen.edits()
                    && !this.covered()
                    && !this.editing_text()
                {
                    this.create_component(id, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleAutoLayout, _, cx| {
                if let Some(id) = this.selection
                    && this.screen.edits()
                    && !this.covered()
                    && !this.editing_text()
                {
                    this.toggle_auto_layout(id, cx);
                }
            }))
            .on_any_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                this.resize_move(event, window, cx);
                this.scrub_move(event, cx);
                this.bar_move(event, window, cx);
                this.zoom_move(event, window, cx);
                this.piece_move(event, cx);
                this.stretch_move(event, cx);
                this.carry_move(event, cx);
                this.map_move(event, cx);
                this.turn_move(event, cx);
                this.playhead_move(event, cx);
                this.row_drag_move(event, cx);
                this.page_drag_move(event, cx);
                this.tab_drag_move(event, cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, window, cx| {
                    this.resize_end(window, cx);
                    this.scrub_end(event, window, cx);
                    this.bar_release(window, cx);
                    this.zoom_release(window, cx);
                    this.piece_release(cx);
                    this.stretch_end(cx);
                    this.carry_release(cx);
                    this.map_release();
                    this.playhead_drag = None;
                    this.end_row_drag(cx);
                    this.end_page_drag(cx);
                    this.end_tab_drag(cx);
                }),
            )
            .on_mouse_up(
                MouseButton::Right,
                cx.listener(|this, _, window, cx| this.turn_release(window, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Right,
                cx.listener(|this, _, window, cx| this.turn_release(window, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, window, cx| {
                    this.resize_end(window, cx);
                    this.scrub_end(event, window, cx);
                    this.bar_release(window, cx);
                    this.zoom_release(window, cx);
                    this.piece_release(cx);
                    this.stretch_end(cx);
                    this.carry_release(cx);
                    this.map_release();
                    this.playhead_drag = None;
                    this.end_row_drag(cx);
                    this.end_page_drag(cx);
                    this.end_tab_drag(cx);
                }),
            )
            .on_key_down(cx.listener(Self::track_space))
            .on_key_up(cx.listener(Self::release_space))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            // Only what flows gives room to the bar; what floats keeps the
            // coordinates of the window.
            .pl(px(bar_left))
            .pt(px(bar_top))
            .bg(rgb(palette.app))
            .text_color(rgb(palette.text))
            .text_size(px(metrics::TEXT_M))
            .children(header)
            .children(content)
            .children(bar)
            .children(menu)
            .children(interfaces)
            .children(all_pages)
            .children(layer_menu)
            .children(dragged)
            .children(carried)
            .children(picker)
            .children(dialog)
            .children(flight)
            .children(wheel)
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
        assert_eq!(layer_icon(&node), Icon::Frame);
        node.component = Some(ComponentRole::Main {
            properties: Default::default(),
        });
        assert_eq!(layer_icon(&node), Icon::Component);
        node.component = Some(ComponentRole::Set);
        assert_eq!(layer_icon(&node), Icon::Component);
        node.component = Some(ComponentRole::Instance {
            main: NodeId(1),
            overridden: Default::default(),
        });
        assert_eq!(layer_icon(&node), Icon::Instance);
    }

    const PAGE: PageId = PageId(1);

    #[test]
    fn a_create_drag_becomes_one_named_node_in_whole_units() {
        let drag = (10.4, 20.6);
        // Dragging up and to the left still gives a positive size.
        let operations = drawn_operations(drag, (-29.6, 0.4), false, Tool::Ellipse, PAGE, 7)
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
            drawn_operations(drag, (60.4, 20.6), true, Tool::Frame, PAGE, 7)
                .and_then(|operations| operations.into_iter().next())
        else {
            panic!("expected a node");
        };
        assert_eq!(bounds, Rect::new(10.0, 21.0, 50.0, 1.0));
    }

    #[test]
    fn a_click_creates_a_default_shape_only_when_released() {
        let drag = (5.0, 5.0);
        assert_eq!(
            drawn_operations(drag, (5.2, 5.1), false, Tool::Rectangle, PAGE, 1),
            None
        );
        let Some(Operation::AddNode { bounds, .. }) =
            drawn_operations(drag, (5.2, 5.1), true, Tool::Rectangle, PAGE, 1)
                .and_then(|operations| operations.into_iter().next())
        else {
            panic!("expected a node");
        };
        assert_eq!(bounds, Rect::new(5.0, 5.0, CLICK_SIZE, CLICK_SIZE));
        // Tools that cannot create anything yet never produce operations.
        for tool in [Tool::Move, Tool::Text, Tool::Pen] {
            assert_eq!(
                drawn_operations(drag, (90.0, 90.0), true, tool, PAGE, 1),
                None
            );
        }
    }

    #[test]
    fn drawn_shapes_are_accepted_by_the_document_and_can_be_undone() {
        let mut session = Session::new(Document::empty(strings::untitled()));
        let next = session.document().next_node_id;
        let drag = (0.0, 0.0);
        let operations =
            drawn_operations(drag, (80.0, 40.0), true, Tool::Rectangle, PAGE, next).expect("ops");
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
