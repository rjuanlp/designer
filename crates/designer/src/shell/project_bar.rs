//! The bar with the open projects, at the left of the window or over the
//! header.

use super::project_names::{ShortName, short_names};
use super::projects::{ProjectId, Tab};
use super::selection_view::{MenuItem, far};
use super::*;
use crate::motion;
use designer_engine::preferences::ProjectBar;

/// Width of the bar at the left and height of the one over the header.
const SIDE: f32 = 56.0;
const TOP: f32 = 32.0;
/// Room before the first tab.
const START: f32 = 8.0;
/// Side of a square tab, and space to the next one.
const SQUARE: f32 = 40.0;
const SQUARE_GAP: f32 = 4.0;
/// Widths of a tab over the header, and space to the next one.
const WIDTHS: (f32, f32) = (78.0, 190.0);
const WIDE_GAP: f32 = 2.0;
/// Room kept after the tabs for the button that adds one.
const SIDE_END: f32 = 60.0;
const TOP_END: f32 = 44.0;
/// Text sizes: on two lines, and otherwise.
const TEXT: (f32, f32) = (11.5, 12.5);
/// Mark of unsaved changes, over dark and light.
const UNSAVED: (u32, u32) = (0xffb02e, 0xc76a00);
/// Name of the hover group of a tab.
const TAB: &str = "project-tab";

/// A number on its way to another.
#[derive(Clone, Copy, Debug)]
pub(super) struct Slide {
    from: f32,
    to: f32,
    since: Option<Instant>,
}

impl Default for Slide {
    fn default() -> Self {
        // Not a number until it has a place: it starts there.
        Self {
            from: f32::NAN,
            to: f32::NAN,
            since: None,
        }
    }
}

impl Slide {
    pub fn at(&self) -> f32 {
        let Some(since) = self.since.filter(|_| motion::enabled()) else {
            return self.to;
        };
        let part = since.elapsed().as_secs_f32() / motion::TAB.as_secs_f32();
        self.from + (self.to - self.from) * motion::brake(part.min(1.0))
    }

    fn jump(&mut self, to: f32) {
        *self = Self {
            from: to,
            to,
            since: None,
        };
    }

    /// Go to `to`, from wherever it is, unless it is on its way already.
    pub fn aim(&mut self, to: f32) {
        if self.to.is_nan() {
            self.jump(to);
        } else if self.to != to {
            *self = Self {
                from: self.at(),
                to,
                since: Some(Instant::now()),
            };
        }
    }

    pub fn moving(&self) -> bool {
        motion::enabled()
            && self
                .since
                .is_some_and(|since| since.elapsed() < motion::TAB)
    }
}

/// A press on a tab that may take it to another place.
pub(super) struct TabDrag {
    id: ProjectId,
    start: Point<Pixels>,
    pointer: Point<Pixels>,
    /// From the start of the tab to the pointer.
    grab: f32,
    /// Where it was, to put it back.
    origin: usize,
    moved: bool,
    last: Instant,
}

/// What the bar remembers from one frame to the next.
#[derive(Default)]
pub(super) struct Drawn {
    /// Its place and the size of the window. Tabs do not slide when these
    /// change.
    frame: Option<(ProjectBar, f32)>,
    /// Bring the project shown into view.
    pub reveal: bool,
    mark: Slide,
    mark_length: Slide,
    /// Where the tabs end.
    end: Slide,
    /// Widths of names already measured.
    widths: RefCell<HashMap<String, f32>>,
}

/// How the tabs are laid out along the bar.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Layout {
    /// Length of a tab.
    tab: f32,
    gap: f32,
    /// Length of all of them, with the room before the first.
    total: f32,
    /// Length of the part of the bar where they are.
    shown: f32,
}

impl Layout {
    fn new(bar: ProjectBar, tabs: usize, window: f32) -> Self {
        let (room, tab, gap) = match bar {
            ProjectBar::Side => (window - SIDE_END, SQUARE, SQUARE_GAP),
            ProjectBar::Top => {
                let room = window - TOP_END;
                let each = (room - START) / tabs.max(1) as f32 - WIDE_GAP;
                (room, each.floor().clamp(WIDTHS.0, WIDTHS.1), WIDE_GAP)
            }
        };
        let total = START + tabs as f32 * (tab + gap);
        Self {
            tab,
            gap,
            total,
            shown: total.min(room.max(0.0)),
        }
    }

    fn start(&self, index: usize) -> f32 {
        START + index as f32 * (self.tab + self.gap)
    }

    /// Whether they do not fit, so the bar scrolls.
    fn is_full(&self) -> bool {
        self.total > self.shown
    }

    /// The place of a tab whose middle is at `at`.
    fn place(&self, at: f32, tabs: usize) -> usize {
        let place = ((at - START) / (self.tab + self.gap)).floor().max(0.0);
        (place as usize).min(tabs.saturating_sub(1))
    }

    /// How far to scroll so that a tab is whole in view.
    fn reveal(&self, scrolled: f32, index: usize) -> f32 {
        let (start, end) = (self.start(index), self.start(index) + self.tab);
        // Beyond the fading edge.
        let edge = 36.0_f32.min((self.shown - self.tab).max(0.0) / 2.0);
        let most = (self.total - self.shown).max(0.0);
        scrolled
            .min(start - edge)
            .max(end + edge - self.shown)
            .clamp(0.0, most)
    }
}

/// How much of a tab the sliding mark covers.
fn covered_by(mark: (f32, f32), tab: (f32, f32)) -> f32 {
    let shared = (mark.0 + mark.1).min(tab.0 + tab.1) - mark.0.max(tab.0);
    (shared / tab.1.max(1.0)).clamp(0.0, 1.0)
}

impl Shell {
    /// Room the bar takes at the left and at the top of the window.
    pub(super) fn bar_room(&self) -> (f32, f32) {
        match self.projects.bar {
            _ if self.home => (0.0, 0.0),
            ProjectBar::Side => (SIDE, 0.0),
            ProjectBar::Top => (0.0, TOP),
        }
    }

    /// The part of the window beside the bar: left, top, width and height.
    pub(super) fn free_area(&self, window: &Window) -> (f32, f32, f32, f32) {
        let (left, top) = self.bar_room();
        let size = window.viewport_size();
        (
            left,
            top,
            f32::from(size.width) - left,
            f32::from(size.height) - top,
        )
    }

    fn along(&self, at: Point<Pixels>) -> f32 {
        f32::from(match self.projects.bar {
            ProjectBar::Side => at.y,
            ProjectBar::Top => at.x,
        })
    }

    fn bar_length(&self, window: &Window) -> f32 {
        let size = window.viewport_size();
        self.along(designer_ui::point(size.width, size.height))
    }

    /// Where the tab of the project shown is, or will be when it stops: left,
    /// top, width and height.
    pub(super) fn shown_tab(&self) -> (f32, f32, f32, f32) {
        let drawn = &self.projects.drawn;
        let at = drawn.mark.to - self.scrolled();
        match self.projects.bar {
            ProjectBar::Side => (START, at, SQUARE, SQUARE),
            ProjectBar::Top => (at, 4.0, drawn.mark_length.to, TOP - 4.0),
        }
    }

    /// How far the tabs are scrolled.
    fn scrolled(&self) -> f32 {
        -self.along(self.projects.scroll.offset())
    }

    fn scroll_tabs(&self, to: f32) {
        let at = match self.projects.bar {
            ProjectBar::Side => designer_ui::point(px(0.0), px(-to)),
            ProjectBar::Top => designer_ui::point(px(-to), px(0.0)),
        };
        self.projects.scroll.set_offset(at);
    }

    pub(super) fn set_project_bar(
        &mut self,
        bar: ProjectBar,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change_bar(bar);
        self.save_preferences(window);
        cx.notify();
    }

    pub(super) fn change_bar(&mut self, bar: ProjectBar) {
        self.projects.bar = bar;
        self.projects.drag = None;
        self.scroll_tabs(0.0);
        self.projects.drawn.reveal = true;
    }

    // Dragging a tab to another place.

    fn press_tab(
        &mut self,
        id: ProjectId,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The keyboard stays with the project, not with its tab.
        window.prevent_default();
        cx.stop_propagation();
        let Some(origin) = self.projects.index(id) else {
            return;
        };
        let at = self.projects.slots[origin].place.at();
        self.projects.drag = Some(TabDrag {
            id,
            start: event.position,
            pointer: event.position,
            grab: self.along(event.position) + self.scrolled() - at,
            origin,
            moved: false,
            last: Instant::now(),
        });
        self.settled(window, cx, move |this, window, cx| {
            this.activate_project(id, window, cx);
        });
    }

    pub(super) fn tab_drag_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(drag) = &mut self.projects.drag else {
            return;
        };
        if !event.dragging() {
            // Released outside the window.
            return self.end_tab_drag(cx);
        }
        drag.pointer = event.position;
        drag.moved |= far(drag.start, drag.pointer);
        cx.notify();
    }

    /// Leave the tab where it is now.
    pub(super) fn end_tab_drag(&mut self, cx: &mut Context<Self>) {
        if self.projects.drag.take().is_some() {
            cx.notify();
        }
    }

    /// Put the tab back. Returns whether one was being moved.
    pub(super) fn cancel_tab_drag(&mut self) -> bool {
        let Some(drag) = self.projects.drag.take().filter(|drag| drag.moved) else {
            return false;
        };
        if let Some(from) = self.projects.index(drag.id) {
            self.projects.reorder(from, drag.origin);
        }
        true
    }

    /// Where the tab being moved is, along the bar. It takes the place of the
    /// tabs it goes over, and the bar scrolls near its ends.
    fn follow_tab_drag(&mut self, layout: Layout, window: &mut Window) -> Option<f32> {
        let tabs = self.projects.slots.len();
        let drag = self.projects.drag.as_ref().filter(|drag| drag.moved)?;
        let (id, pointer, grab) = (drag.id, self.along(drag.pointer), drag.grab);
        let from = self.projects.index(id)?;
        if layout.is_full() {
            let ends = Bounds::new(
                Point::default(),
                designer_ui::size(px(1.0), px(layout.shown.max(1.0))),
            );
            let by = edge_scroll(px(pointer), ends, drag.last.elapsed());
            let most = layout.total - layout.shown;
            let to = (self.scrolled() - by).clamp(0.0, most);
            if by != 0.0 && to != self.scrolled() {
                self.scroll_tabs(to);
                window.request_animation_frame();
            }
        }
        if let Some(drag) = &mut self.projects.drag {
            drag.last = Instant::now();
        }
        let last = layout.start(tabs - 1);
        let at = (pointer + self.scrolled() - grab).clamp(START / 2.0, last + START / 2.0);
        let to = layout.place(at + layout.tab / 2.0, tabs);
        if to != from {
            self.projects.reorder(from, to);
        }
        Some(at)
    }

    /// Send every tab to its place.
    fn place_tabs(&mut self, layout: Layout, lifted: Option<(ProjectId, f32)>, slide: bool) {
        let active = self.projects.active;
        let projects = &mut self.projects;
        for (index, slot) in projects.slots.iter_mut().enumerate() {
            let start = layout.start(index);
            if let Some((_, at)) = lifted.filter(|(id, _)| *id == slot.id) {
                slot.place.jump(at);
                slot.length.jump(layout.tab);
            } else if slide {
                if slot.length.to.is_nan() {
                    // A new one grows from nothing.
                    slot.length.jump(0.0);
                }
                slot.place.aim(start);
                slot.length.aim(layout.tab);
            } else {
                slot.place.jump(start);
                slot.length.jump(layout.tab);
            }
        }
        let shown = &projects.slots[active];
        let (at, length) = (shown.place, shown.length);
        let drawn = &mut projects.drawn;
        if slide && lifted.is_none_or(|(id, _)| id != shown.id) {
            drawn.mark.aim(at.to);
            drawn.mark_length.aim(length.to);
            drawn.end.aim(layout.shown);
        } else {
            drawn.mark.jump(at.at());
            drawn.mark_length.jump(length.at());
            drawn.end.jump(layout.shown);
        }
    }

    fn tabs_moving(&self) -> bool {
        let drawn = &self.projects.drawn;
        drawn.mark.moving()
            || drawn.mark_length.moving()
            || drawn.end.moving()
            || (self.projects.slots.iter()).any(|slot| slot.place.moving() || slot.length.moving())
    }

    /// The bar, while a project is open.
    pub(super) fn project_bar(
        &mut self,
        window: &mut Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        if self.home {
            self.projects.drawn = Drawn::default();
            return None;
        }
        let bar = self.projects.bar;
        let length = self.bar_length(window);
        let layout = Layout::new(bar, self.projects.slots.len(), length);
        let lifted = self
            .follow_tab_drag(layout, window)
            .and_then(|at| Some((self.projects.drag.as_ref()?.id, at)));
        let frame = Some((bar, length));
        let slide = std::mem::replace(&mut self.projects.drawn.frame, frame) == frame;
        self.place_tabs(layout, lifted, slide);
        let most = (layout.total - layout.shown).max(0.0);
        let mut scrolled = self.scrolled().clamp(0.0, most);
        if std::mem::take(&mut self.projects.drawn.reveal) {
            scrolled = layout.reveal(scrolled, self.projects.active);
        }
        self.scroll_tabs(scrolled);
        if self.tabs_moving() {
            window.request_animation_frame();
        }

        let tabs = self.tabs();
        let names = self.short_names(&tabs);
        let mark = (
            self.projects.drawn.mark.at(),
            self.projects.drawn.mark_length.at(),
        );
        // Only the tabs in view are built.
        let seen = |at: f32, length: f32| {
            at + length >= scrolled - START && at <= scrolled + layout.shown + START
        };
        let side = bar == ProjectBar::Side;
        let along = |this: Div, at: f32, length: f32| {
            if side {
                this.left(px(START)).top(px(at)).w(px(SQUARE)).h(px(length))
            } else {
                this.top(px(4.0)).left(px(at)).h(px(36.0)).w(px(length))
            }
        };
        let radius = if side { 8.0 } else { 7.0 };
        let shown = &tabs[self.projects.active];
        let own = Palette::new(self.accent, shown.screen, self.dark);
        let mut grounds = Vec::new();
        let mut fronts = Vec::new();
        for (index, tab) in tabs.iter().enumerate() {
            let slot = &self.projects.slots[index];
            let (at, length) = (slot.place.at(), slot.length.at());
            let held = lifted.is_some_and(|(id, _)| id == tab.id);
            if held {
                // The place it would take.
                grounds.push(
                    along(div().absolute(), layout.start(index), layout.tab)
                        .rounded(px(radius))
                        .border_1()
                        .border_dashed()
                        .border_color(rgb(palette.text_muted)),
                );
            } else if seen(at, length) {
                grounds.push(
                    along(div().absolute(), at, length)
                        .rounded(px(radius))
                        .border_1()
                        .border_color(rgb(palette.border))
                        .bg(rgb(palette.panel)),
                );
            }
        }
        // The mark is over the grounds and under the names. A tab being moved
        // carries its own.
        let carried = lifted.is_some_and(|(id, _)| id == shown.id);
        let ground = along(div().absolute(), mark.0, mark.1)
            .rounded(px(radius))
            .bg(rgb(own.band))
            .when(carried, |this| {
                this.shadow(vec![raised_shadow(palette, 1.0)])
            });
        let mut held = None;
        for (index, tab) in tabs.iter().enumerate() {
            let slot = &self.projects.slots[index];
            let (at, length) = (slot.place.at(), slot.length.at());
            if !seen(at, length) {
                continue;
            }
            let lit = covered_by(mark, (at, length));
            let front = self.tab_front(
                index,
                tab,
                &names[index],
                (length, lit, own.band_text),
                window,
                palette,
                cx,
            );
            let front = if side {
                front
                    .left(px(START))
                    .top(px(at))
                    .w(px(SQUARE))
                    .h(px(length))
            } else {
                front.top(px(4.0)).left(px(at)).h(px(28.0)).w(px(length))
            };
            if lifted.is_some_and(|(id, _)| id == tab.id) {
                // Over the names of the tabs it passes.
                let color = if carried { own.band } else { palette.panel };
                held = Some(front.bg(rgb(color)));
            } else {
                fronts.push(front);
            }
        }
        let line = side.then(|| {
            div()
                .absolute()
                .left_0()
                .top(px(mark.0 + 8.0))
                .w(px(3.0))
                .h(px((mark.1 - 16.0).max(0.0)))
                .rounded(px(1.5))
                .bg(rgb(own.accent))
        });
        let strip = div()
            .relative()
            .flex_none()
            .map(|this| {
                if side {
                    this.w(px(SIDE)).h(px(layout.total))
                } else {
                    this.h(px(TOP)).w(px(layout.total))
                }
            })
            .children(grounds)
            .child(ground)
            .children(line)
            .children(fronts)
            .children(held);
        let end = self.projects.drawn.end.at();
        let list = (0..tabs.len())
            .map(|index| FocusItem::Project(self.projects.slots[index].id))
            .collect();
        let view = if side {
            self.vertical_list(list, cx)
        } else {
            self.tab_list(list, cx)
        }
        .id("projects")
        .absolute()
        .left_0()
        .top_0()
        .flex()
        .track_scroll(&self.projects.scroll)
        .map(|this| {
            if side {
                this.w(px(SIDE)).h(px(end)).overflow_y_scroll()
            } else {
                this.h(px(TOP)).w(px(end)).overflow_x_scroll()
            }
        })
        .child(strip);
        let add = icon_button(
            "new-project",
            Icon::Plus,
            strings::new_project(),
            palette,
            false,
        )
        .absolute()
        .on_click(cx.listener(|this, _, window, cx| {
            this.begin(Pending::New, window, cx);
        }));
        let whole = div()
            .id("project-bar")
            .absolute()
            .left_0()
            .top_0()
            .overflow_hidden()
            .bg(rgb(palette.app));
        let line = || div().absolute().bg(rgb(palette.border));
        Some(if side {
            whole
                .w(px(SIDE))
                .h_full()
                .child(view)
                .children(self.more(layout, scrolled, palette))
                .child(
                    line()
                        .left(px(14.0))
                        .top(px(end + 4.0))
                        .w(px(28.0))
                        .h(px(1.0)),
                )
                .child(add.left(px(START)).top(px(end + 12.0)).size(px(SQUARE)))
                .child(line().right_0().top_0().w(px(1.0)).h_full())
        } else {
            whole
                .w_full()
                .h(px(TOP))
                .child(view)
                .children(self.more(layout, scrolled, palette))
                .child(
                    line()
                        .left(px(end + 6.0))
                        .top(px(8.0))
                        .w(px(1.0))
                        .h(px(16.0)),
                )
                .child(
                    add.left(px(end + 10.0))
                        .top(px(2.0))
                        .size(px(28.0))
                        .min_h(px(28.0)),
                )
        })
    }

    /// The short names, numbered in the order the projects were opened, so
    /// that moving a tab does not rename it.
    fn short_names(&self, tabs: &[Tab]) -> Vec<ShortName> {
        let mut order: Vec<usize> = (0..tabs.len()).collect();
        order.sort_by_key(|index| tabs[*index].id);
        let names: Vec<&str> = order.iter().map(|&index| &*tabs[index].name).collect();
        let mut found: Vec<_> = order.iter().copied().zip(short_names(&names)).collect();
        found.sort_by_key(|(index, _)| *index);
        found.into_iter().map(|(_, name)| name).collect()
    }

    /// Fading edges and a thin mark of what is in view, only when the tabs
    /// do not fit.
    fn more(&self, layout: Layout, scrolled: f32, palette: &Palette) -> Vec<Div> {
        if !layout.is_full() {
            return Vec::new();
        }
        let side = self.projects.bar == ProjectBar::Side;
        let blend = |angle: f32| {
            let color = |alpha: u32| designer_ui::rgba((palette.app << 8) | alpha);
            designer_ui::linear_gradient(
                angle,
                designer_ui::linear_color_stop(color(0), 0.0),
                designer_ui::linear_color_stop(color(255), 1.0),
            )
        };
        let edge = |at: f32, angle: f32| {
            let edge = div().absolute().bg(blend(angle));
            if side {
                edge.left_0().top(px(at)).w(px(SIDE - 1.0)).h(px(36.0))
            } else {
                edge.top_0().left(px(at)).h(px(TOP)).w(px(40.0))
            }
        };
        let mut parts = Vec::new();
        if scrolled > 0.5 {
            parts.push(edge(0.0, if side { 0.0 } else { 270.0 }));
        }
        if scrolled < layout.total - layout.shown - 0.5 {
            let length = if side { 36.0 } else { 40.0 };
            parts.push(edge(layout.shown - length, if side { 180.0 } else { 90.0 }));
        }
        let track = layout.shown - 8.0;
        let (start, length) = (
            4.0 + scrolled / layout.total * track,
            layout.shown / layout.total * track,
        );
        let thumb = div().absolute().rounded(px(1.5));
        parts.push(if side {
            thumb
                .left(px(51.0))
                .top(px(start))
                .w(px(3.0))
                .h(px(length))
                .bg(rgb(palette.border))
        } else {
            thumb
                .top_0()
                .left(px(start))
                .h(px(2.0))
                .w(px(length))
                .opacity(0.6)
                .bg(rgb(palette.text_muted))
        });
        parts
    }

    /// Width of a name over the header.
    fn name_width(&self, name: &str, window: &Window) -> f32 {
        let mut widths = self.projects.drawn.widths.borrow_mut();
        if let Some(width) = widths.get(name) {
            return *width;
        }
        if widths.len() > 1000 {
            widths.clear();
        }
        let mut font = window.text_style().font();
        font.weight = designer_ui::FontWeight::SEMIBOLD;
        let run = designer_ui::TextRun {
            len: name.len(),
            font,
            color: rgb(0).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line =
            window
                .text_system()
                .shape_line(name.to_owned().into(), px(TEXT.1), &[run], None);
        let width = f32::from(line.x_for_index(name.len()));
        widths.insert(name.to_owned(), width);
        width
    }

    /// What a tab says and does. `look` is its length, how much of it is lit
    /// by the mark and the text color over the mark.
    #[allow(clippy::too_many_arguments)]
    fn tab_front(
        &self,
        index: usize,
        tab: &Tab,
        name: &ShortName,
        (length, lit, bright): (f32, f32, u32),
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = tab.id;
        let side = self.projects.bar == ProjectBar::Side;
        let active = index == self.projects.active;
        let color = theme::mix(palette.text_muted, bright, lit);
        let dot = if self.dark || (lit > 0.5 && bright > 0x80_8080) {
            UNSAVED.0
        } else {
            UNSAVED.1
        };
        let mut about = tab.name.clone();
        if tab.dirty {
            about.push_str(strings::unsaved_mark());
        }
        let front = div()
            .id(("project", id.0))
            .group(TAB)
            .track_focus(&self.item_handle(FocusItem::Project(id), cx))
            .absolute()
            .rounded(px(if side { 8.0 } else { 7.0 }))
            .border_1()
            .border_color(transparent_black())
            .focus(|style| style.border_color(rgb(palette.focus_ring)))
            .cursor_pointer()
            .text_color(rgb(color))
            .when(
                self.projects.drag.as_ref().is_none_or(|d| !d.moved),
                |this| this.tooltip(tooltip(about, palette)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.press_tab(id, event, window, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.close_project(id, window, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.projects.menu = Some((id, event.position));
                    cx.notify();
                }),
            )
            // With the keyboard: the pointer already showed it when pressed.
            .on_click(cx.listener(move |this, _, window, cx| {
                this.settled(window, cx, move |this, window, cx| {
                    this.activate_project(id, window, cx);
                });
            }));
        // In a narrow tab the button would cover the name, so it waits there.
        let mut roomy = !side && active && !tab.dirty;
        let front = if side {
            let (first, second) = name.lines();
            let line = |text: String| div().flex().items_center().h(px(14.0)).child(text);
            let size = if second.is_some() { TEXT.0 } else { TEXT.1 };
            front
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .text_size(px(size))
                .font_weight(designer_ui::FontWeight::SEMIBOLD)
                // It grows with the tab.
                .opacity((length / SQUARE).clamp(0.0, 1.0))
                .child(line(first))
                .children(second.map(line))
        } else {
            let ending = if active || tab.dirty { 34.0 } else { 22.0 };
            // The width it goes to, so that a name does not change on the way.
            let room = self.projects.slots[index].length.to - ending;
            let shown = name.fitted(|name| self.name_width(name, window) <= room);
            roomy &= self.name_width(&shown, window) <= room;
            front
                .flex()
                .items_center()
                .pl(px(10.0))
                .text_size(px(TEXT.1))
                .overflow_hidden()
                .when(active, |this| {
                    this.font_weight(designer_ui::FontWeight::SEMIBOLD)
                })
                .child(div().min_w_0().truncate().child(shown))
        };
        let close = div()
            .id(("close-project", id.0))
            .absolute()
            .flex()
            .items_center()
            .justify_center()
            .size(px(18.0))
            .rounded(px(9.0))
            .map(|this| {
                if side {
                    this.right(px(-3.0))
                        .top(px(-3.0))
                        .bg(rgb(palette.raised))
                        .border_1()
                        .border_color(rgb(palette.border))
                } else {
                    this.right(px(6.0)).top(px(4.0)).bg(rgb(theme::mix(
                        palette.panel,
                        palette.band,
                        lit,
                    )))
                }
            })
            // Over the header the project shown offers it while it fits.
            .when(!roomy, |this| {
                this.opacity(0.0)
                    .group_hover(TAB, |style| style.opacity(1.0))
            })
            .child(
                icon_image(Icon::Close, if side { palette.text } else { color })
                    .size(px(if side { 10.0 } else { 12.0 })),
            )
            .tooltip(tooltip(strings::close_project(), palette))
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.close_project(id, window, cx);
            }));
        let mark = tab.dirty.then(|| {
            div()
                .absolute()
                .size(px(6.0))
                .rounded(px(3.0))
                .bg(rgb(dot))
                .map(|this| {
                    if side {
                        this.right(px(2.0)).top(px(3.0))
                    } else {
                        this.right(px(12.0)).top(px(10.0))
                    }
                })
                .group_hover(TAB, |style| style.opacity(0.0))
        });
        front.children(mark).child(close)
    }

    /// The menu of a tab.
    pub(super) fn project_menu_view(
        &self,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (id, at) = self.projects.menu?;
        self.projects.index(id)?;
        let close = MenuItem::new(
            Icon::Close,
            strings::close_project(),
            "Ctrl+W",
            move |this, window, cx| this.close_project(id, window, cx),
        );
        let mut moves = Vec::new();
        // Alone it already has a window for itself.
        if self.projects.slots.len() > 1 {
            moves.push(MenuItem::new(
                Icon::Window,
                strings::move_to_new_window(),
                "",
                move |this, _, cx| this.move_to_new_window(id, cx),
            ));
        }
        for (other, name) in self.desktop.others() {
            moves.push(MenuItem::new(
                Icon::ToWindow,
                strings::move_to_window(&name),
                "",
                move |this, window, cx| this.give_project(id, other, window, cx),
            ));
        }
        Some(self.popup_menu(at, vec![vec![close], moves], window, palette, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn square_tabs_scroll_only_when_the_window_is_full() {
        let few = Layout::new(ProjectBar::Side, 3, 900.0);
        assert!(!few.is_full());
        assert_eq!(few.shown, 8.0 + 3.0 * 44.0);
        assert_eq!(few.start(2), 96.0);
        let many = Layout::new(ProjectBar::Side, 30, 900.0);
        assert!(many.is_full());
        assert_eq!(many.shown, 840.0);
    }

    #[test]
    fn wide_tabs_narrow_before_they_scroll() {
        let mut last = f32::MAX;
        for tabs in 1..40 {
            let layout = Layout::new(ProjectBar::Top, tabs, 1440.0);
            assert!(layout.tab <= last && layout.tab >= WIDTHS.0);
            // It scrolls only at the narrowest.
            assert!(!layout.is_full() || layout.tab == WIDTHS.0);
            last = layout.tab;
        }
        assert_eq!(Layout::new(ProjectBar::Top, 3, 1440.0).tab, WIDTHS.1);
        assert!(Layout::new(ProjectBar::Top, 39, 1440.0).is_full());
    }

    #[test]
    fn the_project_shown_is_always_whole_in_view() {
        for (bar, window) in [(ProjectBar::Side, 560.0), (ProjectBar::Top, 390.0)] {
            let layout = Layout::new(bar, 30, window);
            let mut scrolled = 0.0;
            for index in (0..30).chain((0..30).rev()).chain([29, 0, 15]) {
                scrolled = layout.reveal(scrolled, index);
                assert!(scrolled <= layout.start(index));
                assert!(scrolled + layout.shown >= layout.start(index) + layout.tab);
                assert!((0.0..=layout.total - layout.shown).contains(&scrolled));
            }
            // What is in view already does not move.
            assert_eq!(layout.reveal(scrolled, 15), scrolled);
        }
    }

    #[test]
    fn a_dragged_tab_takes_the_place_under_its_middle() {
        let layout = Layout::new(ProjectBar::Side, 4, 900.0);
        for index in 0..4 {
            assert_eq!(layout.place(layout.start(index) + 20.0, 4), index);
        }
        assert_eq!(layout.place(-50.0, 4), 0);
        assert_eq!(layout.place(5000.0, 4), 3);
    }

    #[test]
    fn what_the_mark_leaves_dims_as_much_as_what_it_reaches_lights() {
        assert_eq!(covered_by((8.0, 40.0), (8.0, 40.0)), 1.0);
        assert_eq!(covered_by((8.0, 40.0), (52.0, 40.0)), 0.0);
        assert_eq!(covered_by((28.0, 40.0), (8.0, 40.0)), 0.5);
    }

    #[test]
    fn a_slide_starts_where_it_is_and_ends_where_it_goes() {
        let mut slide = Slide::default();
        slide.aim(10.0);
        // The first place needs no move.
        assert_eq!((slide.at(), slide.moving()), (10.0, false));
        slide.aim(50.0);
        assert!(slide.at() < 50.0 || !motion::enabled());
        slide.since = slide.since.map(|since| since - motion::TAB * 2);
        assert_eq!((slide.at(), slide.moving()), (50.0, false));
    }
}
