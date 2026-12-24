//! The panels at hand: those of each side of the window, their tabs, and
//! where one that is carried would stay.

use super::pieces::{Area, HEAD, Landing, width};
use super::selection_view::MenuItem;
use super::*;
use designer_engine::{
    arrangement::{Arrangement, Group, Side, Stack},
    preferences::PanelKind,
};
use std::borrow::Cow;

/// Narrowest canvas left between the side panels: the tool bar must fit.
pub(super) const MIN_CANVAS: f32 = 362.0;
/// Height kept above the lower side for the bars and some canvas.
const ABOVE_TIMELINE: f32 = 320.0;
/// Widest a side can be, and shortest and tallest the lower one.
const WIDEST: f32 = 560.0;
const LOW: (f32, f32) = (160.0, 720.0);
/// Least of a panel that is seen under its heading.
pub(super) const LEAST_BODY: f32 = 48.0;
/// How close to a side with nothing a panel must be to stay there.
const REACH: f32 = 40.0;
/// Room between a lit place and what it covers.
const LIT: f32 = 3.0;
/// Height of a tab and room at its left.
const TAB: f32 = 26.0;
const TAB_LEFT: f32 = 6.0;
/// Size of the label with the size of a side.
const MEASURE: (f32, f32) = (58.0, 28.0);

/// The narrowest a panel is still useful.
pub(super) fn least_width(kind: PanelKind) -> f32 {
    use PanelKind as P;
    match kind {
        P::Properties | P::Interactions => 232.0,
        kind if kind.is_section() => 232.0,
        _ => 180.0,
    }
}

/// The height of what a panel has inside, when it does not take all there is.
fn usual_height(kind: PanelKind) -> Option<f32> {
    use PanelKind as P;
    match kind {
        P::Layers | P::Properties | P::Interactions | P::Timeline => None,
        P::Pages | P::States => Some(metrics::PAGES_HEIGHT),
        P::Curves | P::Live => Some(300.0),
        P::Align => Some(120.0),
        _ => Some(200.0),
    }
}

/// The same of the ones that take all there is, when they float.
pub(super) fn floating_height(kind: PanelKind) -> f32 {
    usual_height(kind).unwrap_or(if kind == PanelKind::Timeline {
        metrics::TIMELINE_HEIGHT
    } else {
        394.0
    })
}

/// Divide a room among parts that want some length, or as much as they can.
/// What wants too much gives way as far as `least`.
fn share(room: f32, wants: &[Option<f32>], least: f32) -> Vec<f32> {
    let mut wants = wants.to_vec();
    if wants.iter().all(Option::is_some)
        && let Some(last) = wants.last_mut()
    {
        *last = None;
    }
    let free = wants.iter().filter(|want| want.is_none()).count() as f32;
    let fixed: f32 = wants.iter().flatten().map(|want| want.max(least)).sum();
    let excess = (fixed + free * least - room).max(0.0);
    let slack = fixed - (wants.len() as f32 - free) * least;
    let part = if slack > 0.0 {
        (excess / slack).min(1.0)
    } else {
        0.0
    };
    let rest = (room - (fixed - slack * part)).max(0.0) / free.max(1.0);
    (wants.into_iter())
        .map(|want| {
            want.map_or(rest, |want| {
                let want = want.max(least);
                want - (want - least) * part
            })
        })
        .collect()
}

/// Where the groups of the sides and the canvas are, from the corner of what
/// is under the header.
pub(super) struct Layout {
    pub groups: Vec<(Side, usize, Area)>,
    pub canvas: Area,
}

impl Layout {
    /// All that a side takes.
    fn side(&self, side: Side) -> Option<Area> {
        (self.groups.iter())
            .filter(|(own, ..)| *own == side)
            .map(|(_, _, area)| *area)
            .reduce(Area::with)
    }
}

/// The least and the usual size of a side.
fn side_sizes(groups: &[Group], side: Side) -> (f32, f32) {
    let kinds = groups.iter().flat_map(|group| &group.tabs);
    if side == Side::Bottom {
        return (LOW.0, metrics::TIMELINE_HEIGHT);
    }
    kinds.fold((0.0, 0.0), |(least, usual), kind| {
        (least_width(*kind).max(least), width(*kind).max(usual))
    })
}

pub(super) fn lay(own: &Arrangement, (w, h): (f32, f32)) -> Layout {
    let wanted = |side: Side| {
        let edge = own.edge(side);
        if edge.groups.is_empty() {
            return (0.0, 0.0);
        }
        let (least, usual) = side_sizes(&edge.groups, side);
        let most = if side == Side::Bottom { LOW.1 } else { WIDEST };
        (least, edge.size.unwrap_or(usual).clamp(least, most))
    };
    let (left, right) = (wanted(Side::Left), wanted(Side::Right));
    // Both sides give way in proportion to what they can lose.
    let excess = (left.1 + right.1 + MIN_CANVAS - w).max(0.0);
    let slack = left.1 - left.0 + right.1 - right.0;
    let part = if slack > 0.0 {
        (excess / slack).min(1.0)
    } else {
        0.0
    };
    let give = |(least, size): (f32, f32)| size - (size - least) * part;
    let (left, right) = (give(left), give(right));
    let low = wanted(Side::Bottom);
    let low = if low.1 > 0.0 {
        let most = h + metrics::HEADER_HEIGHT - ABOVE_TIMELINE;
        (low.1 + HEAD).min(most.max(low.0 + HEAD))
    } else {
        0.0
    };
    let body = (h - low).max(0.0);
    let mut groups = Vec::new();
    for (side, x, size) in [(Side::Left, 0.0, left), (Side::Right, w - right, right)] {
        let edge = own.edge(side);
        let wants: Vec<_> = (edge.groups.iter())
            .map(|group| {
                let height = group.size.or_else(|| {
                    let all: Vec<_> = group.tabs.iter().map(|kind| usual_height(*kind)).collect();
                    (all.iter().all(Option::is_some))
                        .then(|| all.into_iter().flatten().fold(0.0, f32::max))
                });
                height.map(|height| height + HEAD)
            })
            .collect();
        let mut y = 0.0;
        for (at, height) in share(body, &wants, HEAD + LEAST_BODY)
            .into_iter()
            .enumerate()
        {
            groups.push((side, at, Area::new((x, y), (size, height))));
            y += height;
        }
    }
    let wants: Vec<_> = (own.bottom.groups.iter())
        .map(|group| {
            let usual = !group.tabs.contains(&PanelKind::Timeline);
            let widest = group.tabs.iter().map(|kind| width(*kind));
            (group.size).or_else(|| usual.then(|| widest.fold(0.0, f32::max)))
        })
        .collect();
    let mut x = 0.0;
    for (at, size) in share(w, &wants, 180.0).into_iter().enumerate() {
        groups.push((Side::Bottom, at, Area::new((x, body), (size, low))));
        x += size;
    }
    Layout {
        groups,
        canvas: Area::new((left, 0.0), ((w - left - right).max(0.0), body)),
    }
}

/// Where in a group something is let go.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Heading,
    First,
    Last,
}

/// The part of a group under a point, if it is over it. The halves of those
/// at the bottom are side by side.
fn part_of(area: Area, at: (f32, f32), across: bool) -> Option<Part> {
    if !area.holds(at) {
        return None;
    }
    let first = if across {
        at.0 < area.x + area.w / 2.0
    } else {
        at.1 < area.y + area.h / 2.0
    };
    Some(if at.1 < area.y + HEAD {
        Part::Heading
    } else if first {
        Part::First
    } else {
        Part::Last
    })
}

/// The empty side a point is close to.
fn empty_side(layout: &Layout, (w, h): (f32, f32), at: (f32, f32)) -> Option<Side> {
    if !Area::new((0.0, 0.0), (w, h)).holds(at) {
        return None;
    }
    let near = [
        (Side::Left, at.0),
        (Side::Right, w - at.0),
        (Side::Bottom, h - at.1),
    ];
    (near.into_iter())
        .filter(|(side, away)| *away < REACH && layout.side(*side).is_none())
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(side, _)| side)
}

/// What moves an edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Grip {
    /// The one between a side and the canvas.
    Side(Side),
    /// The one after a group of a side.
    After(Side, usize),
    /// The corner of what floats.
    Corner(PanelKind),
    /// The side of what floats that looks at the canvas.
    Flank(PanelKind, bool),
}

impl Grip {
    pub fn cursor(self) -> designer_ui::CursorStyle {
        use designer_ui::CursorStyle as C;
        match self {
            Self::Corner(_) => C::ResizeUpLeftDownRight,
            Self::Side(Side::Bottom) => C::ResizeUpDown,
            Self::Side(_) | Self::Flank(..) | Self::After(Side::Bottom, _) => C::ResizeLeftRight,
            Self::After(..) => C::ResizeUpDown,
        }
    }
}

/// An edge under the pointer.
#[derive(Clone, Copy)]
pub(super) struct Stretch {
    pub grip: Grip,
    from: Point<Pixels>,
    at: Point<Pixels>,
    /// What it had when it was taken: the side, both groups, or the width and
    /// the height.
    had: (f32, f32),
    moved: bool,
}

impl Shell {
    /// Whether the panels are at the sides, with room for them.
    pub(super) fn at_hand(&self) -> bool {
        self.interface == Interface::ByHand && self.pieces.room.get().is_some()
    }

    /// The panels without what is being carried.
    pub(super) fn panels_left(&self) -> Cow<'_, Arrangement> {
        let own = self.panels();
        match self.pieces.drag.as_ref().filter(|drag| drag.moved) {
            Some(drag) => {
                let mut own = own.clone();
                own.take_all(&drag.stack);
                Cow::Owned(own)
            }
            None => Cow::Borrowed(own),
        }
    }

    /// Whether a panel can be seen: neither closed, behind another tab nor
    /// folded.
    pub(super) fn piece_seen(&self, kind: PanelKind) -> bool {
        let own = self.panels();
        own.is_docked(kind)
            || (own.groups()).any(|group| group.front() == Some(kind) && !group.folded)
    }

    /// The tabs of the panels, for who hears the window, and whether each is
    /// the one shown.
    pub(super) fn tabs_told(&self) -> Vec<(PanelKind, bool)> {
        if !self.pieces.whole.get() {
            return Vec::new();
        }
        let hand = self.at_hand();
        (self.panels().groups())
            // The timeline only has a tab at hand.
            .filter(|group| hand || group.front() != Some(PanelKind::Timeline))
            .flat_map(|group| (group.tabs.iter()).map(|kind| (*kind, group.front() == Some(*kind))))
            .collect()
    }

    /// Where the group of a panel is at a side, in the window.
    pub(super) fn side_area(&self, kind: PanelKind) -> Option<Area> {
        let (origin, size) = self.pieces.room.get()?;
        let place = self.panels().at(kind)?;
        let layout = lay(self.panels(), size);
        let found = layout.groups.iter().find(|own| (own.0, own.1) == place);
        found.map(|(_, _, area)| area.moved(origin))
    }

    /// The workspace with the panels at its sides.
    pub(super) fn hand_space(
        &self,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let (left, top, w, h) = self.free_area(window);
        let origin = (left, top + metrics::HEADER_HEIGHT);
        let size = (w, h - metrics::HEADER_HEIGHT);
        self.pieces.room.set(Some((origin, size)));
        let own = self.panels_left();
        let layout = lay(&own, size);
        let shows = |kind| {
            own.groups()
                .any(|group: &Group| group.front() == Some(kind) && !group.folded)
        };
        if !shows(PanelKind::Properties) && !shows(PanelKind::Interactions) {
            self.no_properties_area();
        }
        let canvas = layout.canvas;
        let mut views = vec![
            put(canvas)
                .child(self.canvas_panel(
                    (origin.0 + canvas.x, origin.1 + canvas.y),
                    (canvas.w, canvas.h),
                    window,
                    palette,
                    cx,
                ))
                .into_any_element(),
        ];
        for (side, at, area) in &layout.groups {
            let group = &own.edge(*side).groups[*at];
            views.push(self.side_group(*side, *at, group, *area, window, palette, cx));
        }
        for side in Side::ALL {
            let Some(area) = layout.side(side) else {
                continue;
            };
            let line = match side {
                Side::Left => Area::new((area.right(), 0.0), (0.0, area.h)),
                Side::Right => Area::new((area.x, 0.0), (0.0, area.h)),
                Side::Bottom => Area::new((0.0, area.y), (area.w, 0.0)),
            };
            for (_, at, area) in layout.groups.iter().filter(|(own, ..)| *own == side) {
                if *at > 0 {
                    let line = if side == Side::Bottom {
                        Area::new((area.x, area.y), (0.0, area.h))
                    } else {
                        Area::new((area.x, area.y), (area.w, 0.0))
                    };
                    views.push(self.edge_grip(Grip::After(side, at - 1), line, palette, cx));
                }
            }
            views.push(self.edge_grip(Grip::Side(side), line, palette, cx));
            views.extend(self.side_measure(side, area, origin, palette));
        }
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .children(views)
    }

    #[allow(clippy::too_many_arguments)]
    fn side_group(
        &self,
        side: Side,
        at: usize,
        group: &Group,
        area: Area,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(front) = group.front() else {
            return div().into_any_element();
        };
        let (action, body) =
            self.group_body(front, (area.w, area.h - HEAD), true, window, palette, cx);
        let flash = self.piece_flash(front);
        put(area)
            .id(("panel-side", front as usize))
            .occlude()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(palette.panel))
            .border_color(rgb(palette.border))
            .map(|this| match side {
                Side::Left => this.border_r_1(),
                Side::Right => this.border_l_1(),
                Side::Bottom => this.border_t_1(),
            })
            .map(|this| match (at, side) {
                (0, _) => this,
                (_, Side::Bottom) => this.border_l_1(),
                _ => this.border_t_1(),
            })
            .child(self.group_head(group, action, false, palette, cx))
            .child(body)
            .when(flash, |this| {
                this.child(
                    div()
                        .absolute()
                        .inset_0()
                        .border_2()
                        .border_color(rgb(palette.accent)),
                )
            })
            .into_any_element()
    }

    /// The tabs of a group, and what is done with the one shown.
    pub(super) fn group_head(
        &self,
        group: &Group,
        action: Option<AnyElement>,
        lifted: bool,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let front = group.front().unwrap_or(PanelKind::Layers);
        let tabs = (group.tabs.iter())
            .map(|kind| self.tab(*kind, *kind == front, palette, cx))
            .collect::<Vec<_>>();
        // The panels of every arrangement are closed from their menu.
        let close = (!PanelKind::MAIN.contains(&front))
            .then(|| self.piece_close(front, palette, cx).into_any_element());
        let list = group.tabs.iter().map(|kind| FocusItem::Tab(*kind));
        div()
            .id(("piece-head", front as usize))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.0))
            .h(px(HEAD))
            .pl(px(TAB_LEFT))
            .pr(px(2.0))
            .bg(rgb(palette.row))
            .cursor(if lifted {
                designer_ui::CursorStyle::ClosedHand
            } else {
                designer_ui::CursorStyle::OpenHand
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.piece_press(front, true, event, window, cx);
                }),
            )
            .child(
                self.tab_list(list.collect(), cx)
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.0))
                    .children(tabs),
            )
            .children(action.into_iter().chain(close).map(|button| {
                div()
                    .flex_none()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(button)
            }))
    }

    pub(super) fn tab(
        &self,
        kind: PanelKind,
        shown: bool,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let hover = palette.hover;
        div()
            .id(("panel-tab", kind as usize))
            .key_context("PanelTab")
            .track_focus(&self.item_handle(FocusItem::Tab(kind), cx))
            .relative()
            .flex()
            .min_w_0()
            .items_center()
            .h(px(TAB))
            .px(px(metrics::SPACE_M))
            .rounded(px(metrics::RADIUS))
            .border_1()
            .border_color(transparent_black())
            .focus(|style| style.border_color(rgb(palette.focus_ring)))
            .text_size(px(metrics::TEXT_S))
            .when(shown, |this| {
                this.bg(rgb(palette.selected_soft))
                    .font_weight(designer_ui::FontWeight::SEMIBOLD)
            })
            .when(!shown, |this| {
                this.text_color(rgb(palette.text_muted))
                    .hover(|style| style.bg(rgb(hover)))
            })
            .child(self.tab_place(kind))
            .child(div().min_w_0().truncate().child(strings::panel_name(kind)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.piece_press(kind, false, event, window, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.open_tab_menu(kind, Some(event.position), window, cx);
                }),
            )
            .on_action(cx.listener(move |this, _: &OpenTabMenu, window, cx| {
                this.open_tab_menu(kind, None, window, cx);
            }))
            .on_click(cx.listener(move |this, _, _, cx| this.show_tab(kind, cx)))
            .into_any_element()
    }

    /// Show a panel that is behind another one.
    pub(super) fn show_tab(&mut self, kind: PanelKind, cx: &mut Context<Self>) {
        if let Some(group) = self.panels_mut().group_mut(kind)
            && group.front() != Some(kind)
        {
            group.show(kind);
            self.pieces.unsaved = true;
        }
        cx.notify();
    }

    /// What a panel has under its heading, and what goes in it. `fill` when
    /// it takes all the height it is given.
    pub(super) fn group_body(
        &self,
        kind: PanelKind,
        (w, h): (f32, f32),
        fill: bool,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> (Option<AnyElement>, AnyElement) {
        use PanelKind as P;
        let body = div()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .h(px(h.max(0.0)));
        if self.pieces.whole.get() && !self.at_hand() {
            match kind {
                P::Pages | P::States => {
                    return (None, self.miniatures(palette, cx).into_any_element());
                }
                P::Layers => {
                    return (
                        None,
                        body.child(self.layer_tree(window, palette, cx))
                            .into_any_element(),
                    );
                }
                P::Properties | P::Interactions => {
                    if self.interface == Interface::Focus {
                        return (
                            None,
                            self.focus_properties(w, h, palette, cx).into_any_element(),
                        );
                    }
                    let own = div()
                        .relative()
                        .capture_any_mouse_down(cx.listener(|this, _, window, cx| {
                            this.settle_text(window, cx);
                        }))
                        .child(self.inspector(Some(h), palette, cx))
                        .child(self.properties_area());
                    return (None, own.into_any_element());
                }
                _ => {}
            }
        }
        let (action, body) = match kind {
            P::Pages => (
                Some(self.page_add(palette, cx)),
                body.pt(px(metrics::SPACE_XS))
                    .child(self.page_rows(palette, cx).flex_1().min_h_0()),
            ),
            P::States => (
                Some(self.state_buttons(palette, cx).into_any_element()),
                body.pt(px(metrics::SPACE_XS))
                    .child(self.state_rows(palette, cx).flex_1().min_h_0()),
            ),
            P::Layers => (
                Some(self.layer_order_controls(palette, cx).into_any_element()),
                body.child(self.layer_tree(window, palette, cx)),
            ),
            P::Properties | P::Interactions => {
                (None, body.child(self.inspector_column(palette, cx)))
            }
            P::Timeline => (
                None,
                body.child(self.timeline(layout_mode(w), h, palette, cx)),
            ),
            kind => {
                let (action, inside) = self.piece_inside(kind, palette, cx);
                let inside = div()
                    .id(("piece-body", kind as usize))
                    .flex_none()
                    .map(|this| {
                        if fill {
                            this.h(px(h))
                        } else {
                            this.max_h(px(h))
                        }
                    })
                    .overflow_y_scroll()
                    .px(px(10.0))
                    .pt(px(metrics::SPACE_S))
                    .pb(px(10.0))
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .child(inside)
                            .child(self.natural_height(kind, metrics::SPACE_S + 10.0 + 2.0)),
                    );
                return (action, inside.into_any_element());
            }
        };
        (action, body.into_any_element())
    }

    /// Where something carried at hand would stay.
    pub(super) fn hand_landing(&self, at: Point<Pixels>, stack: &Stack) -> Option<Landing> {
        let (origin, size) = self.pieces.room.get()?;
        let own = self.panels_left();
        let window = (f32::from(at.x), f32::from(at.y));
        for over in own.floating.iter().rev() {
            for group in &over.groups {
                let Some(front) = group.front() else {
                    continue;
                };
                let Some(area) = self.pieces.area(front) else {
                    continue;
                };
                match part_of(area, window, false) {
                    Some(Part::Heading) => return Some(Landing::Join(front)),
                    Some(part) => return Some(Landing::Attach(front, part == Part::Last)),
                    None => {}
                }
            }
        }
        let here = (window.0 - origin.0, window.1 - origin.1);
        let layout = lay(&own, size);
        for (side, index, area) in &layout.groups {
            let front = own.edge(*side).groups[*index].front()?;
            let Some(part) = part_of(*area, here, *side == Side::Bottom) else {
                continue;
            };
            return Some(match part {
                Part::Heading => Landing::Join(front),
                // A section goes back among the others.
                _ if front == PanelKind::Properties
                    && stack.kinds().iter().all(|kind| kind.is_section()) =>
                {
                    Landing::Home
                }
                Part::First => Landing::Beside(*side, *index),
                Part::Last => Landing::Beside(*side, index + 1),
            });
        }
        empty_side(&layout, size, here).map(|side| Landing::Beside(side, 0))
    }

    /// The place lit for what is carried, in the window, and its name.
    fn lit_place(&self, landing: Landing, stack: &Stack) -> Option<(Area, &'static str)> {
        if landing == Landing::Timeline {
            return Some((self.curves_home()?, strings::curves_back()));
        }
        if !self.at_hand() {
            return self.join_place(landing, stack);
        }
        let (origin, size) = self.pieces.room.get()?;
        let own = self.panels_left();
        let layout = lay(&own, size);
        let group_of = |kind: PanelKind| {
            let floating = own.stack(kind).and_then(|stack| {
                let group = stack
                    .groups
                    .iter()
                    .find(|group| group.tabs.contains(&kind))?;
                self.pieces.area(group.front()?)
            });
            floating.or_else(|| {
                let at = layout
                    .groups
                    .iter()
                    .find(|(side, at, _)| own.edge(*side).groups[*at].tabs.contains(&kind));
                at.map(|(_, _, area)| area.moved(origin))
            })
        };
        let half = |area: Area, last: bool, across: bool| {
            let (w, h) = if across {
                (area.w / 2.0, area.h)
            } else {
                (area.w, area.h / 2.0)
            };
            let away = f32::from(u8::from(last));
            let (x, y) = if across {
                (area.x + away * w, area.y)
            } else {
                (area.x, area.y + away * h)
            };
            Area::new((x, y), (w, h))
        };
        match landing {
            Landing::Join(kind) => Some((group_of(kind)?, strings::panel_join())),
            Landing::Attach(kind, under) => Some((
                half(group_of(kind)?, under, false),
                if under {
                    strings::panel_under()
                } else {
                    strings::panel_over()
                },
            )),
            Landing::Beside(side, at) => {
                let across = side == Side::Bottom;
                let find = |at: usize| {
                    let found =
                        |(own, index, _): &&(Side, usize, Area)| (*own, *index) == (side, at);
                    layout
                        .groups
                        .iter()
                        .find(found)
                        .map(|(_, _, area)| area.moved(origin))
                };
                // Before the first one, or in the half of the one it follows.
                let pointer = self.pieces.drag.as_ref()?.at;
                let here = (f32::from(pointer.x), f32::from(pointer.y));
                if let Some(area) = find(at).filter(|area| area.holds(here)) {
                    let name = match across {
                        true => strings::panel_before(),
                        false => strings::panel_over(),
                    };
                    return Some((half(area, false, across), name));
                }
                if let Some(area) = at.checked_sub(1).and_then(find) {
                    let name = match across {
                        true => strings::panel_after(),
                        false => strings::panel_under(),
                    };
                    return Some((half(area, true, across), name));
                }
                let mut after = own.into_owned();
                after.at_side(stack, side, 0);
                let area = lay(&after, size).side(side)?;
                Some((area.moved(origin), strings::panel_dock()))
            }
            _ => None,
        }
    }

    /// The lit place with its name.
    pub(super) fn lit_view(
        &self,
        landing: Landing,
        stack: &Stack,
        palette: &Palette,
    ) -> Option<[AnyElement; 2]> {
        let (area, name) = self.lit_place(landing, stack)?;
        let light = designer_ui::rgba((palette.accent << 8) | 0x33);
        let place = || {
            div()
                .absolute()
                .left(px(area.x + LIT))
                .top(px(area.y + LIT))
                .w(px(area.w - 2.0 * LIT))
                .h(px(area.h - 2.0 * LIT))
        };
        Some([
            place()
                .rounded(px(metrics::SPACE_S))
                .border_2()
                .border_color(rgb(palette.accent))
                .bg(light)
                .into_any_element(),
            // Apart, to go over the panel that is carried.
            place()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .h(px(30.0))
                        .px(px(metrics::SPACE_M))
                        .rounded_full()
                        .bg(rgb(palette.accent))
                        .text_color(rgb(palette.panel))
                        .text_size(px(metrics::TEXT_S))
                        .font_weight(designer_ui::FontWeight::SEMIBOLD)
                        .shadow(vec![raised_shadow(palette, 1.0)])
                        .child(name),
                )
                .into_any_element(),
        ])
    }

    // Sizes.

    /// The strip over an edge. A double click gives back the usual size.
    fn edge_grip(
        &self,
        grip: Grip,
        line: Area,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        const REACH: f32 = 4.0;
        let upright = line.w == 0.0;
        let id = match grip {
            Grip::Side(side) => ("side-grip", side as usize),
            Grip::After(side, at) => ("group-grip", side as usize * 16 + at),
            Grip::Corner(kind) | Grip::Flank(kind, _) => ("corner-grip", kind as usize),
        };
        let area = if upright {
            Area::new((line.x - REACH, line.y), (2.0 * REACH, line.h))
        } else {
            Area::new((line.x, line.y - REACH), (line.w, 2.0 * REACH))
        };
        let accent = palette.accent;
        let active = (self.pieces.stretch).is_some_and(|stretch| stretch.grip == grip);
        let bar = div()
            .absolute()
            .map(|this| {
                if upright {
                    this.left(px(REACH / 2.0)).top_0().w(px(REACH)).h_full()
                } else {
                    this.top(px(REACH / 2.0)).left_0().h(px(REACH)).w_full()
                }
            })
            .when(active, |this| this.bg(rgb(accent)));
        put(area)
            .id(id)
            .group("edge-grip")
            .occlude()
            .map(|this| {
                if upright {
                    this.cursor_col_resize()
                } else {
                    this.cursor_row_resize()
                }
            })
            .child(bar.group_hover("edge-grip", move |style| style.bg(rgb(accent))))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.stretch_start(grip, event, window, cx);
                }),
            )
            .into_any_element()
    }

    /// The strip over the side of what floats that looks at the canvas.
    pub(super) fn flank_grip(
        &self,
        kind: PanelKind,
        at_left: bool,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        const REACH: f32 = 6.0;
        let grip = Grip::Flank(kind, at_left);
        let accent = palette.accent;
        let active = (self.pieces.stretch).is_some_and(|stretch| stretch.grip == grip);
        div()
            .id(("flank-grip", kind as usize))
            .group("flank-grip")
            .absolute()
            .top(px(metrics::RADIUS_L))
            // The corner is another grip.
            .bottom(px(24.0))
            .w(px(REACH))
            .map(|this| {
                if at_left {
                    this.left_0()
                } else {
                    this.right_0()
                }
            })
            .occlude()
            .cursor_col_resize()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .h_full()
                    .w(px(2.0))
                    .map(|this| {
                        if at_left {
                            this.left_0()
                        } else {
                            this.right_0()
                        }
                    })
                    .when(active, |this| this.bg(rgb(accent)))
                    .group_hover("flank-grip", move |style| style.bg(rgb(accent))),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.stretch_start(grip, event, window, cx);
                }),
            )
            .into_any_element()
    }

    /// The corner that resizes what floats.
    pub(super) fn corner_grip(
        &self,
        kind: PanelKind,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ink = palette.text_muted;
        div()
            .id(("corner-grip", kind as usize))
            .absolute()
            .right(px(2.0))
            .bottom(px(2.0))
            .size(px(18.0))
            .occlude()
            .cursor(designer_ui::CursorStyle::ResizeUpLeftDownRight)
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
                        let at = |x: f32, y: f32| {
                            bounds.origin + designer_ui::point(px(2.0 + x), px(2.0 + y))
                        };
                        for near in [5.25, 9.6] {
                            let mut path = designer_ui::PathBuilder::stroke(px(1.4));
                            path.move_to(at(12.25, near));
                            path.line_to(at(near, 12.25));
                            if let Ok(path) = path.build() {
                                window.paint_path(path, rgb(ink));
                            }
                        }
                    },
                )
                .size_full(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.stretch_start(Grip::Corner(kind), event, window, cx);
                }),
            )
            .into_any_element()
    }

    fn stretch_start(
        &mut self,
        grip: Grip,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Keep the focus where it was and the canvas out of it.
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
        if event.click_count >= 2 {
            self.pieces.stretch = None;
            self.usual_size(grip);
            return;
        }
        let had = match grip {
            Grip::Corner(kind) | Grip::Flank(kind, _) => {
                let Some(area) = self.pieces.area(kind) else {
                    return;
                };
                (area.w, area.h - HEAD)
            }
            Grip::Side(side) => {
                let Some(area) = self.hand_layout().and_then(|layout| layout.side(side)) else {
                    return;
                };
                (
                    if side == Side::Bottom {
                        area.h - HEAD
                    } else {
                        area.w
                    },
                    0.0,
                )
            }
            Grip::After(side, at) => {
                let Some(layout) = self.hand_layout() else {
                    return;
                };
                let sizes: Vec<_> = (layout.groups.iter())
                    .filter(|(own, ..)| *own == side)
                    .map(|(_, _, area)| {
                        if side == Side::Bottom {
                            area.w
                        } else {
                            area.h - HEAD
                        }
                    })
                    .collect();
                if at + 1 >= sizes.len() {
                    return;
                }
                (sizes[at], sizes[at + 1])
            }
        };
        self.pieces.stretch = Some(Stretch {
            grip,
            from: event.position,
            at: event.position,
            had,
            moved: false,
        });
    }

    fn hand_layout(&self) -> Option<Layout> {
        let (_, size) = self.pieces.room.get().filter(|_| self.at_hand())?;
        Some(lay(self.panels(), size))
    }

    /// Give back the size it comes with.
    fn usual_size(&mut self, grip: Grip) {
        let own = self.panels_mut();
        match grip {
            Grip::Side(side) => own.edge_mut(side).size = None,
            Grip::After(side, _) => {
                for group in &mut own.edge_mut(side).groups {
                    group.size = None;
                }
            }
            Grip::Flank(kind, _) => {
                if let Some(width) = own.across_mut(kind) {
                    *width = None;
                }
            }
            Grip::Corner(kind) => {
                if let Some(width) = own.across_mut(kind) {
                    *width = None;
                }
                if let Some(group) = own.group_mut(kind) {
                    group.size = None;
                }
            }
        }
        self.canvas.borrow_mut().glide();
        self.pieces.unsaved = true;
    }

    pub(super) fn stretch_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(mut stretch) = self.pieces.stretch else {
            return;
        };
        if !event.dragging() {
            // The button was released outside the window.
            self.stretch_end(cx);
            return;
        }
        let far = event.position - stretch.from;
        let (dx, dy) = (f32::from(far.x), f32::from(far.y));
        let (had, first) = (stretch.had, !stretch.moved);
        stretch.at = event.position;
        stretch.moved = true;
        self.pieces.stretch = Some(stretch);
        cx.notify();
        match stretch.grip {
            Grip::Side(side) => {
                let own = self.panels_mut().edge_mut(side);
                let (least, _) = side_sizes(&own.groups, side);
                let (most, by) = match side {
                    Side::Left => (WIDEST, dx),
                    Side::Right => (WIDEST, -dx),
                    Side::Bottom => (LOW.1, -dy),
                };
                own.size = Some((had.0 + by).clamp(least, most).round());
                self.canvas.borrow_mut().follow_center();
            }
            Grip::After(side, at) => {
                if first {
                    self.hold_sizes(side);
                }
                let (by, least) = if side == Side::Bottom {
                    (dx, 180.0)
                } else {
                    (dy, LEAST_BODY)
                };
                let both = had.0 + had.1;
                let size = (had.0 + by).min(both - least).max(least).round();
                let groups = &mut self.panels_mut().edge_mut(side).groups;
                let last = groups.len() - 1;
                groups[at].size = Some(size);
                if at + 1 < last {
                    groups[at + 1].size = Some(both - size);
                }
            }
            Grip::Corner(kind) => {
                self.stretch_floating(kind, (had.0 + dx, Some(had.1 + dy)));
            }
            Grip::Flank(kind, at_left) => {
                let by = if at_left { -dx } else { dx };
                self.stretch_floating(kind, (had.0 + by, None));
            }
        }
    }

    /// Give the size they have to the groups of a side that had none, but the
    /// last one, that takes what is left.
    fn hold_sizes(&mut self, side: Side) {
        let Some(layout) = self.hand_layout() else {
            return;
        };
        let groups = &mut self.panels_mut().edge_mut(side).groups;
        let last = groups.len().saturating_sub(1);
        for (own, at, area) in layout.groups {
            if own == side && at < last {
                let size = if side == Side::Bottom {
                    area.w
                } else {
                    area.h - HEAD
                };
                groups[at].size = Some(size);
            }
        }
        if let Some(group) = groups.last_mut() {
            group.size = None;
        }
    }

    pub(super) fn stretch_end(&mut self, cx: &mut Context<Self>) {
        let Some(stretch) = self.pieces.stretch.take() else {
            return;
        };
        cx.notify();
        if !stretch.moved {
            return;
        }
        if let Grip::Side(side) = stretch.grip
            && let Some(area) = self.hand_layout().and_then(|layout| layout.side(side))
        {
            // Remember what is on screen, not a size the window cut short.
            let size = if side == Side::Bottom {
                area.h - HEAD
            } else {
                area.w
            };
            self.panels_mut().edge_mut(side).size = Some(size.round());
        }
        self.pieces.unsaved = true;
        self.settle_zoom();
    }

    /// The size of the side being resized, by the pointer.
    fn side_measure(
        &self,
        side: Side,
        area: Area,
        origin: (f32, f32),
        palette: &Palette,
    ) -> Option<AnyElement> {
        let stretch = (self.pieces.stretch)
            .filter(|stretch| stretch.moved && stretch.grip == Grip::Side(side))?;
        const AWAY: f32 = 16.0;
        let (x, y) = (
            f32::from(stretch.at.x) - origin.0,
            f32::from(stretch.at.y) - origin.1,
        );
        let ((x, y), size) = match side {
            Side::Left => ((area.right() + AWAY, y - MEASURE.1 - AWAY), area.w),
            Side::Right => ((area.x - AWAY - MEASURE.0, y - MEASURE.1 - AWAY), area.w),
            Side::Bottom => ((x + AWAY, area.y - AWAY - MEASURE.1), area.h - HEAD),
        };
        Some(
            put(Area::new((x, y.max(0.0)), MEASURE))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(metrics::RADIUS))
                .border_1()
                .border_color(rgb(palette.border))
                .bg(rgb(palette.raised))
                .font_weight(designer_ui::FontWeight::SEMIBOLD)
                .shadow(vec![raised_shadow(palette, 1.0)])
                .child(format!("{size:.0}"))
                .into_any_element(),
        )
    }

    // The menu of a tab.

    fn open_tab_menu(
        &mut self,
        kind: PanelKind,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let under = self.pieces.tab_area(kind);
        let Some(at) = at
            .or(under
                .map(|area| designer_ui::point(px(area.x), px(area.bottom() + metrics::SPACE_XS))))
        else {
            return;
        };
        self.show_tab(kind, cx);
        self.pieces.tab_menu = Some((kind, at));
        window.focus(&self.menu_focus);
        cx.notify();
    }

    /// Put the focus back on a tab, wherever it is now.
    pub(super) fn focus_tab(&self, kind: PanelKind, window: &mut Window, cx: &mut Context<Self>) {
        if self.panels().holds(kind) && !self.panels().is_docked(kind) {
            window.focus(&self.item_handle(FocusItem::Tab(kind), cx));
        } else {
            window.focus(&self.focus);
        }
    }

    pub(super) fn tab_menu_view(
        &self,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (kind, at) = self.pieces.tab_menu?;
        let groups = (self.tab_moves(kind).into_iter())
            .map(|group| {
                let item = |(icon, name, own): (Icon, SharedString, TabMove)| {
                    MenuItem::new(icon, name, "", move |this, window, cx| {
                        this.move_tab(kind, own, cx);
                        this.focus_tab(kind, window, cx);
                    })
                };
                group.into_iter().map(item).collect()
            })
            .collect();
        Some(self.popup_menu(at, groups, window, palette, cx))
    }

    /// What can be done with a panel from its tab.
    fn tab_moves(&self, kind: PanelKind) -> Vec<Vec<(Icon, SharedString, TabMove)>> {
        let own = self.panels();
        let alone = own
            .stack(kind)
            .is_some_and(|stack| stack.kinds().len() == 1);
        let mut places = Vec::new();
        let mut sizes = Vec::new();
        if self.at_hand() {
            for (side, icon, name) in [
                (Side::Left, Icon::PanelLeft, strings::panel_left()),
                (Side::Right, Icon::PanelRight, strings::panel_right()),
                (Side::Bottom, Icon::PanelBottom, strings::panel_bottom()),
            ] {
                let there = &own.edge(side).groups;
                if there.last().is_none_or(|last| last.tabs != [kind]) {
                    places.push((icon, name.into(), TabMove::Side(side)));
                }
            }
            if let Some((side, at)) = own.at(kind) {
                let groups = &own.edge(side).groups;
                let shared = groups[at].tabs.len() > 1;
                let [up, down] = if side == Side::Bottom {
                    [
                        (Icon::ChevronLeft, strings::panel_step_left()),
                        (Icon::ChevronRight, strings::panel_step_right()),
                    ]
                } else {
                    [
                        (Icon::ArrowUp, strings::panel_up()),
                        (Icon::ArrowDown, strings::panel_down()),
                    ]
                };
                if shared || at > 0 {
                    places.push((up.0, up.1.into(), TabMove::Step(-1)));
                }
                if shared || at + 1 < groups.len() {
                    places.push((down.0, down.1.into(), TabMove::Step(1)));
                }
                sizes.push((
                    Icon::Plus,
                    strings::panel_larger().into(),
                    TabMove::Grow(1.0),
                ));
                sizes.push((
                    Icon::Minus,
                    strings::panel_smaller().into(),
                    TabMove::Grow(-1.0),
                ));
                sizes.push((
                    Icon::Reset,
                    strings::panel_usual_size().into(),
                    TabMove::Usual,
                ));
            }
        }
        if let Some(stack) = own.stack(kind) {
            let folded = (own.groups()).any(|group| group.folded && group.tabs.contains(&kind));
            let (icon, name) = if folded {
                (Icon::ChevronDown, strings::panel_unfold())
            } else {
                (Icon::ChevronUp, strings::panel_fold())
            };
            places.push((icon, name.into(), TabMove::Fold));
            if !folded {
                sizes.push((
                    Icon::Plus,
                    strings::panel_larger().into(),
                    TabMove::Grow(1.0),
                ));
                sizes.push((
                    Icon::Minus,
                    strings::panel_smaller().into(),
                    TabMove::Grow(-1.0),
                ));
            }
            sizes.push((
                Icon::Reset,
                strings::panel_usual_size().into(),
                TabMove::Usual,
            ));
            debug_assert!(!stack.groups.is_empty());
        }
        if !alone {
            places.push((Icon::Window, strings::panel_float().into(), TabMove::Float));
        }
        let hand = self.at_hand();
        let others: Vec<PanelKind> = (own.groups())
            .filter(|group| !group.tabs.contains(&kind))
            .filter_map(Group::front)
            .filter(|front| hand || *front != PanelKind::Timeline)
            .collect();
        let mut joins: Vec<(Icon, SharedString, TabMove)> = (others.iter())
            .map(|front| {
                let name = strings::panel_join_with(strings::panel_name(*front));
                (Icon::Group, name.into(), TabMove::Join(*front))
            })
            .collect();
        // Under those that float.
        joins.extend(
            others
                .iter()
                .filter(|front| own.stack(**front).is_some())
                .map(|front| {
                    let name = strings::panel_stick_to(strings::panel_name(*front));
                    (Icon::ArrowDown, name.into(), TabMove::Stick(*front))
                }),
        );
        let close = if kind.is_section() {
            strings::panel_return()
        } else {
            strings::panel_close()
        };
        let mut groups = vec![places, joins, sizes];
        // Beside the timeline the curves are at home.
        if kind != PanelKind::Curves || own.holds(kind) {
            groups.push(vec![(Icon::Close, close.into(), TabMove::Close)]);
        }
        groups.retain(|group| !group.is_empty());
        groups
    }

    fn move_tab(&mut self, kind: PanelKind, to: TabMove, cx: &mut Context<Self>) {
        let own = self.panels();
        let lifted = own.lift(kind, false);
        let place = own.at(kind);
        match to {
            TabMove::Close => return self.close_piece(kind, cx),
            TabMove::Fold => return self.fold_group(kind, cx),
            TabMove::Stick(to) => self.panels_mut().attach(&lifted, to, true),
            TabMove::Grow(by) if own.stack(kind).is_some() => {
                const STEP: f32 = 24.0;
                if let Some(area) = self.pieces.area(kind) {
                    let size = (area.w + by * STEP, Some(area.h - HEAD + by * STEP));
                    self.stretch_floating(kind, size);
                }
            }
            TabMove::Float => {
                let size = self.stack_size(&lifted);
                let spot = self.free_place(kind, size);
                self.panels_mut().land(&lifted, spot.0, spot.1);
                self.pieces.since.insert(kind, Instant::now());
            }
            TabMove::Side(side) => self.panels_mut().at_side(&lifted, side, usize::MAX),
            TabMove::Join(with) => self.panels_mut().join(&lifted, with),
            TabMove::Step(by) => {
                let Some((side, at)) = place else {
                    return;
                };
                let shared = own.edge(side).groups[at].tabs.len() > 1;
                let to = match (shared, by < 0) {
                    (true, true) => at,
                    (true, false) | (false, false) => at + 1,
                    (false, true) => at.saturating_sub(1),
                };
                self.panels_mut().at_side(&lifted, side, to);
            }
            TabMove::Grow(by) => {
                const STEP: f32 = 24.0;
                let Some(((side, _), layout)) = place.zip(self.hand_layout()) else {
                    return;
                };
                let Some(area) = layout.side(side) else {
                    return;
                };
                let edge = self.panels_mut().edge_mut(side);
                let (least, _) = side_sizes(&edge.groups, side);
                let (size, most) = if side == Side::Bottom {
                    (area.h - HEAD, LOW.1)
                } else {
                    (area.w, WIDEST)
                };
                edge.size = Some((size + by * STEP).clamp(least, most).round());
            }
            TabMove::Usual => {
                if own.stack(kind).is_some() {
                    self.usual_size(Grip::Corner(kind));
                } else if let Some((side, _)) = place {
                    self.usual_size(Grip::Side(side));
                    self.usual_size(Grip::After(side, 0));
                }
            }
        }
        self.canvas.borrow_mut().glide();
        self.pieces.unsaved = true;
        cx.notify();
    }
}

/// A command of the menu of a tab.
#[derive(Clone, Copy)]
enum TabMove {
    Side(Side),
    Step(i8),
    Float,
    Join(PanelKind),
    /// Under another one that floats.
    Stick(PanelKind),
    Fold,
    Grow(f32),
    Usual,
    Close,
}

/// An element with a place in its parent.
fn put(area: Area) -> Div {
    div()
        .absolute()
        .left(px(area.x))
        .top(px(area.y))
        .w(px(area.w))
        .h(px(area.h))
}

#[cfg(test)]
mod tests {
    use super::*;
    use PanelKind as P;
    use designer_engine::arrangement::Mode;

    const BODY: (f32, f32) = (1384.0, 852.0);

    fn usual(mode: Mode) -> Arrangement {
        Arrangement::usual(Interface::ByHand, mode)
    }

    fn area(layout: &Layout, side: Side, at: usize) -> Area {
        let found = layout
            .groups
            .iter()
            .find(|own| (own.0, own.1) == (side, at));
        found.expect("there").2
    }

    #[test]
    fn a_room_is_divided_without_leaving_any() {
        assert_eq!(share(800.0, &[None, None], 80.0), [400.0, 400.0]);
        assert_eq!(share(800.0, &[Some(150.0), None], 80.0), [150.0, 650.0]);
        // Alone, it takes all.
        assert_eq!(share(800.0, &[Some(150.0)], 80.0), [800.0]);
        assert_eq!(share(300.0, &[Some(500.0), None], 80.0), [220.0, 80.0]);
        let tight = share(100.0, &[Some(500.0), Some(90.0), None], 80.0);
        assert!(tight.iter().all(|size| *size >= 0.0));
    }

    #[test]
    fn the_sides_are_as_drawn() {
        let layout = lay(&usual(Mode::Design), BODY);
        assert_eq!(layout.canvas, Area::new((248.0, 0.0), (864.0, 852.0)));
        assert_eq!(area(&layout, Side::Left, 0).h, HEAD + metrics::PAGES_HEIGHT);
        assert_eq!(area(&layout, Side::Left, 1).bottom(), 852.0);
        let mut own = usual(Mode::Animate);
        let layout = lay(&own, BODY);
        let low = area(&layout, Side::Bottom, 0);
        assert_eq!((low.w, low.h), (1384.0, HEAD + metrics::TIMELINE_HEIGHT));
        assert_eq!(layout.canvas.h, 852.0 - low.h);
        // Without panels a side is not there.
        own.close(P::Layers);
        assert_eq!(lay(&own, BODY).canvas.x, 0.0);
    }

    #[test]
    fn large_sides_give_way_to_the_canvas_in_a_small_window() {
        let mut own = usual(Mode::Animate);
        own.left.size = Some(9000.0);
        own.right.size = Some(560.0);
        own.bottom.size = Some(700.0);
        for width in [metrics::NARROW_BREAKPOINT, 1000.0, 1440.0] {
            let layout = lay(&own, (width, 652.0));
            assert!(layout.canvas.w >= MIN_CANVAS - 0.01, "{width}");
            assert!(layout.canvas.x >= 180.0);
            assert!(layout.canvas.h >= ABOVE_TIMELINE - metrics::HEADER_HEIGHT - 0.01);
        }
    }

    #[test]
    fn a_group_has_a_heading_and_two_halves() {
        let area = Area::new((100.0, 0.0), (200.0, 400.0));
        assert_eq!(part_of(area, (150.0, 10.0), false), Some(Part::Heading));
        assert_eq!(part_of(area, (150.0, 150.0), false), Some(Part::First));
        assert_eq!(part_of(area, (150.0, 300.0), false), Some(Part::Last));
        assert_eq!(part_of(area, (150.0, 300.0), true), Some(Part::First));
        assert_eq!(part_of(area, (50.0, 300.0), true), None);
    }

    #[test]
    fn only_an_empty_side_takes_what_comes_close() {
        let mut own = usual(Mode::Design);
        assert_eq!(empty_side(&lay(&own, BODY), BODY, (10.0, 300.0)), None);
        own.close(P::Pages);
        own.close(P::Layers);
        let layout = lay(&own, BODY);
        assert_eq!(empty_side(&layout, BODY, (39.0, 300.0)), Some(Side::Left));
        assert_eq!(empty_side(&layout, BODY, (41.0, 300.0)), None);
        assert_eq!(
            empty_side(&layout, BODY, (500.0, 830.0)),
            Some(Side::Bottom)
        );
        assert_eq!(empty_side(&layout, BODY, (-5.0, 300.0)), None);
    }
}
