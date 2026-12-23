//! The probe: a list of ten thousand rows, the text field and the colors of
//! Designer, a canvas and a bar floating over it. It is written for GPUI and
//! knows nothing about which library it is built with; `host` hides the only
//! difference, how the canvas reaches the window.

use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use accesskit::{Action, Node, NodeId, Rect, Role, TreeId, TreeInfo, TreeUpdate};
use designer_core::{Page, benchmark};
use designer_engine::preferences::Accent;
use designer_render::document::ViewTransform;
use gpui::{
    App, Application, Bounds, BoxShadow, Context, Entity, FocusHandle, FontWeight, KeyDownEvent,
    ScrollStrategy, TitlebarOptions, UniformListScrollHandle, Window, WindowBounds, WindowOptions,
    canvas, div, point, prelude::*, px, rgb, rgba, size, uniform_list,
};

use crate::{
    host::CanvasHost,
    strings::Screen,
    text_field::view::FieldView,
    theme::{Palette, metrics},
};

const ROWS: usize = 10_000;
const PANEL: f32 = 260.0;
const WARMUP: usize = 60;

#[derive(Clone)]
struct Options {
    layers: usize,
    frames: Option<usize>,
    size: (f32, f32),
}

fn options() -> Result<Options, String> {
    let mut options = Options { layers: 1000, frames: None, size: (1440.0, 900.0) };
    let mut arguments = std::env::args().skip(1);
    while let Some(name) = arguments.next() {
        let value = arguments.next().ok_or(format!("{name} needs a value"))?;
        let number = || value.parse::<usize>().map_err(|error| format!("{name}: {error}"));
        match name.as_str() {
            "--layers" => options.layers = number()?,
            "--frames" => options.frames = Some(number()?),
            _ => return Err(format!("unknown argument {name}")),
        }
    }
    Ok(options)
}

struct Probe {
    started: Instant,
    options: Options,
    focus: FocusHandle,
    button: FocusHandle,
    field: Entity<FieldView>,
    filter: String,
    rows: Rc<Vec<usize>>,
    selected: usize,
    dark: bool,
    scroll: UniformListScrollHandle,
    page: Rc<Page>,
    canvas: Rc<RefCell<CanvasHost>>,
    /// When each frame was painted.
    painted: Rc<RefCell<Vec<Instant>>>,
    /// What assistive technology asked for.
    asked: Arc<Mutex<Vec<NodeId>>>,
}

const ROOT: NodeId = NodeId(1);
const BUTTON: NodeId = NodeId(2);
const FIELD: NodeId = NodeId(3);
const LIST: NodeId = NodeId(4);

fn row_name(row: usize) -> String {
    format!("Capa {row}: tarjeta de diseño número {row}")
}

impl Probe {
    fn new(options: Options, started: Instant, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let palette = Palette::new(Accent::default(), Screen::Design, true);
        let this = cx.entity().downgrade();
        let field = cx.new(|cx| {
            FieldView::new(String::new(), palette, window, cx, move |text, _, cx| {
                this.update(cx, |this, cx| this.filter(text.clone(), cx)).ok();
                text
            })
        });
        let scene = benchmark::scene(options.layers).expect("a number of layers in range");
        let page = Page::clone(&scene.document.pages[0]);
        let asked = Arc::new(Mutex::new(Vec::new()));
        let heard = asked.clone();
        window.init_accessibility(move |request| {
            if request.action == Action::Click
                && let Ok(mut heard) = heard.lock()
            {
                heard.push(request.target_node);
            }
        });
        Self {
            started,
            options,
            focus: cx.focus_handle(),
            button: cx.focus_handle().tab_index(0),
            field,
            filter: String::new(),
            rows: Rc::new((0..ROWS).collect()),
            selected: 0,
            dark: true,
            scroll: UniformListScrollHandle::new(),
            page: Rc::new(page),
            canvas: Rc::default(),
            painted: Rc::default(),
            asked,
        }
    }

    fn filter(&mut self, text: String, cx: &mut Context<Self>) {
        let wanted = text.to_lowercase();
        let rows = (0..ROWS).filter(|row| row_name(*row).to_lowercase().contains(&wanted));
        self.rows = Rc::new(rows.collect());
        self.selected = 0;
        self.filter = text;
        cx.notify();
    }

    fn select(&mut self, at: usize, cx: &mut Context<Self>) {
        self.selected = at.min(self.rows.len().saturating_sub(1));
        self.scroll.scroll_to_item(self.selected, ScrollStrategy::Top);
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "up" => self.select(self.selected.saturating_sub(1), cx),
            "down" => self.select(self.selected + 1, cx),
            "home" => self.select(0, cx),
            "end" => self.select(usize::MAX, cx),
            "tab" if event.keystroke.modifiers.shift => window.focus_prev(),
            "tab" => window.focus_next(),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn describe(&self, window: &mut Window) {
        let mut root = Node::new(Role::Window);
        root.set_label("Prueba del motor");
        root.set_children([BUTTON, FIELD, LIST]);
        let mut button = Node::new(Role::Button);
        button.set_label("Cambiar tema");
        button.add_action(Action::Click);
        button.set_bounds(Rect::new(12.0, 40.0, 248.0, 68.0));
        let mut field = Node::new(Role::TextInput);
        field.set_label("Filtrar capas");
        field.set_value(self.filter.as_str());
        let mut list = Node::new(Role::List);
        list.set_label(format!("Capas: {}", self.rows.len()));
        window.update_accessibility_tree(TreeUpdate {
            nodes: vec![(ROOT, root), (BUTTON, button), (FIELD, field), (LIST, list)],
            tree: Some(TreeInfo::new(ROOT)),
            tree_id: TreeId::ROOT,
            focus: ROOT,
        });
    }

    /// Print how the run went, once it is over.
    fn report(&self) {
        let painted = self.painted.borrow();
        let mut intervals: Vec<_> = painted[WARMUP.min(painted.len() - 1)..]
            .windows(2)
            .map(|pair| pair[1] - pair[0])
            .collect();
        intervals.sort();
        let at = |part: f64| ms(intervals[((intervals.len() - 1) as f64 * part) as usize]);
        let mean = ms(intervals.iter().sum::<Duration>()) / intervals.len() as f64;
        println!(
            "{{\"first_frame_ms\":{:.0},\"frames\":{},\"mean\":{mean:.2},\"p50\":{:.2},\"p95\":{:.2},\"p99\":{:.2},\"max\":{:.2},\"canvas_ms\":{:.2}}}",
            ms(painted[0] - self.started),
            intervals.len(),
            at(0.5),
            at(0.95),
            at(0.99),
            at(1.0),
            self.canvas.borrow().mean_work_ms(),
        );
    }
}

fn ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1e3
}

impl Render for Probe {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let asked = (self.asked.lock()).map(|mut asked| std::mem::take(&mut *asked));
        if asked.is_ok_and(|asked| asked.contains(&BUTTON)) {
            self.dark = !self.dark;
        }
        let frame = self.painted.borrow().len();
        if let Some(frames) = self.options.frames {
            if frame > frames + WARMUP {
                self.report();
                self.options.frames = None;
                cx.quit();
            }
            // Everything moves: the canvas pans and the list goes down.
            self.scroll
                .scroll_to_item((frame * 3) % self.rows.len(), ScrollStrategy::Top);
            window.request_animation_frame();
        }
        self.describe(window);
        let palette = Palette::new(Accent::default(), Screen::Design, self.dark);
        let filter = self.filter.clone();
        self.field.update(cx, |field, _| field.sync(filter, palette));

        let (rows, selected, this) = (self.rows.clone(), self.selected, cx.entity().downgrade());
        let list = uniform_list("layers", rows.len(), move |range, _, _| {
            range
                .map(|at| {
                    let this = this.clone();
                    let chosen = at == selected;
                    div()
                        .id(("layer", rows[at]))
                        .h(px(metrics::ROW_HEIGHT))
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(metrics::SPACE_S))
                        .px(px(metrics::SPACE_S))
                        .border_b_1()
                        .border_color(rgb(palette.border))
                        .when(chosen, |row| row.bg(rgb(palette.selected_soft)))
                        .hover(move |style| style.bg(rgb(palette.hover)))
                        .on_click(move |_, _, cx| {
                            this.update(cx, |this, cx| this.select(at, cx)).ok();
                        })
                        .child(
                            div()
                                .w(px(10.0))
                                .h(px(10.0))
                                .flex_none()
                                .rounded(px(3.0))
                                .bg(rgb(palette.accent)),
                        )
                        .child(div().min_w_0().flex_1().truncate().child(row_name(rows[at])))
                })
                .collect::<Vec<_>>()
        })
        .track_scroll(self.scroll.clone())
        .flex_1();

        let (page, host, painted) = (self.page.clone(), self.canvas.clone(), self.painted.clone());
        let moved = if self.options.frames.is_some() { frame as f64 } else { 0.0 };
        let view = ViewTransform {
            scale: 0.75 * f64::from(window.scale_factor()),
            offset_x: 40.0 - moved % 400.0,
            offset_y: 40.0 - moved % 300.0,
        };
        let drawing = canvas(
            |_, _, _| (),
            move |bounds, (), window: &mut Window, cx: &mut App| {
                host.borrow_mut().paint(&page, view, bounds, window, cx);
                painted.borrow_mut().push(Instant::now());
            },
        )
        .absolute()
        .size_full();

        let button = self.button.clone();
        let focused = button.is_focused(window);
        let panel = div()
            .w(px(PANEL))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(metrics::SPACE_S))
            .pt(px(metrics::SPACE_S))
            .bg(rgb(palette.panel))
            .child(
                div()
                    .px(px(metrics::SPACE_S))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Prueba del motor"),
            )
            .child(
                div().px(px(metrics::SPACE_S)).child(
                    div()
                        .id("theme")
                        .track_focus(&button)
                        .h(px(metrics::ROW_HEIGHT))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(metrics::RADIUS_FIELD))
                        .border_1()
                        .border_color(rgb(if focused { palette.focus_ring } else { palette.border }))
                        .bg(rgb(palette.well))
                        .hover(move |style| style.bg(rgb(palette.hover)))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.dark = !this.dark;
                            cx.notify();
                        }))
                        .child("Cambiar tema"),
                ),
            )
            .child(div().px(px(metrics::SPACE_S)).child(self.field.clone()))
            .child(list);

        let bar = div()
            .absolute()
            .bottom(px(24.0))
            .left(px(24.0))
            .occlude()
            .flex()
            .items_center()
            .h(px(36.0))
            .px(px(12.0))
            .rounded(px(8.0))
            .bg(rgb(palette.raised))
            .shadow(vec![BoxShadow {
                color: rgba(palette.shadow).into(),
                offset: point(px(0.0), px(4.0)),
                blur_radius: px(16.0),
                spread_radius: px(0.0),
            }])
            .child(format!("Barra sobre el lienzo · {} filas", self.rows.len()));

        div()
            .size_full()
            .flex()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .bg(rgb(palette.app))
            .text_color(rgb(palette.text))
            .text_size(px(metrics::TEXT_M))
            .child(panel)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .h_full()
                    .overflow_hidden()
                    .child(drawing)
                    .child(bar),
            )
    }
}

struct Errors;
impl log::Log for Errors {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Warn
    }
    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            eprintln!("[{}] {}", record.level(), record.args());
        }
    }
    fn flush(&self) {}
}

pub fn run(title: &'static str) {
    let started = Instant::now();
    if log::set_logger(&Errors).is_ok() {
        log::set_max_level(log::LevelFilter::Warn);
    }
    let options = match options() {
        Ok(options) => options,
        Err(error) => return eprintln!("{error}"),
    };
    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(options.size.0), px(options.size.1)), cx);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(640.0), px(400.0))),
                titlebar: Some(TitlebarOptions {
                    title: Some(title.into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| {
                let probe = cx.new(|cx| Probe::new(options, started, window, cx));
                let focus = probe.read(cx).focus.clone();
                window.focus(&focus);
                probe
            },
        );
        if let Err(error) = opened {
            eprintln!("The window could not open: {error}");
            cx.quit();
        }
        cx.activate(true);
    });
}
