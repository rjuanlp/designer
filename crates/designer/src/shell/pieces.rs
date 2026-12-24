//! The panels that float over the canvas: where they are, how they are
//! carried, and how they dock in the properties. What each one has inside is
//! in `pieces_body`.

use super::*;
use crate::motion;
use designer_engine::{
    arrangement::{Arrangement, Arrangements, Docked, Group, Mode, Side, Stack},
    preferences::PanelKind,
};

/// Height of the heading of a panel.
pub(super) const HEAD: f32 = 36.0;
/// Room between panels, and around what they have inside.
pub(super) const GAP: f32 = metrics::SPACE_S;
/// How close to a line a panel must be to line up with it.
const NEAR: f32 = 14.0;
/// How far the pointer must go to carry something instead of pressing it.
pub(super) const CARRY: f32 = 4.0;
/// Usual height of what the layers have inside in focus.
const FOCUS_TREE: f32 = 340.0;
/// Tallest something is while it is carried.
const CARRIED: f32 = 300.0;
/// Room at the left of the first tab.
const TAB_LEFT: f32 = 6.0;
/// Narrowest something that floats can be.
const LEAST_WIDTH: f32 = 160.0;
/// How close to an edge, as a part of the room, something is at it.
const AT_EDGE: f32 = 0.002;
/// How far over or under a panel another one stays joined to it.
const JOIN: f32 = 40.0;
/// Height of the place shown in the properties for what is about to dock.
const SLOT: f32 = 76.0;
/// How long a panel that was already open lights up.
const FLASH: Duration = Duration::from_millis(900);

/// Size of the menu of panels.
const MENU_WIDTH: f32 = 212.0;
const MENU_ROW: f32 = 30.0;

/// A part of the canvas, from its top left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Area {
    pub fn new((x, y): (f32, f32), (w, h): (f32, f32)) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    /// The area that has both.
    pub fn with(self, other: Self) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        let (right, bottom) = (
            self.right().max(other.right()),
            self.bottom().max(other.bottom()),
        );
        Self::new((x, y), (right - x, bottom - y))
    }

    pub fn moved(self, (x, y): (f32, f32)) -> Self {
        Self::new((self.x + x, self.y + y), (self.w, self.h))
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    /// Whether there is less than `gap` between two of them.
    pub fn near(self, other: Self, gap: f32) -> bool {
        self.x < other.right() + gap
            && other.x < self.right() + gap
            && self.y < other.bottom() + gap
            && other.y < self.bottom() + gap
    }

    pub fn holds(self, (x, y): (f32, f32)) -> bool {
        (self.x..self.right()).contains(&x) && (self.y..self.bottom()).contains(&y)
    }
}

/// Keep a length inside the canvas, with its margin.
fn keep(at: f32, length: f32, room: f32) -> f32 {
    let margin = metrics::FLOAT_MARGIN;
    at.min(room - length - margin).max(margin)
}

/// The usual width of a panel.
pub(super) fn width(kind: PanelKind) -> f32 {
    use PanelKind as P;
    match kind {
        P::Colors | P::Align => 176.0,
        P::Live | P::Curves | P::Properties | P::Interactions => metrics::INSPECTOR_WIDTH,
        P::Layers | P::Pages | P::States => metrics::LAYERS_WIDTH,
        P::Timeline => 760.0,
        kind if kind.is_section() => metrics::INSPECTOR_WIDTH,
        _ => 208.0,
    }
}

/// Where a panel is lined up when it is let go at a point: with the margins of
/// the canvas and with the sides of the other panels.
pub(super) fn settle(
    at: (f32, f32),
    size: (f32, f32),
    others: &[Area],
    canvas: (f32, f32),
) -> (f32, f32) {
    let margin = metrics::FLOAT_MARGIN;
    let own = Area::new(at, size);
    let mut across = vec![margin, canvas.0 - size.0 - margin];
    let mut down = vec![margin, canvas.1 - size.1 - margin];
    for other in others.iter().filter(|other| other.near(own, NEAR + GAP)) {
        across.extend([
            other.x,
            other.right() - size.0,
            other.right() + GAP,
            other.x - size.0 - GAP,
        ]);
        down.extend([
            other.y,
            other.bottom() + GAP,
            other.y - size.1 - GAP,
            other.bottom() - size.1,
        ]);
    }
    let line = |at: f32, lines: Vec<f32>| {
        (lines.into_iter())
            .filter(|line| (line - at).abs() < NEAR)
            .min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs()))
            .unwrap_or(at)
    };
    (
        keep(line(at.0, across), size.0, canvas.0),
        keep(line(at.1, down), size.1, canvas.1),
    )
}

/// Whether the timeline of an interface, this wide, has the curves at a side.
fn curves_fit(interface: Interface, width: f32) -> bool {
    match interface {
        Interface::Clear => true,
        Interface::Focus => false,
        Interface::ByHand => crate::theme::layout_mode(width) == crate::theme::LayoutMode::Wide,
    }
}

/// A free place for a panel: down the left side and then down the right one.
fn free_spot(size: (f32, f32), taken: &[Area], canvas: (f32, f32)) -> (f32, f32) {
    let margin = metrics::FLOAT_MARGIN;
    for x in [margin, canvas.0 - size.0 - margin] {
        let mut y = margin;
        while y + size.1 + margin <= canvas.1 {
            let here = Area::new((x, y), size);
            let Some(below) = (taken.iter())
                .filter(|other| other.near(here, GAP - 0.5))
                .map(|other| other.bottom() + GAP)
                .reduce(f32::max)
            else {
                return (x, y);
            };
            y = below;
        }
    }
    // Beside what is at the sides.
    for other in taken {
        for x in [other.right() + GAP, other.x - size.0 - GAP] {
            let here = Area::new((x, margin.max(other.y)), size);
            let inside = x >= margin
                && here.right() + margin <= canvas.0
                && here.bottom() + margin <= canvas.1;
            if inside && !taken.iter().any(|other| other.near(here, GAP - 0.5)) {
                return (here.x, here.y);
            }
        }
    }
    // No room is left: a little further each time, so none is hidden whole.
    let step = 24.0 * (taken.len() % 6) as f32;
    (
        keep(margin + step, size.0, canvas.0),
        keep(margin + step, size.1, canvas.1),
    )
}

/// Where something goes to leave a place free, by the shortest way. Nowhere
/// if it is not there, or if there is no room beside it.
pub(super) fn step_aside(
    own: Area,
    place: Area,
    taken: &[Area],
    canvas: (f32, f32),
) -> Option<Area> {
    if !own.near(place, GAP - 0.5) {
        return None;
    }
    let margin = metrics::FLOAT_MARGIN;
    [
        (place.x - GAP - own.w, own.y),
        (place.right() + GAP, own.y),
        (own.x, place.y - GAP - own.h),
        (own.x, place.bottom() + GAP),
    ]
    .into_iter()
    .map(|at| Area::new(at, (own.w, own.h)))
    .filter(|area| {
        area.x >= margin - 0.5
            && area.y >= margin - 0.5
            && area.right() + margin <= canvas.0 + 0.5
            && area.bottom() + margin <= canvas.1 + 0.5
            && !taken.iter().any(|other| other.near(*area, GAP - 0.5))
    })
    .min_by(|a, b| {
        let away = |area: &Area| (area.x - own.x).abs() + (area.y - own.y).abs();
        away(a).total_cmp(&away(b))
    })
}

/// Where a panel is kept: across, as a part of the room it has, so that what
/// is at a side stays there when the window changes.
fn stored(at: (f32, f32), size: (f32, f32), canvas: (f32, f32)) -> (f32, f32) {
    let room = canvas.0 - size.0 - 2.0 * metrics::FLOAT_MARGIN;
    let x = if room > 0.0 {
        ((at.0 - metrics::FLOAT_MARGIN) / room).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (x, at.1)
}

fn shown(place: (f32, f32), size: (f32, f32), canvas: (f32, f32)) -> (f32, f32) {
    let margin = metrics::FLOAT_MARGIN;
    let room = (canvas.0 - size.0 - 2.0 * margin).max(0.0);
    (
        margin + place.0.clamp(0.0, 1.0) * room,
        keep(place.1, size.1, canvas.1),
    )
}

/// Give each of these heights what it wants, or take from all of them, as
/// far as the least of each one, what does not fit.
fn squeeze(wants: &[(f32, f32)], room: f32) -> Vec<f32> {
    let part = gives(wants, room);
    (wants.iter())
        .map(|(want, least)| want - (want - least) * part)
        .collect()
}

/// How much, of what is between their least and what they want, all of them
/// lose to fit in the room.
fn gives(wants: &[(f32, f32)], room: f32) -> f32 {
    let total: f32 = wants.iter().map(|(want, _)| want).sum();
    let slack: f32 = wants.iter().map(|(want, least)| want - least).sum();
    if slack > 0.0 {
        ((total - room).max(0.0) / slack).min(1.0)
    } else {
        0.0
    }
}

/// What the sides of a panel take from what it shows.
const INSIDE: f32 = 22.0;

/// What floats, with its place and the height of each of its groups.
struct Laid {
    stack: Stack,
    area: Area,
    heights: Vec<f32>,
}

impl Laid {
    /// Where the group of a panel is.
    fn group(&self, kind: PanelKind) -> Option<Area> {
        let mut y = self.area.y;
        for (group, height) in self.stack.groups.iter().zip(&self.heights) {
            if group.tabs.contains(&kind) {
                return Some(Area::new((self.area.x, y), (self.area.w, *height)));
            }
            y += height + GAP;
        }
        None
    }
}

/// The order of the sections of the properties and what is docked among them.
/// What was under a section that is not there goes under the one before.
fn order(sections: &[PanelKind], docked: &[Docked]) -> Vec<PanelKind> {
    let mut all = Vec::new();
    for under in 0..=PanelKind::SECTIONS.len() {
        let section = under.checked_sub(1).map(|at| PanelKind::SECTIONS[at]);
        all.extend(section.filter(|section| sections.contains(section)));
        let here = docked
            .iter()
            .filter(|place| usize::from(place.under) == under);
        all.extend(here.map(|place| place.kind));
    }
    all
}

impl Screen {
    /// What its arrangements are for.
    pub(super) fn mode(self) -> Mode {
        match self {
            Self::Design => Mode::Design,
            Self::Animate => Mode::Animate,
            Self::Preview => Mode::Prototype,
        }
    }
}

/// What is under the pointer.
#[derive(Clone)]
pub(super) struct PieceDrag {
    pub stack: Stack,
    /// The panel shown in it.
    kind: PanelKind,
    /// Whether it was taken by the heading and not by a tab.
    whole: bool,
    /// From its corner to the pointer.
    grab: (f32, f32),
    start: Point<Pixels>,
    pub at: Point<Pixels>,
    pub moved: bool,
}

/// Where a carried panel would stay.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Landing {
    Float(f32, f32),
    Dock(Option<PanelKind>),
    /// A section goes back to its place in the properties.
    Home,
    /// With the tabs of the group of another panel.
    Join(PanelKind),
    /// In the stack of another one, under it or over it.
    Attach(PanelKind, bool),
    /// The curves go back beside the timeline.
    Timeline,
    /// At a side, before the group in that position.
    Beside(Side, usize),
}

/// A corner and a size.
type Placed = ((f32, f32), (f32, f32));
type Places = Rc<RefCell<HashMap<PanelKind, Bounds<Pixels>>>>;
type Heights = Rc<RefCell<HashMap<PanelKind, f32>>>;

/// Everything about the panels of a window.
#[derive(Default)]
pub(super) struct Pieces {
    /// Where the panels are in each interface and mode.
    pub all: Arrangements,
    /// Where the groups that float are painted, in the window, by the panel
    /// each one shows.
    pub areas: Places,
    /// Where the tabs are painted.
    tabs: Places,
    /// Where the timeline is painted, in the window.
    pub timeline: Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    /// Where the sections and what is docked are, in the properties.
    column: Places,
    /// Where the properties are, while they are shown.
    properties: Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    /// What is under the header, while the panels are at its sides.
    pub room: std::cell::Cell<Option<Placed>>,
    /// An edge being moved.
    pub stretch: Option<super::sides::Stretch>,
    /// The panel whose tab has its menu open, and where.
    pub tab_menu: Option<(PanelKind, Point<Pixels>)>,
    /// Where the panels float, in the window.
    pub canvas: std::cell::Cell<Option<Placed>>,
    /// What is seen of the canvas between the panels, in the window.
    pub stage: std::cell::Cell<Option<Placed>>,
    /// Whether the panels of every arrangement are among those that are moved.
    /// Otherwise each interface draws them.
    pub whole: std::cell::Cell<bool>,
    /// The height of all the tree of layers.
    pub tree: std::cell::Cell<f32>,
    /// The height of all that some panels have inside.
    naturals: Heights,
    /// A group that has just been folded or unfolded, by one of its panels.
    folding: Option<(PanelKind, Instant)>,
    pub drag: Option<PieceDrag>,
    pub menu: bool,
    /// Panels that have just opened, and one that already was.
    pub since: HashMap<PanelKind, Instant>,
    flash: Option<(PanelKind, Instant)>,
    /// Whether the preferences have to be saved.
    pub unsaved: bool,
    pub inside: pieces_body::Inside,
}

impl Pieces {
    /// Whether no panel is being carried nor resized.
    pub fn at_rest(&self) -> bool {
        self.stretch.is_none() && !self.drag.as_ref().is_some_and(|drag| drag.moved)
    }

    pub fn new(all: Arrangements, mine: designer_engine::preferences::Mine) -> Self {
        let mut inside = pieces_body::Inside::default();
        inside.mine = mine;
        Self {
            all,
            inside,
            ..Default::default()
        }
    }

    /// Where the group that shows a panel floats, in the window.
    pub fn area(&self, kind: PanelKind) -> Option<Area> {
        self.areas.borrow().get(&kind).copied().map(Area::from)
    }

    pub fn tab_area(&self, kind: PanelKind) -> Option<Area> {
        self.tabs.borrow().get(&kind).copied().map(Area::from)
    }
}

impl From<Bounds<Pixels>> for Area {
    fn from(bounds: Bounds<Pixels>) -> Self {
        let (at, size) = (bounds.origin, bounds.size);
        Self::new(
            (f32::from(at.x), f32::from(at.y)),
            (f32::from(size.width), f32::from(size.height)),
        )
    }
}

/// Remember where an element is painted.
fn record(places: &Places, kind: PanelKind) -> impl IntoElement + use<> {
    let places = places.clone();
    canvas(
        move |bounds, _, _| {
            places.borrow_mut().insert(kind, bounds);
        },
        |_, (), _, _| (),
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// A yes or no, as a switch.
pub(super) fn switch(on: bool, palette: &Palette) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .w(px(30.0))
        .h(px(16.0))
        .px(px(2.0))
        .rounded_full()
        .bg(rgb(if on { palette.selected } else { palette.border }))
        .when(on, |this| this.justify_end())
        .child(div().size(px(12.0)).rounded_full().bg(rgb(if on {
            palette.selected_text
        } else {
            palette.text
        })))
}

/// The parts of a section of the properties.
pub(super) struct Section {
    pub kind: PanelKind,
    pub title: SharedString,
    pub action: Option<AnyElement>,
    pub rows: Vec<AnyElement>,
}

impl Shell {
    /// Where the panels are now.
    pub(super) fn panels(&self) -> &Arrangement {
        self.pieces.all.of(self.interface, self.screen.mode())
    }

    pub(super) fn panels_mut(&mut self) -> &mut Arrangement {
        (self.pieces.all).of_mut(self.interface, self.screen.mode())
    }

    /// What floats, the one on top last, in the place where the panels do.
    /// Without what there is nothing to show in, unless `all`.
    fn laid(&self, own: &Arrangement, all: bool) -> Vec<Laid> {
        let canvas = (self.pieces.canvas.get()).map_or((900.0, 700.0), |(_, size)| size);
        let whole = self.pieces.whole.get();
        (own.floating.iter())
            .filter(|stack| {
                let main = |kind: &PanelKind| PanelKind::MAIN.contains(kind);
                whole || !stack.kinds().iter().any(main)
            })
            .filter_map(|stack| {
                let mut stack = stack.clone();
                if !all {
                    stack.groups.retain(|group| !self.has_nothing(group));
                }
                stack.front()?;
                let size = self.stack_size(&stack);
                let area = Area::new(shown((stack.x, stack.y), size, canvas), size);
                let heights = self.heights(&stack);
                Some(Laid {
                    stack,
                    area,
                    heights,
                })
            })
            .collect()
    }

    /// Whether a group only has the properties, and there are none: the clear
    /// canvas does not show it then.
    fn has_nothing(&self, group: &Group) -> bool {
        self.interface == Interface::Clear
            && group.tabs == [PanelKind::properties(self.screen.mode())]
            && self.selection.is_none()
            && !self.page_card
            && !self.wants_properties()
    }

    /// The room that the panels take at the left and at the right, when they
    /// are at the edges.
    pub(super) fn side_insets(&self) -> [f32; 2] {
        let mut insets = [0.0_f32; 2];
        for laid in self.laid(self.panels(), true) {
            if !(laid.stack.kinds().iter()).any(|kind| PanelKind::MAIN.contains(kind)) {
                continue;
            }
            let taken = laid.area.w + metrics::FLOAT_MARGIN;
            if laid.stack.x <= AT_EDGE {
                insets[0] = insets[0].max(taken);
            } else if laid.stack.x >= 1.0 - AT_EDGE {
                insets[1] = insets[1].max(taken);
            }
        }
        insets
    }

    /// Whether a panel is open in this mode, wherever it is.
    pub(super) fn piece_shown(&self, kind: PanelKind) -> bool {
        self.panels().holds(kind)
    }

    /// The panels of this mode that can be opened and closed.
    fn listed(&self) -> Vec<PanelKind> {
        let hand = self.at_hand();
        let main = (PanelKind::MAIN.into_iter())
            // The timeline is always there in the others.
            .filter(|kind| hand || self.pieces.whole.get() && *kind != PanelKind::Timeline);
        (main.chain(PanelKind::TOOLS))
            .filter(|kind| kind.belongs(self.screen.mode()))
            .collect()
    }

    /// The panels of this mode, and whether each one is open.
    pub(super) fn pieces_told(&self) -> Vec<(PanelKind, bool)> {
        (self.listed().into_iter())
            .map(|kind| (kind, self.piece_shown(kind)))
            .collect()
    }

    /// Whether some panel is docked in the properties of this mode, or may be
    /// about to.
    pub(super) fn wants_properties(&self) -> bool {
        (self.pieces.drag.as_ref()).is_some_and(|drag| drag.moved)
            || !self.panels().docked.is_empty()
    }

    /// Whether the curves are beside the timeline, and not being taken out.
    pub(super) fn curves_beside(&self) -> bool {
        !self.panels().holds(PanelKind::Curves) && !self.piece_carried(PanelKind::Curves)
    }

    fn piece_carried(&self, kind: PanelKind) -> bool {
        (self.pieces.drag.as_ref())
            .is_some_and(|drag| drag.moved && drag.stack.kinds().contains(&kind))
    }

    /// The height that a group would have, alone.
    fn wanted(&self, group: &Group, room: f32) -> (f32, f32) {
        if group.folded {
            return (HEAD, HEAD);
        }
        let body = group
            .size
            .unwrap_or_else(|| self.natural(group.front().unwrap_or(PanelKind::Layers)));
        let want = (HEAD + body).min(room.max(HEAD + sides::LEAST_BODY));
        (want, want.min(HEAD + sides::LEAST_BODY))
    }

    /// The height of what a panel has inside, when nobody chose another one.
    fn natural(&self, kind: PanelKind) -> f32 {
        use PanelKind as P;
        let inside = || self.pieces.naturals.borrow().get(&kind).copied();
        let hand = !self.pieces.whole.get() || self.at_hand();
        match kind {
            kind if hand && P::MAIN.contains(&kind) => sides::floating_height(kind),
            // Short at first in focus: another one goes under it.
            P::Layers if self.interface == Interface::Focus => {
                self.pieces.tree.get().min(FOCUS_TREE)
            }
            P::Layers => self.pieces.tree.get(),
            P::Pages | P::States => clear_view::STRIP,
            P::Properties | P::Interactions => inside().unwrap_or(420.0),
            // Up to the room there is, as it is drawn.
            _ => inside().unwrap_or(144.0),
        }
    }

    /// The height of each group of what floats. All of them fit in the room
    /// there is.
    fn heights(&self, stack: &Stack) -> Vec<f32> {
        let canvas = (self.pieces.canvas.get()).map_or((900.0, 700.0), |(_, size)| size);
        let gaps = GAP * stack.groups.len().saturating_sub(1) as f32;
        let room = canvas.1 - 2.0 * metrics::FLOAT_MARGIN - gaps;
        let of = |groups: &[Group]| {
            let wants: Vec<_> = (groups.iter())
                .map(|group| self.wanted(group, room))
                .collect();
            squeeze(&wants, room)
        };
        let now = of(&stack.groups);
        let Some((kind, since)) = self.pieces.folding else {
            return now;
        };
        let mut groups = stack.groups.clone();
        let Some(group) = groups.iter_mut().find(|group| group.tabs.contains(&kind)) else {
            return now;
        };
        // On its way from how it was.
        group.folded = !group.folded;
        let part = font_search::appeared(since, motion::OPEN).min(1.0);
        (of(&groups).into_iter().zip(now))
            .map(|(before, now)| before + (now - before) * part)
            .collect()
    }

    /// Fold a group that floats to its heading, or unfold it.
    pub(super) fn fold_group(&mut self, kind: PanelKind, cx: &mut Context<Self>) {
        if self.panels().stack(kind).is_none() {
            return;
        }
        if let Some(group) = self.panels_mut().group_mut(kind) {
            group.folded = !group.folded;
            self.pieces.folding = Some((kind, Instant::now()));
            self.pieces.unsaved = true;
        }
        cx.notify();
    }

    /// Remember the height of all that a panel has inside, and `more`.
    pub(super) fn natural_height(&self, kind: PanelKind, more: f32) -> impl IntoElement + use<> {
        let heights = self.pieces.naturals.clone();
        canvas(
            move |bounds, window, _| {
                let height = f32::from(bounds.size.height) + more;
                let old = heights.borrow_mut().insert(kind, height);
                if old.is_none_or(|old| (old - height).abs() > 0.5) {
                    window.request_animation_frame();
                }
            },
            |_, (), _, _| (),
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// The width of what floats. The ones at the edges leave some canvas
    /// between them.
    fn stack_width(&self, stack: &Stack) -> f32 {
        let usual = stack.kinds().into_iter().map(width).fold(0.0, f32::max);
        let want = stack.width.unwrap_or(usual);
        let canvas = (self.pieces.canvas.get()).map_or(900.0, |(_, size)| size.0);
        if !self.pieces.whole.get() || self.at_hand() {
            return want;
        }
        let least = |stack: &Stack| {
            let least = stack.kinds().into_iter().map(sides::least_width);
            least.fold(0.0, f32::max)
        };
        let edge = |at_left: bool| {
            (self.panels().floating.iter())
                .filter(|own| {
                    let edge = if at_left {
                        own.x <= AT_EDGE
                    } else {
                        own.x >= 1.0 - AT_EDGE
                    };
                    edge && own
                        .kinds()
                        .iter()
                        .any(|kind| PanelKind::MAIN.contains(kind))
                })
                .map(|own| {
                    let usual = own.kinds().into_iter().map(width).fold(0.0, f32::max);
                    (own.width.unwrap_or(usual), least(own))
                })
                .fold((0.0_f32, 0.0_f32), |all, own| {
                    (all.0.max(own.0), all.1.max(own.1))
                })
        };
        let (left, right) = (edge(true), edge(false));
        let room = canvas - 2.0 * metrics::FLOAT_MARGIN - sides::MIN_CANVAS;
        let part = gives(&[left, right], room);
        want - (want - least(stack)).max(0.0) * part
    }

    /// The size of what floats.
    pub(super) fn stack_size(&self, stack: &Stack) -> (f32, f32) {
        let gaps = GAP * stack.groups.len().saturating_sub(1) as f32;
        let heights: f32 = self.heights(stack).iter().sum();
        (self.stack_width(stack), heights + gaps)
    }

    fn piece_size(&self, kind: PanelKind) -> (f32, f32) {
        match self.panels().stack(kind) {
            Some(stack) => self.stack_size(stack),
            None => self.stack_size(&Stack::new(kind, 0.0, 0.0)),
        }
    }

    /// The bar and the zoom, in the place where the panels float.
    fn fixed_among_pieces(&self) -> Vec<Area> {
        let (Some((yard, _)), Some((stage, size))) =
            (self.pieces.canvas.get(), self.pieces.stage.get())
        else {
            return Vec::new();
        };
        let away = (stage.0 - yard.0, stage.1 - yard.1);
        let fixed = self.fixed_over_canvas(size).into_iter();
        let mut fixed: Vec<Area> = fixed.map(|area| area.moved(away)).collect();
        // The timeline of focus is among the panels, not under them.
        if self.interface == Interface::Focus && self.screen == Screen::Animate {
            let timeline = self.pieces.timeline.get().map(Area::from);
            fixed.extend(timeline.map(|area| area.moved((-yard.0, -yard.1))));
        }
        fixed
    }

    /// The panels that float, in the place where they do.
    pub(super) fn laid_areas(&self) -> Vec<Area> {
        let laid = self.laid(self.panels(), true).into_iter();
        laid.map(|laid| laid.area).collect()
    }

    /// Whether no panel is over a place of the canvas.
    pub(super) fn is_free(&self, place: Area) -> bool {
        (self.laid(self.panels(), true).iter()).all(|laid| !laid.area.near(place, GAP))
    }

    /// The room inside a panel, and its height when it was given one.
    pub(super) fn room_inside(&self, kind: PanelKind) -> Option<(f32, Option<f32>)> {
        let area = self.pieces.area(kind)?;
        let own = self.panels();
        let given = own.stack(kind).is_none()
            || (own.groups()).any(|group| group.tabs.contains(&kind) && group.size.is_some());
        Some((area.w - INSIDE, given.then_some(area.h - HEAD - INSIDE)))
    }

    /// Move the panels that the zoom was left on, or that were left on it.
    /// The ones that have their own place, and those with no room beside it,
    /// stay.
    pub(super) fn give_room(&mut self, zoom: Area) {
        let Some((_, canvas)) = self.pieces.canvas.get() else {
            return;
        };
        let laid = self.laid(self.panels(), true);
        let mut moves = Vec::new();
        for (index, one) in laid.iter().enumerate() {
            if (one.stack.kinds().iter()).any(|kind| PanelKind::MAIN.contains(kind)) {
                continue;
            }
            let mut taken = self.fixed_among_pieces();
            taken.push(zoom);
            taken.extend(
                (laid.iter().enumerate())
                    .filter(|(other, _)| *other != index)
                    .map(|(other, laid)| {
                        let moved = moves.iter().find(|(at, _, _)| *at == other);
                        moved.map_or(laid.area, |(_, _, area)| *area)
                    }),
            );
            if let Some(area) = step_aside(one.area, zoom, &taken, canvas) {
                moves.push((index, one.stack.clone(), area));
            }
        }
        for (_, stack, area) in moves {
            let (x, y) = stored((area.x, area.y), (area.w, area.h), canvas);
            self.panels_mut().land(&stack, x, y);
            self.pieces.unsaved = true;
        }
    }

    /// What is over the canvas, other than a panel.
    fn canvas_taken(&self, except: Option<PanelKind>) -> Vec<Area> {
        let mut taken = self.fixed_among_pieces();
        let laid = self.laid(self.panels(), true).into_iter();
        taken.extend(
            laid.filter(|laid| !except.is_some_and(|kind| laid.stack.kinds().contains(&kind)))
                .map(|laid| laid.area),
        );
        taken
    }

    /// The floating panels, for what has to stay out of their way, in the
    /// window.
    pub(super) fn floating_areas(&self) -> Vec<Area> {
        let Some((origin, _)) = self.pieces.canvas.get() else {
            return Vec::new();
        };
        let laid = self.laid(self.panels(), false).into_iter();
        laid.map(|laid| laid.area.moved(origin)).collect()
    }

    /// A free place over the canvas, as it is kept.
    pub(super) fn free_place(&self, kind: PanelKind, size: (f32, f32)) -> (f32, f32) {
        let canvas = (self.pieces.canvas.get()).map_or((900.0, 700.0), |(_, size)| size);
        let spot = free_spot(size, &self.canvas_taken(Some(kind)), canvas);
        stored(spot, size, canvas)
    }

    /// Open a panel, or show where it already is.
    pub(super) fn open_piece(
        &mut self,
        kind: PanelKind,
        at: Option<(f32, f32)>,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
        let now = Instant::now();
        if self.piece_shown(kind) {
            self.show_tab(kind, cx);
            if self
                .panels_mut()
                .group_mut(kind)
                .is_some_and(|group| group.folded)
            {
                self.fold_group(kind, cx);
            }
            // What is docked is seen with the properties.
            let properties = PanelKind::properties(self.screen.mode());
            if self.panels().is_docked(kind) && !self.piece_shown(properties) {
                self.open_piece(properties, None, cx);
            }
            self.pieces.flash = Some((kind, now));
            return;
        }
        self.canvas.borrow_mut().glide();
        self.pieces.unsaved = true;
        if at.is_none() && self.panels_mut().reopen(kind) {
            if self.panels().stack(kind).is_some() {
                self.pieces.since.insert(kind, now);
            } else {
                self.pieces.flash = Some((kind, now));
            }
            return;
        }
        let size = self.piece_size(kind);
        let (x, y) = match at.zip(self.pieces.canvas.get()) {
            Some((at, (_, canvas))) => {
                let spot = (keep(at.0, size.0, canvas.0), keep(at.1, size.1, canvas.1));
                stored(spot, size, canvas)
            }
            None => self.free_place(kind, size),
        };
        self.panels_mut().float(kind, x, y);
        self.pieces.since.insert(kind, now);
    }

    pub(super) fn close_piece(&mut self, kind: PanelKind, cx: &mut Context<Self>) {
        self.panels_mut().close(kind);
        self.canvas.borrow_mut().glide();
        self.pieces.unsaved = true;
        cx.notify();
    }

    pub(super) fn toggle_piece(&mut self, kind: PanelKind, cx: &mut Context<Self>) {
        if self.piece_shown(kind) {
            self.close_piece(kind, cx);
        } else {
            self.open_piece(kind, None, cx);
        }
    }

    /// Put the floating panels of this mode in order at the sides.
    fn tidy_pieces(&mut self, cx: &mut Context<Self>) {
        let Some((_, canvas)) = self.pieces.canvas.get() else {
            return;
        };
        let mut taken = self.fixed_among_pieces();
        let mut loose = Vec::new();
        for laid in self.laid(self.panels(), true) {
            let main = |kind: &PanelKind| PanelKind::MAIN.contains(kind);
            // Those have their own places.
            if !self.at_hand() && laid.stack.kinds().iter().any(main) {
                taken.push(laid.area);
            } else {
                loose.extend(laid.stack.front());
            }
        }
        for kind in loose {
            let stack = self.panels().lift(kind, true);
            let size = self.stack_size(&stack);
            let spot = free_spot(size, &taken, canvas);
            taken.push(Area::new(spot, size));
            let (x, y) = stored(spot, size, canvas);
            self.panels_mut().land(&stack, x, y);
        }
        self.pieces.unsaved = true;
        cx.notify();
    }

    /// Whether some panel is still coming in or lit.
    pub(super) fn pieces_moving(&mut self) -> bool {
        let enabled = motion::enabled();
        self.pieces
            .since
            .retain(|_, since| enabled && since.elapsed() < motion::OPEN);
        self.pieces.flash = (self.pieces.flash).filter(|(_, since)| since.elapsed() < FLASH);
        self.pieces.folding =
            (self.pieces.folding).filter(|(_, since)| enabled && since.elapsed() < motion::OPEN);
        self.pieces.folding.is_some()
            || !self.pieces.since.is_empty()
            || self.pieces.flash.is_some()
            || self.live_moving()
    }

    /// How much the light of a panel that was already open shows.
    pub(super) fn piece_flash(&self, kind: PanelKind) -> bool {
        self.pieces.flash.is_some_and(|(lit, _)| lit == kind)
    }

    /// Press the tab of a panel, the rest of the heading of its group, or the
    /// title of a section.
    pub(super) fn piece_press(
        &mut self,
        kind: PanelKind,
        whole: bool,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.prevent_default();
        cx.stop_propagation();
        self.settle_text(window, cx);
        if event.click_count == 2 && !whole && self.panels().stack(kind).is_some() {
            return self.fold_group(kind, cx);
        }
        let own = self.panels();
        let docked = own.is_docked(kind) || !own.holds(kind);
        let stack = own.lift(kind, whole);
        let area = if kind == PanelKind::Curves && !own.holds(kind) {
            self.curves_home()
        } else if docked {
            self.pieces
                .column
                .borrow()
                .get(&kind)
                .copied()
                .map(Area::from)
        } else {
            let front = own.groups().find(|group| group.tabs.contains(&kind));
            // All that floats goes with its heading.
            let front = (own.stack(kind).filter(|_| whole))
                .map_or(front.and_then(Group::front), Stack::front)
                .unwrap_or(kind);
            self.pieces.area(front).or_else(|| self.side_area(kind))
        };
        let Some(area) = area else {
            return;
        };
        let at = (f32::from(event.position.x), f32::from(event.position.y));
        let size = self.stack_size(&stack);
        let size = (size.0, size.1.min(CARRIED));
        let mut grab = (at.0 - area.x, at.1 - area.y);
        // A tab alone is the first one.
        if let Some(tab) = self.pieces.tab_area(kind).filter(|_| !whole && !docked) {
            grab.0 = at.0 - tab.x + TAB_LEFT;
        }
        self.pieces.drag = Some(PieceDrag {
            stack,
            kind,
            whole,
            grab: (grab.0.min(size.0 - 16.0), grab.1),
            start: event.position,
            at: event.position,
            moved: false,
        });
        self.panels_mut().raise(kind);
        cx.notify();
    }

    pub(super) fn piece_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(drag) = &mut self.pieces.drag else {
            return;
        };
        if !event.dragging() {
            // The button was released outside the window.
            self.piece_release(cx);
            return;
        }
        drag.at = event.position;
        let far = event.position - drag.start;
        if !drag.moved && f32::from(far.x).hypot(f32::from(far.y)) >= CARRY {
            drag.moved = true;
            // The canvas takes the room that is left, and the design waits.
            self.canvas.borrow_mut().pin();
        }
        cx.notify();
    }

    pub(super) fn piece_release(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.pieces.drag.clone() else {
            return;
        };
        let landing = self.piece_landing(&drag).filter(|_| drag.moved);
        // The clear canvas shows the properties while something is carried:
        // they stay, instead of leaving just when it is let go.
        self.page_card |= drag.moved && self.interface == Interface::Clear;
        self.pieces.drag = None;
        cx.notify();
        if !drag.moved {
            if !drag.whole {
                self.show_tab(drag.kind, cx);
            }
            return;
        }
        self.canvas.borrow_mut().glide();
        let stack = &drag.stack;
        match landing {
            None => return,
            Some(Landing::Home) => self.panels_mut().take_all(stack),
            Some(Landing::Timeline) => self.panels_mut().close(PanelKind::Curves),
            Some(Landing::Dock(after)) => self.panels_mut().dock(drag.kind, after),
            Some(Landing::Float(x, y)) => {
                let Some((_, canvas)) = self.pieces.canvas.get() else {
                    return;
                };
                let (x, y) = stored((x, y), self.stack_size(stack), canvas);
                self.panels_mut().land(stack, x, y);
            }
            Some(Landing::Join(with)) => self.panels_mut().join(stack, with),
            Some(Landing::Attach(to, under)) => self.panels_mut().attach(stack, to, under),
            Some(Landing::Beside(side, at)) => self.panels_mut().at_side(stack, side, at),
        }
        self.pieces.unsaved = true;
        self.settle_zoom();
    }

    /// Give up carrying a panel. Returns whether there was one.
    pub(super) fn cancel_piece(&mut self) -> bool {
        let carried = self.pieces.drag.take();
        if carried.as_ref().is_some_and(|drag| drag.moved) {
            self.canvas.borrow_mut().glide();
        }
        carried.is_some()
    }

    /// The corner of a carried panel, in canvas coordinates.
    fn carried_corner(&self, drag: &PieceDrag) -> Option<((f32, f32), (f32, f32))> {
        let (origin, canvas) = self.pieces.canvas.get()?;
        let at = (
            f32::from(drag.at.x) - drag.grab.0 - origin.0,
            f32::from(drag.at.y) - drag.grab.1 - origin.1,
        );
        Some((at, canvas))
    }

    /// Whether the curves would be seen if they went back to the timeline.
    /// In a short or narrow one they are under all the tracks, and whoever
    /// lets them go there would think that they are lost.
    fn curves_seen_beside(&self) -> bool {
        self.pieces
            .timeline
            .get()
            .is_some_and(|area| curves_fit(self.interface, f32::from(area.size.width)))
    }

    /// Where the curves are beside the timeline, in the window.
    pub(super) fn curves_home(&self) -> Option<Area> {
        let area = Area::from(
            self.pieces
                .timeline
                .get()
                .filter(|_| self.screen == Screen::Animate)?,
        );
        let width = (area.w * 0.4).min(timeline_view::CURVE_WIDTH);
        Some(Area::new((area.right() - width, area.y), (width, area.h)))
    }

    fn piece_landing(&self, drag: &PieceDrag) -> Option<Landing> {
        let at = (f32::from(drag.at.x), f32::from(drag.at.y));
        if drag.stack.kinds() == [PanelKind::Curves]
            && self.curves_seen_beside()
            && self.curves_home().is_some_and(|area| area.holds(at))
        {
            return Some(Landing::Timeline);
        }
        if self.at_hand() {
            if let Some(landing) = self.hand_landing(drag.at, &drag.stack) {
                return Some(landing);
            }
        } else {
            let landing = self.join_landing(drag);
            if let Some(landing) = landing {
                return Some(landing);
            }
        }
        let over = !self.at_hand()
            && (self.pieces.properties.get()).is_some_and(|area| area.contains(&drag.at))
            && !PanelKind::MAIN.contains(&drag.kind)
            && drag.stack.kinds().len() == 1;
        if over {
            if drag.kind.is_section() {
                return Some(Landing::Home);
            }
            let column = self.pieces.column.borrow();
            let above = column
                .iter()
                .filter(|(kind, area)| **kind != drag.kind && area.center().y < drag.at.y)
                .max_by(|a, b| {
                    let middle = |area: &Bounds<Pixels>| f32::from(area.center().y);
                    middle(a.1).total_cmp(&middle(b.1))
                });
            return Some(Landing::Dock(above.map(|(kind, _)| *kind)));
        }
        let (at, canvas) = self.carried_corner(drag)?;
        let others = self.canvas_taken(Some(drag.kind));
        // With all its height, although only the start of it is carried.
        let (x, y) = settle(at, self.stack_size(&drag.stack), &others, canvas);
        Some(Landing::Float(x, y))
    }

    /// Whether what is carried stays with another panel that floats: among its
    /// tabs, or joined under or over it.
    fn join_landing(&self, drag: &PieceDrag) -> Option<Landing> {
        let (origin, _) = self.pieces.canvas.get()?;
        let at = (f32::from(drag.at.x), f32::from(drag.at.y));
        let top = at.1 - drag.grab.1;
        let own = self.panels_left();
        let mut near: Option<(f32, Landing)> = None;
        for laid in self.laid(&own, false).iter().rev() {
            for group in &laid.stack.groups {
                let front = group.front()?;
                let area = laid.group(front)?.moved(origin);
                if !(area.x - JOIN..area.right() + JOIN).contains(&at.0) {
                    continue;
                }
                if Area::new((area.x, area.y), (area.w, HEAD)).holds(at) {
                    return Some(Landing::Join(front));
                }
                let under = (top - area.bottom()).abs();
                let over = area.y - at.1;
                for (away, landing) in [
                    (under, Landing::Attach(front, true)),
                    (
                        if over >= 0.0 { over } else { JOIN },
                        Landing::Attach(front, false),
                    ),
                ] {
                    if away < JOIN && near.is_none_or(|(other, _)| away < other) {
                        near = Some((away, landing));
                    }
                }
            }
        }
        near.map(|(_, landing)| landing)
    }

    /// The place lit for what is about to be joined, in the window.
    pub(super) fn join_place(
        &self,
        landing: Landing,
        stack: &Stack,
    ) -> Option<(Area, &'static str)> {
        let (origin, _) = self.pieces.canvas.get()?;
        let mut own = self.panels_left().into_owned();
        let (kind, name) = match landing {
            Landing::Join(kind) => (kind, strings::panel_join()),
            Landing::Attach(to, under) => {
                own.attach(stack, to, under);
                let name = if under {
                    strings::panel_stick_under()
                } else {
                    strings::panel_stick_over()
                };
                (stack.front()?, name)
            }
            _ => return None,
        };
        let place = (self.laid(&own, false).iter()).find_map(|laid| laid.group(kind))?;
        Some((place.moved(origin), name))
    }

    /// Where the carried panel would dock, while it is over the properties.
    fn docking(&self) -> Option<Landing> {
        let drag = (self.pieces.drag.as_ref()).filter(|drag| drag.moved)?;
        self.piece_landing(drag)
            .filter(|landing| matches!(landing, Landing::Dock(_) | Landing::Home))
    }

    /// Everything of the panels over a canvas with this place in the window.
    pub(super) fn piece_views(
        &self,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut views = Vec::new();
        // Where the one being carried would line up.
        if let Some(drag) = self.pieces.drag.as_ref().filter(|drag| drag.moved)
            && let Some(Landing::Float(x, y)) = self.piece_landing(drag)
            && let Some((at, _)) = self.carried_corner(drag)
            && ((at.0 - x).abs() > 0.5 || (at.1 - y).abs() > 0.5)
        {
            let size = self.stack_size(&drag.stack);
            views.push(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(size.0))
                    .h(px(size.1))
                    .rounded(px(metrics::RADIUS_L))
                    .border_2()
                    .border_color(rgb(palette.accent))
                    .bg(rgb(palette.selected_soft))
                    .opacity(0.4)
                    .into_any_element(),
            );
        }
        let own = self.panels_left();
        let laid = self.laid(&own, false);
        if self.pieces.whole.get() && !self.at_hand() {
            let properties = PanelKind::properties(self.screen.mode());
            let seen = (laid.iter().flat_map(|laid| &laid.stack.groups))
                .any(|group| group.front() == Some(properties) && !group.folded);
            if !seen {
                self.no_properties_area();
            }
        }
        for laid in &laid {
            views.push(self.stack_view(laid, false, window, palette, cx));
        }
        views
    }

    /// What is under the pointer, over everything, and the place where it would
    /// stay.
    pub(super) fn carried_piece(
        &self,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        // Over everything: the panels keep the pointer from what is behind.
        let over = div()
            .id("panel-drag")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                this.piece_move(event, cx);
                this.stretch_move(event, cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.piece_release(cx);
                    this.stretch_end(cx);
                }),
            );
        if let Some(stretch) = self.pieces.stretch {
            return Some(over.cursor(stretch.grip.cursor()).into_any_element());
        }
        let drag = self.pieces.drag.as_ref()?;
        let over = over.cursor(designer_ui::CursorStyle::ClosedHand);
        if !drag.moved {
            return Some(over.into_any_element());
        }
        let at = (
            f32::from(drag.at.x) - drag.grab.0,
            f32::from(drag.at.y) - drag.grab.1,
        );
        let lit = (self.piece_landing(drag))
            .and_then(|landing| self.lit_view(landing, &drag.stack, palette));
        let (lit, name) = lit.map_or((None, None), |[lit, name]| (Some(lit), Some(name)));
        // Of what is tall only the start is carried.
        let mut stack = drag.stack.clone();
        stack.groups.truncate(1);
        let tall = self.stack_size(&stack).1 > CARRIED;
        for group in stack
            .groups
            .iter_mut()
            .filter(|group| tall && !group.folded)
        {
            group.size = Some(CARRIED - HEAD);
        }
        let laid = Laid {
            area: Area::new(at, self.stack_size(&stack)),
            heights: self.heights(&stack),
            stack,
        };
        Some(
            div()
                .absolute()
                .inset_0()
                .children(lit)
                .child(self.stack_view(&laid, true, window, palette, cx))
                .children(name)
                .child(over)
                .into_any_element(),
        )
    }

    fn stack_view(
        &self,
        laid: &Laid,
        lifted: bool,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Laid {
            stack,
            area,
            heights,
        } = laid;
        let kind = stack.front().unwrap_or(PanelKind::Layers);
        let mut entrance = self.pieces.since.get(&kind).map_or(1.0, |since| {
            motion::brake((since.elapsed().as_secs_f32() / motion::OPEN.as_secs_f32()).min(1.0))
        });
        // They come from their side when the interface changes.
        let mut left = area.x;
        if self.pieces.whole.get() && !self.at_hand() && !lifted {
            let (away, seen) = self.arrival();
            left += if stack.x > 0.5 { away } else { -away };
            entrance = entrance.min(seen);
        }
        let (at, size) = ((left, area.y), (area.w, area.h));
        // What has no height of its own may take what the others leave.
        let canvas = (self.pieces.canvas.get()).map_or(700.0, |(_, size)| size.1);
        let spare = (canvas - 2.0 * metrics::FLOAT_MARGIN - area.h).max(0.0);
        let cards: Vec<_> = (stack.groups.iter().zip(heights))
            .map(|(group, height)| {
                let size = (size.0, *height, spare);
                self.group_card(group, size, lifted, window, palette, cx)
            })
            .collect();
        div()
            .id(("piece", kind as usize))
            .absolute()
            .left(px(at.0))
            .top(px(at.1 - (1.0 - entrance) * 10.0))
            .w(px(size.0))
            .occlude()
            .flex()
            .flex_col()
            .gap(px(GAP))
            .when(entrance < 1.0, |this| this.opacity(entrance))
            .when(lifted, |this| this.opacity(0.93))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                    this.settle_text(window, cx);
                    this.panels_mut().raise(kind);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .children(cards)
            .when(!lifted, |this| {
                this.child(self.flank_grip(kind, stack.x > 0.5, palette, cx))
            })
            .into_any_element()
    }

    /// A group that floats. `spare` is what it could still grow.
    fn group_card(
        &self,
        group: &Group,
        (w, height, spare): (f32, f32, f32),
        lifted: bool,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let kind = group.front().unwrap_or(PanelKind::Layers);
        let flash = self.piece_flash(kind);
        let folding = (self.pieces.folding).is_some_and(|(kind, _)| group.tabs.contains(&kind));
        let hand = !self.pieces.whole.get() || self.at_hand();
        // What is written in it says how tall it is.
        let flows = group.size.is_none()
            && match kind {
                PanelKind::Properties | PanelKind::Interactions => !hand,
                kind => !PanelKind::MAIN.contains(&kind),
            };
        let inside = if folding {
            self.wanted(
                &Group {
                    folded: false,
                    ..group.clone()
                },
                f32::MAX,
            )
            .0 - HEAD
        } else if flows {
            // Inside its border too.
            height - HEAD - 2.0 + spare
        } else {
            // Inside its border.
            height - HEAD - 2.0
        };
        let (action, body) = if group.folded && !folding {
            (None, None)
        } else {
            let size = (w - 2.0, inside);
            let (action, body) = self.group_body(kind, size, !flows, window, palette, cx);
            (action, Some(body))
        };
        div()
            .relative()
            .flex()
            .flex_none()
            .flex_col()
            .overflow_hidden()
            .rounded(px(metrics::RADIUS_L))
            .border_1()
            .border_color(rgb(if flash || lifted {
                palette.accent
            } else {
                palette.border
            }))
            .bg(rgb(if flash {
                palette.selected_soft
            } else {
                palette.panel
            }))
            .shadow(vec![raised_shadow(palette, if lifted { 2.5 } else { 1.5 })])
            .when(!lifted, |this| this.child(record(&self.pieces.areas, kind)))
            .when(!flows || folding, |this| this.h(px(height)))
            .child(self.group_head(group, action, lifted, palette, cx))
            .children(body)
            .when(!lifted && !group.folded, |this| {
                this.child(self.corner_grip(kind, palette, cx))
            })
    }

    /// Change the size of what floats: its width, and the height of the group
    /// that shows a panel.
    pub(super) fn stretch_floating(&mut self, kind: PanelKind, (w, h): (f32, Option<f32>)) {
        let Some((_, canvas)) = self.pieces.canvas.get() else {
            return;
        };
        let own = self.panels().clone();
        let laid = self.laid(&own, true);
        let Some(laid) = laid.iter().find(|laid| laid.stack.kinds().contains(&kind)) else {
            return;
        };
        let Some(group) = laid.group(kind) else {
            return;
        };
        let margin = metrics::FLOAT_MARGIN;
        let at_right = laid.stack.x >= 1.0 - AT_EDGE;
        let widest = if at_right {
            laid.area.right() - margin
        } else {
            canvas.0 - laid.area.x - margin
        };
        let w = w.min(widest).max(LEAST_WIDTH).round();
        // What the others have is theirs.
        let tallest = canvas.1 - laid.area.y - margin - (laid.area.h - group.h) - HEAD;
        let h = h.map(|h| h.min(tallest).max(sides::LEAST_BODY).round());
        let (x, y) = (laid.area.x, laid.area.y);
        let own = self.panels_mut();
        if let Some(width) = own.across_mut(kind) {
            *width = Some(w);
        }
        if let Some((group, h)) = own.group_mut(kind).zip(h) {
            group.size = Some(h);
        }
        // Its corner stays where it is.
        let Some(stack) = self.panels().stack(kind).cloned() else {
            return;
        };
        let (mut x, y) = stored((x, y), self.stack_size(&stack), canvas);
        if at_right {
            x = 1.0;
        }
        self.panels_mut().land(&stack, x, y);
        if !self.at_hand() {
            self.canvas.borrow_mut().follow_center();
        }
    }

    /// Remember where a tab is painted.
    pub(super) fn tab_place(&self, kind: PanelKind) -> impl IntoElement + use<> {
        record(&self.pieces.tabs, kind)
    }

    pub(super) fn piece_close(
        &self,
        kind: PanelKind,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let label = if kind.is_section() {
            strings::panel_return()
        } else {
            strings::panel_close()
        };
        div()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(command(
                ("piece-close", kind as usize),
                Icon::Close,
                label,
                true,
                palette,
                cx.listener(move |this, _, window, cx| {
                    // The focus may be on what is about to go.
                    window.focus(&this.focus);
                    this.close_piece(kind, cx);
                }),
            ))
    }

    /// The sections of the properties with what is docked among them.
    pub(super) fn arrange_parts(
        &self,
        parts: Vec<Section>,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        self.pieces.column.borrow_mut().clear();
        let docking = self.docking();
        let mut views = Vec::new();
        let mut sections = Vec::new();
        for part in parts {
            // A section that is out is not here too.
            if self.piece_shown(part.kind) || self.piece_carried(part.kind) {
                continue;
            }
            if part.kind.is_section() {
                sections.push(part);
            } else {
                views.push(inspector_view::section(
                    part.title,
                    part.action,
                    part.rows,
                    palette,
                ));
            }
        }
        let docked: Vec<Docked> = (self.panels().docked.iter())
            .filter(|docked| !self.piece_carried(docked.kind))
            .copied()
            .collect();
        let kinds: Vec<PanelKind> = sections.iter().map(|part| part.kind).collect();
        let slot = || {
            div()
                .flex_none()
                .m(px(GAP))
                .h(px(SLOT))
                .rounded(px(metrics::RADIUS_L))
                .border_2()
                .border_color(rgb(palette.accent))
                .bg(rgb(palette.selected_soft))
                .into_any_element()
        };
        if docking == Some(Landing::Dock(None)) {
            views.push(slot());
        }
        let floats = self.screen == Screen::Design;
        for kind in order(&kinds, &docked) {
            let view = match sections.iter().position(|part| part.kind == kind) {
                Some(at) => self.section_view(sections.swap_remove(at), floats, palette, cx),
                None => {
                    let folded = docked.iter().any(|own| own.kind == kind && own.folded);
                    self.docked_view(kind, folded, palette, cx)
                }
            };
            views.push(view);
            if docking == Some(Landing::Dock(Some(kind))) {
                views.push(slot());
            }
        }
        if docking == Some(Landing::Home) {
            views.insert(0, slot());
        }
        views
    }

    /// Remember where the properties are, for what is dropped there.
    pub(super) fn properties_area(&self) -> impl IntoElement + use<> {
        let place = self.pieces.properties.clone();
        canvas(
            move |bounds, _, _| place.set(Some(bounds)),
            |_, (), _, _| (),
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// The properties are not shown now.
    pub(super) fn no_properties_area(&self) {
        self.pieces.properties.set(None);
    }

    fn title_row(
        &self,
        kind: PanelKind,
        title: SharedString,
        floats: bool,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id(("section-title", kind as usize))
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .min_h(px(metrics::ROW_HEIGHT))
            .child(
                muted(title, palette)
                    .min_w_0()
                    .truncate()
                    .text_size(px(metrics::TEXT_S))
                    .font_weight(designer_ui::FontWeight::SEMIBOLD),
            )
            .when(floats, |this| {
                this.cursor(designer_ui::CursorStyle::OpenHand)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            this.piece_press(kind, true, event, window, cx);
                        }),
                    )
            })
    }

    fn section_view(
        &self,
        part: Section,
        floats: bool,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        section_frame(palette)
            .child(record(&self.pieces.column, part.kind))
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(self.title_row(part.kind, part.title, floats, palette, cx))
                    .children(part.action),
            )
            .children(part.rows)
            .into_any_element()
    }

    fn docked_view(
        &self,
        kind: PanelKind,
        folded: bool,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (icon, label) = if folded {
            (Icon::ChevronDown, strings::panel_unfold())
        } else {
            (Icon::ChevronUp, strings::panel_fold())
        };
        section_frame(palette)
            .when(self.piece_flash(kind), |this| {
                this.bg(rgb(palette.selected_soft))
            })
            .child(record(&self.pieces.column, kind))
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(self.title_row(
                        kind,
                        strings::panel_name(kind).into(),
                        true,
                        palette,
                        cx,
                    ))
                    .child(command(
                        ("piece-fold", kind as usize),
                        icon,
                        label,
                        true,
                        palette,
                        cx.listener(move |this, _, _, cx| {
                            let docked = &mut this.panels_mut().docked;
                            if let Some(place) = docked.iter_mut().find(|own| own.kind == kind) {
                                place.folded = !place.folded;
                            }
                            this.pieces.unsaved = true;
                            cx.notify();
                        }),
                    ))
                    .child(self.piece_close(kind, palette, cx)),
            )
            .when(!folded, |this| {
                this.child(self.piece_inside(kind, palette, cx).1)
            })
            .into_any_element()
    }

    /// The list of panels, beside the tool bar.
    pub(super) fn piece_menu(
        &self,
        bar: Area,
        canvas: (f32, f32),
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.pieces.menu {
            return None;
        }
        let (own, always): (Vec<_>, Vec<_>) = (self.listed().into_iter())
            .partition(|kind| !matches!(kind, PanelKind::Map | PanelKind::History));
        let line = 9.0;
        let height = 8.0 + 24.0 + (own.len() + 3) as f32 * MENU_ROW + 2.0 * line + 2.0;
        let vertical = bar.h > bar.w;
        let (x, y) = if vertical {
            let right = bar.right() + GAP;
            let x = if right + MENU_WIDTH + metrics::FLOAT_MARGIN <= canvas.0 {
                right
            } else {
                bar.x - GAP - MENU_WIDTH
            };
            (x, bar.bottom() - height)
        } else {
            let above = bar.y - GAP - height;
            let y = if above >= 0.0 {
                above
            } else {
                bar.bottom() + GAP
            };
            (bar.right() - MENU_WIDTH, y)
        };
        let row = |kind: PanelKind, cx: &mut Context<Self>| {
            let on = self.piece_shown(kind);
            control(("panel-switch", kind as usize), palette, false)
                .gap(px(10.0))
                .h(px(MENU_ROW))
                .child(icon_image(
                    pieces_body::panel_icon(kind),
                    if on { palette.accent } else { palette.text },
                ))
                .child(div().flex_1().child(strings::panel_name(kind)))
                .child(switch(on, palette))
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_piece(kind, cx)))
                .into_any_element()
        };
        let rule = || {
            div()
                .flex_none()
                .my(px(4.0))
                .h(px(1.0))
                .bg(rgb(palette.border))
                .into_any_element()
        };
        let mut rows = vec![
            muted(self.screen.label(), palette)
                .flex_none()
                .h(px(24.0))
                .px(px(GAP))
                .flex()
                .items_center()
                .text_size(px(metrics::TEXT_S))
                .into_any_element(),
        ];
        rows.extend(own.into_iter().map(|kind| row(kind, cx)));
        rows.push(rule());
        rows.extend(always.into_iter().map(|kind| row(kind, cx)));
        rows.push(rule());
        rows.push(
            control("panels-tidy", palette, false)
                .gap(px(10.0))
                .h(px(MENU_ROW))
                .child(icon_image(Icon::Tidy, palette.text))
                .child(strings::panels_tidy())
                .on_click(cx.listener(|this, _, _, cx| this.tidy_pieces(cx)))
                .into_any_element(),
        );
        Some(
            div()
                .id("panel-menu")
                .absolute()
                .left(px(x.max(0.0)))
                .top(px(y.max(0.0)))
                .w(px(MENU_WIDTH))
                .occlude()
                .flex()
                .flex_col()
                .p(px(4.0))
                .rounded(px(metrics::RADIUS_L))
                .border_1()
                .border_color(rgb(palette.border))
                .bg(rgb(palette.raised))
                .shadow(vec![raised_shadow(palette, 1.5)])
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .children(rows)
                .into_any_element(),
        )
    }
}

fn section_frame(palette: &Palette) -> Div {
    div()
        .relative()
        .flex()
        .flex_none()
        .flex_col()
        .gap(px(metrics::RADIUS))
        .px(px(metrics::SPACE_M + metrics::SPACE_XS))
        .py(px(metrics::SPACE_S))
        .border_b_1()
        .border_color(rgb(palette.border))
}

#[cfg(test)]
mod tests {
    use super::*;
    use PanelKind as P;

    const CANVAS: (f32, f32) = (900.0, 700.0);
    const SIZE: (f32, f32) = (180.0, 120.0);

    #[test]
    fn what_is_in_the_way_steps_aside_by_the_shortest_way() {
        let zoom = Area::new((400.0, 300.0), (180.0, 32.0));
        let own = Area::new((300.0, 310.0), SIZE);
        let go = |own, taken: &[Area]| step_aside(own, zoom, taken, CANVAS);
        assert_eq!(
            go(own, &[zoom]),
            Some(Area::new((300.0, zoom.bottom() + GAP), SIZE))
        );
        // Another one is there already.
        let other = Area::new((300.0, 440.0), SIZE);
        assert_eq!(
            go(own, &[zoom, other]),
            Some(Area::new((zoom.x - GAP - SIZE.0, 310.0), SIZE))
        );
        assert_eq!(go(Area::new((20.0, 20.0), SIZE), &[zoom]), None);
        // As tall as the canvas and with no room at its sides.
        let wide = Area::new((12.0, 12.0), (870.0, 676.0));
        assert_eq!(go(wide, &[zoom]), None);
    }

    #[test]
    fn the_curves_only_go_back_to_where_they_are_seen() {
        assert!(curves_fit(Interface::Clear, 700.0));
        assert!(!curves_fit(Interface::Focus, 1400.0));
        assert!(curves_fit(Interface::ByHand, 1400.0));
        assert!(!curves_fit(Interface::ByHand, 300.0));
    }

    #[test]
    fn a_panel_lines_up_with_what_is_near_and_stays_elsewhere() {
        assert_eq!(settle((20.0, 9.0), SIZE, &[], CANVAS), (16.0, 16.0));
        assert_eq!(settle((300.0, 250.0), SIZE, &[], CANVAS), (300.0, 250.0));
        // Under another one, with its left side and the usual room between.
        let other = Area::new((200.0, 100.0), (180.0, 90.0));
        let at = settle((206.0, 190.0), SIZE, &[other], CANVAS);
        assert_eq!(at, (200.0, 198.0));
        // One far away does not pull.
        let at = settle((206.0, 400.0), SIZE, &[other], CANVAS);
        assert_eq!(at, (206.0, 400.0));
        // It never leaves the canvas.
        let at = settle((-500.0, 5000.0), SIZE, &[], CANVAS);
        assert_eq!(at, (16.0, 564.0));
    }

    #[test]
    fn new_panels_go_down_one_side_and_then_the_other() {
        let mut taken: Vec<Area> = Vec::new();
        for _ in 0..12 {
            let spot = free_spot(SIZE, &taken, CANVAS);
            let area = Area::new(spot, SIZE);
            if taken.len() < 10 {
                assert!(taken.iter().all(|other| !other.near(area, 0.0)), "{spot:?}");
            }
            assert!(area.right() <= CANVAS.0 && area.bottom() <= CANVAS.1);
            taken.push(area);
        }
        assert_eq!((taken[0].x, taken[1].y), (16.0, 144.0));
        assert_eq!(taken[5].x, 704.0);
    }

    #[test]
    fn a_panel_at_a_side_stays_there_when_the_window_changes() {
        let place = stored((704.0, 40.0), SIZE, CANVAS);
        assert_eq!(shown(place, SIZE, CANVAS), (704.0, 40.0));
        assert_eq!(shown(place, SIZE, (1400.0, 90.0)), (1204.0, 16.0));
        assert_eq!(shown(place, SIZE, (100.0, 90.0)).0, 16.0);
    }

    #[test]
    fn docked_panels_keep_their_place_among_the_sections() {
        let mut own = Arrangement::default();
        own.dock(P::Colors, Some(P::Fill));
        own.dock(P::Align, Some(P::Colors));
        own.dock(P::Styles, Some(P::Fill));
        own.dock(P::History, None);
        let all = [P::Place, P::Fill, P::Stroke];
        assert_eq!(
            order(&all, &own.docked),
            [
                P::History,
                P::Place,
                P::Fill,
                P::Styles,
                P::Colors,
                P::Align,
                P::Stroke
            ]
        );
        // Without that section they stay in the same order.
        assert_eq!(
            order(&[P::Place], &own.docked),
            [P::History, P::Place, P::Styles, P::Colors, P::Align]
        );
        // Moving one takes it from where it was.
        own.dock(P::Colors, None);
        assert_eq!(order(&[], &own.docked)[0], P::Colors);
        assert_eq!(own.docked.len(), 4);
    }

    #[test]
    fn each_mode_has_its_panels_and_every_panel_a_mode() {
        let of = |screen: Screen| -> Vec<P> {
            let all = P::TOOLS.into_iter();
            all.filter(|kind| kind.belongs(screen.mode())).collect()
        };
        assert_eq!(of(Screen::Design).len(), 8);
        assert_eq!(
            of(Screen::Animate),
            [P::Curves, P::Live, P::Map, P::History]
        );
        assert_eq!(of(Screen::Preview), [P::Live, P::Map, P::History]);
    }

    #[test]
    fn joined_panels_share_the_room_that_there_is() {
        let least = HEAD + sides::LEAST_BODY;
        // With room for all, each one has what it wants.
        assert_eq!(
            squeeze(&[(300.0, least), (200.0, least)], 600.0),
            [300.0, 200.0]
        );
        // Without it, those with more to give lose more, and a folded one
        // keeps its heading.
        let tight = squeeze(&[(500.0, least), (HEAD, HEAD), (300.0, least)], 400.0);
        assert!((tight.iter().sum::<f32>() - 400.0).abs() < 0.01);
        assert_eq!(tight[1], HEAD);
        assert!(tight[0] > tight[2] && tight[2] >= least);
        // Never under their least, even if they do not fit.
        assert_eq!(
            squeeze(&[(500.0, least), (300.0, least)], 50.0),
            [least, least]
        );
        assert!(squeeze(&[], 100.0).is_empty());
    }

    #[test]
    fn a_new_panel_opens_beside_those_at_the_edges() {
        let canvas = (1400.0, 800.0);
        let tree = Area::new((16.0, 16.0), (248.0, 768.0));
        let properties = Area::new((1112.0, 16.0), (272.0, 768.0));
        let size = (200.0, 300.0);
        let at = Area::new(free_spot(size, &[tree, properties], canvas), size);
        assert!(!at.near(tree, 0.0) && !at.near(properties, 0.0));
        assert!(at.x >= 0.0 && at.right() <= canvas.0);
    }
}
