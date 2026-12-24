//! The focus interface: one piece at a time. The canvas flies to what is
//! selected, the rest dims, and what matters of it is told around it.

use super::clear_view::card;
use super::pieces::Area;
use super::*;
use crate::timeline::Channel;
use crate::{layers, motion};
use designer_core::{Animation, Sequence};
use designer_engine::preferences::{Dock, Interface, PanelKind};
use designer_render::document::{Veil, absolute_bounds};

const EDGE: f32 = metrics::FLOAT_MARGIN;
/// Part of the canvas the piece takes, across and down.
const TAKES: (f64, f64) = (0.44, 0.72);
/// Least room for a piece with notes at both sides.
const WITH_NOTES: f32 = 480.0;
/// Size of the buttons of the panels, which float under them.
const BUTTON: f32 = 44.0;
/// Largest zoom to look at something.
const CLOSEST: f64 = 12.0;
/// How much of the rest is covered.
const DIM: f32 = 0.8;
/// Height of the path at the top.
pub(super) const PATH: f32 = 40.0;
/// Size of a note, and what is left between two.
const NOTE: (f32, f32) = (132.0, 44.0);
const NOTE_GAP: f32 = 14.0;
/// Distance from the piece to its notes.
const AWAY: f32 = 52.0;
/// How far from the middle of the piece, as a part of its width, something is
/// still in the middle. The numbers of the zoom are not exact.
const IN_THE_MIDDLE: f64 = 0.001;
/// Most notes at each side.
const NOTES: usize = 3;
/// Size of the miniature of a sibling, and of its tile.
const MINI: (f32, f32) = (84.0, 34.0);
const TILE: (f32, f32) = (96.0, 64.0);
/// Room at a side of the canvas for the zoom.
const CORNER: f32 = 174.0;
/// Siblings drawn at once, around the one looked at.
const SIBLINGS: usize = 24;
/// Size of the timeline.
const TIMELINE: (f32, f32) = (760.0, 200.0);

/// What is looked at.
#[derive(Default)]
pub(super) struct Focused {
    page: Option<PageId>,
    screen: Option<Screen>,
    node: Option<NodeId>,
    /// Something inside it that is selected without going to it.
    inner: Option<NodeId>,
    /// What the panels took at each side when it was gone to.
    /// With them, also the width of the window.
    beside: [f32; 3],
    /// Drawings left until everything has its place and the page can be
    /// fitted between what floats.
    arriving: u8,
    /// The pieces beside, and which one was brought into view.
    scroll: designer_ui::ScrollHandle,
    in_view: std::cell::Cell<Option<NodeId>>,
    /// When the rest began to dim.
    since: Option<Instant>,
}

/// Something told about the piece.
#[derive(Clone, Debug, PartialEq)]
struct Note {
    label: String,
    value: String,
    /// The point of the page it is about.
    at: (f64, f64),
    /// What is looked at when it is pressed; the properties without it.
    goes: Option<NodeId>,
}

/// Where the notes go: for each one its corner and whether it is at the
/// right. `points` are what they are about and `limits` are where something
/// else ends at the left and begins at the right. The sides and the order are
/// chosen by `parts`, where the points are inside the piece from 0 to 1: they
/// do not change with the zoom, so no note jumps while it moves.
fn arrange(
    points: &[(f32, f32)],
    parts: &[(f64, f64)],
    piece: ((f32, f32), (f32, f32)),
    limits: (f32, f32),
) -> Vec<Option<((f32, f32), bool)>> {
    let ((left, top), (width, height)) = piece;
    let mut sides: [Vec<usize>; 2] = [Vec::new(), Vec::new()];
    let mut order: Vec<usize> = (0..points.len()).collect();
    // Those further from the middle choose first.
    order.sort_by(|a, b| {
        let far = |index: usize| (parts[index].0 - 0.5).abs();
        far(*b).total_cmp(&far(*a))
    });
    for index in order {
        let side = usize::from(parts[index].0 >= 0.5 - IN_THE_MIDDLE);
        if let Some(side) = [side, 1 - side]
            .into_iter()
            .find(|side| sides[*side].len() < NOTES)
        {
            sides[side].push(index);
        }
    }
    let mut places = vec![None; points.len()];
    for (side, mut notes) in sides.into_iter().enumerate() {
        notes.sort_by(|a, b| parts[*a].1.total_cmp(&parts[*b].1));
        let x = if side == 0 {
            // Never on the piece, even if something covers a part of it.
            (left - AWAY - NOTE.0)
                .max(limits.0 + EDGE)
                .min(left - NOTE.0 - metrics::SPACE_XS)
        } else {
            (left + width + AWAY)
                .min(limits.1 - NOTE.0 - EDGE)
                .max(left + width + metrics::SPACE_XS)
        };
        let all = notes.len() as f32 * (NOTE.1 + NOTE_GAP) - NOTE_GAP;
        let mut y = (top + height / 2.0 - all / 2.0).max(EDGE);
        for (row, index) in notes.iter().enumerate() {
            // As near its point as those after it let it be.
            let after = (notes.len() - row) as f32 * (NOTE.1 + NOTE_GAP) - NOTE_GAP;
            let lowest = (top + height + NOTE.1 - after).max(y);
            y = (points[*index].1 - NOTE.1 / 2.0).clamp(y, lowest);
            places[*index] = Some(((x, y), side == 1));
            y += NOTE.1 + NOTE_GAP;
        }
    }
    places
}

/// When a node moves, from its first key to its last one, with the clock of
/// the page.
fn moves(animation: &Animation, node: NodeId) -> Option<(u32, u32)> {
    fn walk(sequences: &[Sequence], start: u32, own: &mut Vec<(Option<SequenceId>, u32)>) {
        for sequence in sequences {
            let start = start + sequence.offset_ms;
            own.push((Some(sequence.id), start));
            walk(&sequence.children, start, own);
        }
    }
    let mut places = vec![(None, 0)];
    walk(&animation.sequences, 0, &mut places);
    let times: Vec<u32> = (places.into_iter())
        .flat_map(|(sequence, start)| {
            Channel::all()
                .filter_map(move |channel| channel.keys(animation, sequence, node))
                .flatten()
                .map(move |(time, _)| start + time)
        })
        .collect();
    Some((*times.iter().min()?, *times.iter().max()?))
}

/// What most matters of a node, in a few letters.
fn told(node: &Node) -> String {
    use crate::inspector::Field;
    match &node.kind {
        NodeKind::Text { style, .. } => {
            format!("{} {}", style.family, Field::FontSize.value(node))
        }
        _ => format!(
            "{} × {}",
            Field::Width.value(node),
            Field::Height.value(node)
        ),
    }
}

fn middle(bounds: Rect) -> (f64, f64) {
    (
        bounds.x + bounds.width / 2.0,
        bounds.y + bounds.height / 2.0,
    )
}

/// The notes of a piece in each mode.
fn notes(page: &Page, id: NodeId, screen: Screen) -> Vec<Note> {
    use crate::inspector::Field;
    let (Some(node), Some(bounds)) = (page.node(id), absolute_bounds(page, id)) else {
        return Vec::new();
    };
    let mut notes = Vec::new();
    match screen {
        Screen::Design => {
            let own = |field: Field, at: (f64, f64)| {
                (field.available(node)).then(|| Note {
                    label: field.label_for(node).to_owned(),
                    value: field.value(node),
                    at,
                    goes: None,
                })
            };
            let (right, bottom) = (bounds.x + bounds.width, bounds.y + bounds.height);
            if let NodeKind::Rectangle { corner_radius }
            | NodeKind::Frame { corner_radius, .. }
            | NodeKind::Image { corner_radius, .. } = node.kind
                && corner_radius > 0.0
            {
                let turn = corner_radius.min(bounds.width.min(bounds.height) / 2.0) * 0.3;
                notes.extend(own(Field::Radius, (bounds.x + turn, bounds.y + turn)));
            }
            if node.fill.is_some() {
                let at = (right, bounds.y + bounds.height * 0.8);
                notes.extend(own(Field::Fill, at));
            }
            if matches!(node.kind, NodeKind::Text { .. }) {
                notes.push(Note {
                    label: strings::panel_name(PanelKind::Text).to_owned(),
                    value: told(node),
                    at: (bounds.x, bounds.y + bounds.height * 0.3),
                    goes: None,
                });
            }
            if node.stroke.is_some() {
                notes.extend(own(
                    Field::StrokeColor,
                    (bounds.x + bounds.width * 0.7, bottom),
                ));
            }
            if node.opacity < 1.0 {
                notes.extend(own(
                    Field::Opacity,
                    (bounds.x, bounds.y + bounds.height * 0.8),
                ));
            }
            // What is on top first, as in the list of the layers.
            for child in node.children.iter().rev().filter(|child| child.visible) {
                if notes.len() >= 2 * NOTES {
                    break;
                }
                notes.extend(absolute_bounds(page, child.id).map(|bounds| Note {
                    label: child.name.clone(),
                    value: told(child),
                    // A line over letters would make them hard to read.
                    at: if matches!(child.kind, NodeKind::Text { .. }) {
                        (bounds.x, middle(bounds).1)
                    } else {
                        middle(bounds)
                    },
                    goes: Some(child.id),
                }));
            }
        }
        Screen::Animate => {
            fn walk(page: &Page, node: &Node, own: bool, notes: &mut Vec<Note>) {
                if notes.len() >= 2 * NOTES {
                    return;
                }
                if let Some((from, to)) = moves(&page.animation, node.id)
                    && let Some(bounds) = absolute_bounds(page, node.id)
                {
                    notes.push(Note {
                        label: node.name.clone(),
                        value: strings::time_range(from, to),
                        at: middle(bounds),
                        goes: (!own).then_some(node.id),
                    });
                }
                for child in node.children.iter().rev() {
                    walk(page, child, false, notes);
                }
            }
            walk(page, node, true, &mut notes);
        }
        Screen::Preview => {
            let own = (page.prototype.transitions.iter()).filter(|change| change.node == id);
            for change in own.take(NOTES) {
                notes.push(Note {
                    label: strings::trigger_label(change.trigger).to_owned(),
                    value: prototype_view::state_name(&page.prototype, change.to),
                    at: (bounds.x + bounds.width * 0.3, bounds.y),
                    goes: None,
                });
                notes.push(Note {
                    label: strings::curve().to_owned(),
                    value: format!(
                        "{} · {} ms",
                        strings::easing_label(change.easing),
                        change.duration_ms
                    ),
                    at: (bounds.x + bounds.width * 0.7, bounds.y + bounds.height),
                    goes: None,
                });
            }
        }
    }
    notes
}

/// The nodes beside one, it included, in the order they are painted.
fn siblings(page: &Page, id: Option<NodeId>) -> Vec<SharedNode> {
    let parent = id.and_then(|id| layers::ancestors(&page.nodes, id).last().copied());
    let all = match parent.and_then(|parent| page.node(parent)) {
        Some(parent) => &parent.children,
        None => &page.nodes,
    };
    let visible = || all.iter().filter(|node| node.visible);
    let at = visible().position(|node| Some(node.id) == id).unwrap_or(0);
    visible()
        .skip(at.saturating_sub(SIBLINGS / 2))
        .take(SIBLINGS)
        .cloned()
        .collect()
}

impl Shell {
    pub(super) fn is_focus(&self, mode: LayoutMode) -> bool {
        mode == LayoutMode::Wide && !self.home && self.interface == Interface::Focus
    }

    /// Go to what has been selected. Returns whether something moves.
    pub(super) fn focus_moving(&mut self, window: &Window) -> bool {
        if !self.is_focus(layout_mode(self.free_area(window).2)) {
            self.focused.node = None;
            self.focused.page = None;
            return self.canvas.borrow_mut().fly();
        }
        // Not while something is being dragged or written: it would move
        // under the pointer.
        let busy = self.drag.is_some()
            || self.selection_box.is_some()
            || self.route_drag.is_some()
            || self.path_edit.is_some()
            || self.editing_text();
        if self.focused.page != Some(self.page) {
            if self.focused.page.is_none() {
                self.focused.arriving = 2;
            }
            self.focused.page = Some(self.page);
            self.focused.node = None;
            self.focused.inner = None;
        }
        // Each mode leaves another room.
        if self.focused.screen.replace(self.screen) != Some(self.screen) {
            self.focused.arriving = 2;
        }
        // The panels leave another room, once they are let go.
        let [left, right] = self.side_insets();
        let width = if left + right > 0.0 {
            self.free_area(window).2
        } else {
            0.0
        };
        let beside = [left, right, width];
        if beside != self.focused.beside && self.pieces.at_rest() {
            self.focused.beside = beside;
            self.focused.arriving = self.focused.arriving.max(1);
            self.canvas.borrow_mut().hold_in_window();
            return true;
        }
        if self.focused.arriving > 0 {
            self.focused.arriving -= 1;
            if self.focused.arriving == 0 {
                let inner = self.focused.inner;
                self.focus_on(match inner {
                    Some(_) => self.focused.node,
                    None => self.selection,
                });
                self.focused.inner = inner;
            }
            return true;
        }
        if !busy
            && self.selection != self.focused.node
            && (self.selection.is_none() || self.selection != self.focused.inner)
        {
            self.focus_on(self.selection);
        }
        let dimming = self
            .focused
            .since
            .is_some_and(|since| motion::enabled() && since.elapsed() < motion::FLY);
        if dimming {
            self.generation += 1;
        }
        self.canvas.borrow_mut().fly() || dimming
    }

    fn focus_on(&mut self, id: Option<NodeId>) {
        // Where the moment or the state seen have it, that can be far from
        // its place in the design.
        let Some(page) = self.page_on_canvas() else {
            return;
        };
        let page = &*page;
        let area = match id {
            Some(id) => match absolute_bounds(page, id) {
                Some(bounds) => {
                    let room = (self.pieces.stage.get()).map_or(f32::MAX, |(_, size)| size.0);
                    // Without room for the notes, it takes theirs.
                    let across = if room < WITH_NOTES { TAKES.1 } else { TAKES.0 };
                    Some((bounds, across, TAKES.1))
                }
                None => return,
            },
            None => None,
        };
        if !self.canvas.borrow_mut().fly_to(page, area, CLOSEST) {
            return;
        }
        if self.focused.node.is_none() && id.is_some() {
            self.focused.since = Some(Instant::now());
        }
        self.focused.node = id;
        self.focused.inner = None;
        self.generation += 1;
    }

    /// Go out one step: to what holds what is looked at. Returns whether
    /// there was a step.
    pub(super) fn focus_out(&mut self) -> bool {
        if self.interface != Interface::Focus {
            return false;
        }
        let Some(node) = self.focused.node.filter(|_| self.selection.is_some()) else {
            return false;
        };
        if self.focused.inner.take().is_some() {
            self.go_to(Some(node));
            return true;
        }
        let holder = (self.session.document().page(self.page))
            .and_then(|page| layers::ancestors(&page.nodes, node).last().copied());
        self.go_to(holder);
        true
    }

    /// Select something that is not pressed in the tree, whose row comes into
    /// view.
    fn go_to(&mut self, id: Option<NodeId>) {
        self.selection = id;
        if let Some(id) = id {
            self.reveal_layer(id);
        }
    }

    /// What dims the canvas around the piece.
    pub(super) fn veil(&self, background: Color) -> Option<Veil> {
        if self.interface != Interface::Focus {
            return None;
        }
        let node = self.focused.node?;
        let part = self.focused.since.map_or(1.0, |since| {
            (since.elapsed().as_secs_f32() / motion::duration(motion::FLY).as_secs_f32()).min(1.0)
        });
        let alpha = DIM * motion::brake(part) * 255.0;
        Some(Veil {
            node,
            color: Color {
                a: alpha.round() as u8,
                ..background
            },
        })
    }

    pub(super) fn focus_space(
        &self,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let (left, top, width, height) = self.free_area(window);
        let (origin, size) = (
            (left, top + metrics::HEADER_HEIGHT),
            (width, height - metrics::HEADER_HEIGHT),
        );
        let (away, seen) = self.arrival();
        let page = (self.session.document().pages.iter()).find(|page| page.id == self.page);
        let animating = self.screen == Screen::Animate;
        // The panels float under their buttons.
        let under = BUTTON + metrics::SPACE_M;
        let mut yard = (
            (origin.0, origin.1 + under),
            (size.0, (size.1 - under).max(1.0)),
        );
        self.pieces.canvas.set(Some(yard));
        self.pieces.tree.set(self.tree_height());
        let [at_left, at_right] = self.side_insets();
        let room = size.0 - at_left - at_right;
        let at_bottom = self.toolbar.dock == Dock::Bottom;
        let bar = if at_bottom {
            metrics::TOOLBAR + metrics::SPACE_M
        } else if room < 2.0 * (EDGE + CORNER) + 3.0 * TILE.0 {
            // Over the zoom, with no room beside it.
            metrics::TOOL + 2.0 * metrics::SPACE_M
        } else {
            0.0
        };
        let bottom = EDGE + bar;
        // Without room for the timeline between them, the panels end over it.
        let crowded = animating && room - 2.0 * EDGE < TIMELINE.0.min(size.0 - 2.0 * EDGE);
        let (timeline_left, timeline_room) = if crowded {
            yard.1.1 = (yard.1.1 - bottom - TIMELINE.1).max(1.0);
            (0.0, size.0)
        } else {
            (at_left, room)
        };
        let beside = page.map_or_else(Vec::new, |page| siblings(page, self.focused.node));
        let below = if animating {
            TIMELINE.1 + metrics::SPACE_M
        } else if beside.len() > 1 {
            TILE.1 + 2.0 * metrics::SPACE_S + metrics::SPACE_M
        } else {
            0.0
        };
        // The bar and the zoom go in what the panels leave.
        let top = EDGE + PATH;
        let stage = ((at_left, top), (room, (size.1 - top).max(1.0)));
        let canvas = self.staged_canvas(origin, stage, size, Some(yard), window, palette, cx);
        // What is looked at goes between the path and what is below.
        // In a narrow room the zoom is over it too.
        let zoom = self.fixed_over_canvas(stage.1)[1];
        let high = if zoom.y < stage.1.1 / 2.0 {
            zoom.bottom()
        } else {
            0.0
        };
        let over = [at_left, top + high, at_right, bottom + below];
        self.canvas.borrow_mut().set_stage(over);
        // Where the state or the moment seen have it.
        let staged = self.page_on_canvas();
        let notes = staged
            .as_deref()
            .zip(self.focused.node)
            .filter(|_| self.drag.is_none() && !self.editing_text())
            .map(|(page, id)| {
                let limits = (at_left, size.0 - at_right);
                self.notes_view(page, id, origin, limits, palette, cx)
            })
            .unwrap_or_default();
        let path_width = 560.0_f32.min(size.0 - 2.0 * (EDGE + 60.0));
        let properties = PanelKind::properties(self.screen.mode());
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(canvas)
            .children(notes)
            .child(
                card(palette)
                    .left(px((size.0 - path_width) / 2.0))
                    .top(px(EDGE - away))
                    .w(px(path_width))
                    .h(px(PATH))
                    .opacity(seen)
                    .bg(rgb(palette.raised))
                    .children(page.map(|page| self.focus_path(page, palette, cx))),
            )
            .child(
                self.focus_button(
                    "focus-layers",
                    Icon::PanelLeft,
                    PanelKind::Layers,
                    palette,
                    cx,
                )
                .left(px(EDGE - away))
                .opacity(seen),
            )
            .child(
                self.focus_button("focus-properties", Icon::Settings, properties, palette, cx)
                    .right(px(EDGE - away))
                    .opacity(seen),
            )
            .when(!animating && beside.len() > 1, |this| {
                this.children(page.map(|page| {
                    let place = (at_left, room, if bar > 0.0 { EDGE } else { EDGE + CORNER });
                    self.siblings_view(page, &beside, place, palette, cx)
                        .bottom(px(bottom - away))
                        .opacity(seen)
                }))
            })
            .when(animating, |this| {
                let width = TIMELINE.0.min(timeline_room - 2.0 * EDGE);
                this.child(
                    card(palette)
                        .left(px(timeline_left + (timeline_room - width) / 2.0))
                        .w(px(width))
                        .bottom(px(bottom - away))
                        .opacity(seen)
                        .child(
                            self.timeline(LayoutMode::Narrow, TIMELINE.1, palette, cx)
                                .border_color(rgb(palette.panel)),
                        ),
                )
            })
    }

    /// The button that opens a panel, and closes it.
    fn focus_button(
        &self,
        id: &'static str,
        icon: Icon,
        kind: PanelKind,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let open = self.piece_seen(kind);
        card(palette)
            .top(px(EDGE))
            .p(px(5.0))
            .bg(rgb(palette.raised))
            .child(
                icon_button(id, icon, strings::panel_name(kind), palette, open)
                    .size(px(metrics::TOOL))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.piece_seen(kind) {
                            this.close_piece(kind, cx);
                        } else {
                            this.open_piece(kind, None, cx);
                        }
                    })),
            )
    }

    /// The way from the page to the piece.
    fn focus_path(&self, page: &Page, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let mut steps: Vec<(Option<NodeId>, Icon, SharedString)> =
            vec![(None, Icon::Page, page.name.clone().into())];
        if let Some(id) = self.focused.node {
            let holders = layers::ancestors(&page.nodes, id);
            steps.extend(holders.into_iter().chain([id]).filter_map(|id| {
                let node = page.node(id)?;
                Some((Some(id), layer_icon(node), node.name.clone().into()))
            }));
        }
        // The nearest ones, if they are many.
        let first = steps.len().saturating_sub(4);
        let last = steps.len() - 1;
        let mut views = Vec::new();
        for (index, (id, icon, name)) in steps.into_iter().enumerate().skip(first) {
            if index > first {
                views.push(
                    icon_image(Icon::ChevronRight, palette.text_muted)
                        .flex_none()
                        .size(px(metrics::ICON_SMALL))
                        .into_any_element(),
                );
            }
            let here = index == last;
            views.push(
                div()
                    .id(("focus-step", index))
                    .tab_index(0)
                    .flex()
                    .min_w_0()
                    .items_center()
                    .gap(px(metrics::SPACE_XS))
                    .h(px(metrics::ROW_HEIGHT))
                    .px(px(6.0))
                    .rounded(px(metrics::RADIUS))
                    .border_1()
                    .border_color(transparent_black())
                    .focus(|style| style.border_color(rgb(palette.focus_ring)))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(palette.hover)))
                    .when(index == first, |this| {
                        this.child(
                            icon_image(icon, palette.accent)
                                .flex_none()
                                .size(px(metrics::ICON_SMALL)),
                        )
                    })
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .when(here, |this| {
                                this.font_weight(designer_ui::FontWeight::SEMIBOLD)
                            })
                            .when(!here, |this| this.text_color(rgb(palette.text_muted)))
                            .child(name),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.go_to(id);
                        this.focused.inner = None;
                        this.redraw(cx);
                    }))
                    .into_any_element(),
            );
        }
        let hint = if self.focused.node.is_some() {
            strings::focus_back()
        } else {
            strings::focus_hint()
        };
        div()
            .flex()
            .items_center()
            .size_full()
            .px(px(metrics::SPACE_S))
            .child(
                self.all_pages_button("focus-pages", palette, cx)
                    .h(px(metrics::ROW_HEIGHT))
                    .px(px(metrics::SPACE_S))
                    .mr(px(metrics::SPACE_S)),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(2.0))
                    .children(views),
            )
            .children(self.focus_state(page, palette, cx))
            .child(
                div()
                    .flex_none()
                    .w(px(1.0))
                    .h(px(20.0))
                    .mx(px(metrics::SPACE_M))
                    .bg(rgb(palette.border)),
            )
            .child(
                muted(hint, palette)
                    .flex_none()
                    .pr(px(metrics::SPACE_XS))
                    .text_size(px(metrics::TEXT_S)),
            )
    }

    /// The state seen, that opens their list, and the way back to the initial
    /// one.
    fn focus_state(
        &self,
        page: &Page,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if self.screen != Screen::Preview || page.prototype.states.len() < 2 {
            return None;
        }
        let state = self.prototype_preview.state();
        let initial = page.prototype.initial;
        let name = prototype_view::state_name(&page.prototype, state);
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .ml(px(metrics::SPACE_S))
                .child(
                    control("focus-state", palette, state != initial)
                        .child(div().max_w(px(120.0)).truncate().child(name))
                        .tooltip(tooltip(strings::panel_name(PanelKind::States), palette))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_piece(PanelKind::States, cx);
                        })),
                )
                .when(state != initial, |this| {
                    this.child(
                        icon_button(
                            "focus-initial",
                            Icon::Reset,
                            strings::back_to_initial(),
                            palette,
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_prototype_state(initial, cx);
                        })),
                    )
                }),
        )
    }

    /// The notes around the piece, with a line from each to what it is about.
    /// `limits` are where the panels end at the left and begin at the right.
    fn notes_view(
        &self,
        page: &Page,
        id: NodeId,
        origin: (f32, f32),
        limits: (f32, f32),
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let host = self.canvas.borrow();
        let place = |(x, y): (f64, f64)| {
            let (x, y) = host.window_point(x, y)?;
            Some((x - origin.0, y - origin.1))
        };
        let Some(bounds) = absolute_bounds(page, id) else {
            return Vec::new();
        };
        let (Some(from), Some(to)) = (
            place((bounds.x, bounds.y)),
            place((bounds.x + bounds.width, bounds.y + bounds.height)),
        ) else {
            return Vec::new();
        };
        let piece = (from, (to.0 - from.0, to.1 - from.1));
        // Looked at from so near, or so far, that they would be on top of it.
        if piece.1.0 > limits.1 - limits.0 - 2.0 * (NOTE.0 + EDGE) {
            return Vec::new();
        }
        let notes: Vec<(Note, (f32, f32))> = notes(page, id, self.screen)
            .into_iter()
            .filter_map(|note| place(note.at).map(|at| (note, at)))
            .collect();
        let points: Vec<(f32, f32)> = notes.iter().map(|(_, at)| *at).collect();
        let parts: Vec<(f64, f64)> = (notes.iter())
            .map(|(note, _)| {
                let part = |at: f64, from: f64, size: f64| (at - from) / size.max(f64::EPSILON);
                (
                    part(note.at.0, bounds.x, bounds.width),
                    part(note.at.1, bounds.y, bounds.height),
                )
            })
            .collect();
        let mut places = arrange(&points, &parts, piece, limits);
        // A panel in the middle of the canvas covers no note, nor half of it.
        let panels = self.floating_areas();
        for place in &mut places {
            let covered = place.is_some_and(|(at, _)| {
                let note = Area::new(at, NOTE).moved(origin);
                panels.iter().any(|panel| panel.near(note, 0.0))
            });
            if covered {
                *place = None;
            }
        }
        let (_, seen) = self.arrival();
        let accent = palette.accent;
        let lines: Vec<((f32, f32), (f32, f32))> = (places.iter().zip(&points))
            .filter_map(|(place, point)| {
                let ((x, y), right) = (*place)?;
                let side = if right { x } else { x + NOTE.0 };
                Some(((side, y + NOTE.1 / 2.0), *point))
            })
            .collect();
        let mut views = vec![
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    let at = |(x, y): (f32, f32)| {
                        designer_ui::point(bounds.origin.x + px(x), bounds.origin.y + px(y))
                    };
                    for (from, to) in lines {
                        let mut path = designer_ui::PathBuilder::stroke(px(1.25));
                        path.move_to(at(from));
                        path.line_to(at(to));
                        if let Ok(path) = path.build() {
                            window.paint_path(path, rgb(accent));
                        }
                        let dot = Bounds::new(
                            at((to.0 - 3.5, to.1 - 3.5)),
                            designer_ui::size(px(7.0), px(7.0)),
                        );
                        window
                            .paint_quad(designer_ui::fill(dot, rgb(accent)).corner_radii(px(3.5)));
                    }
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .into_any_element(),
        ];
        for (index, ((note, _), place)) in notes.into_iter().zip(places).enumerate() {
            let Some(((x, y), _)) = place else {
                continue;
            };
            let goes = note.goes;
            views.push(
                card(palette)
                    .left(px(x))
                    .top(px(y))
                    .w(px(NOTE.0))
                    .h(px(NOTE.1))
                    .opacity(seen)
                    .bg(rgb(palette.raised))
                    .child(
                        div()
                            .id(("focus-note", index))
                            .tab_index(0)
                            .size_full()
                            .flex()
                            .flex_col()
                            .justify_center()
                            .px(px(metrics::SPACE_S + 2.0))
                            .rounded(px(metrics::RADIUS_L))
                            .cursor_pointer()
                            .hover(|style| style.bg(rgb(palette.hover)))
                            .focus(|style| style.bg(rgb(palette.hover)))
                            .child(
                                muted(note.label, palette)
                                    .truncate()
                                    .text_size(px(metrics::TEXT_S)),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(designer_ui::FontWeight::SEMIBOLD)
                                    .child(note.value),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                match goes {
                                    Some(id) => this.go_to(Some(id)),
                                    None => {
                                        let mode = this.screen.mode();
                                        this.open_piece(PanelKind::properties(mode), None, cx);
                                    }
                                }
                                this.redraw(cx);
                            })),
                    )
                    .into_any_element(),
            );
        }
        views
    }

    /// The pieces beside the one looked at.
    fn siblings_view(
        &self,
        page: &Page,
        nodes: &[SharedNode],
        // The room between the panels, and what is left at each side of it.
        (left, room, margin): (f32, f32, f32),
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let pad = metrics::SPACE_S;
        let step = TILE.0 + metrics::SPACE_XS;
        let wanted = nodes.len() as f32 * step - metrics::SPACE_XS + 2.0 * pad + 2.0;
        let own = wanted.min(room - 2.0 * margin);
        if self.focused.in_view.replace(self.focused.node) != self.focused.node
            && let Some(index) = (nodes.iter()).position(|node| Some(node.id) == self.focused.node)
        {
            self.focused.scroll.scroll_to_item(index);
        }
        let tiles = nodes.iter().map(|node| {
            let id = node.id;
            let chosen = self.focused.node == Some(id);
            let (sample, _) = self.node_sample(
                node,
                f64::from(MINI.0 / MINI.1),
                behind(node, page.background),
            );
            let accent = palette.accent;
            div()
                .id(("sibling", id.0))
                .tab_index(0)
                .flex()
                .flex_none()
                .flex_col()
                .items_center()
                .justify_between()
                .w(px(TILE.0))
                .h(px(TILE.1))
                .p(px(4.0))
                .rounded(px(7.0))
                .border_2()
                .border_color(rgb(if chosen { accent } else { palette.panel }))
                .when(chosen, |this| this.bg(rgb(palette.selected_soft)))
                .cursor_pointer()
                .hover(|style| style.border_color(rgb(accent)))
                .focus(|style| style.border_color(rgb(palette.focus_ring)))
                .child(
                    div()
                        .relative()
                        .w(px(MINI.0))
                        .h(px(MINI.1))
                        .rounded(px(4.0))
                        .overflow_hidden()
                        .children(sample.map(thumbnails::view)),
                )
                .child(
                    div()
                        .w_full()
                        .text_center()
                        .truncate()
                        .text_size(px(metrics::TEXT_S))
                        .when(!chosen, |this| this.text_color(rgb(palette.text_muted)))
                        .child(node.name.clone()),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.go_to(Some(id));
                    this.redraw(cx);
                }))
        });
        card(palette)
            .left(px(left + (room - own) / 2.0))
            .w(px(own))
            .child(
                div()
                    .id("siblings")
                    .flex()
                    .gap(px(metrics::SPACE_XS))
                    .p(px(pad))
                    .overflow_x_scroll()
                    .track_scroll(&self.focused.scroll)
                    .children(tiles),
            )
    }

    /// The piece and what it has inside, each with its properties when it is
    /// pressed.
    pub(super) fn focus_properties(
        &self,
        width: f32,
        room: f32,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        // The heading of the panel and the miniature are over the rows.
        let above = 84.0 + 2.0 * metrics::SPACE_M + 2.0;
        let kind = PanelKind::properties(self.screen.mode());
        let panel = div()
            .relative()
            .w_full()
            .capture_any_mouse_down(cx.listener(|this, _, window, cx| {
                this.settle_text(window, cx);
            }));
        let page = self.session.document().page(self.page);
        let node = (page.zip(self.focused.node)).and_then(|(page, id)| {
            let node = find(&page.nodes, id)?;
            Some((page, node))
        });
        let Some((page, node)) = node.filter(|_| !self.many_selected()) else {
            return panel
                .child(self.inspector(Some(room), palette, cx))
                .child(self.properties_area());
        };
        let aspect = f64::from((width - 2.0 * metrics::SPACE_M) / 84.0);
        let (sample, region) = self.node_sample(node, aspect, behind(node, page.background));
        // Where what is selected is in the miniature.
        let mark = self.focused.inner.and_then(|id| {
            let inner = absolute_bounds(page, id)?;
            let outer = absolute_bounds(page, node.id)?;
            let scale = f64::from(width - 2.0 * metrics::SPACE_M) / region.width;
            let x = (inner.x - outer.x + node.bounds.x - region.x) * scale;
            let y = (inner.y - outer.y + node.bounds.y - region.y) * scale;
            Some(
                div()
                    .absolute()
                    .left(px(x as f32 - 2.0))
                    .top(px(y as f32 - 2.0))
                    .w(px((inner.width * scale) as f32 + 4.0))
                    .h(px((inner.height * scale) as f32 + 4.0))
                    .rounded(px(3.0))
                    .border_2()
                    .border_color(rgb(palette.accent)),
            )
        });
        let mut rows = Vec::new();
        let inside = node.children.iter().rev();
        for (depth, one) in std::iter::once(node)
            .map(|node| (0, node))
            .chain(inside.map(|child| (1, child)))
        {
            let id = one.id;
            let open = self.selection == Some(id);
            rows.push(
                div()
                    .id(("focus-row", id.0))
                    .tab_index(0)
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(metrics::SPACE_S))
                    .h(px(34.0))
                    .px(px(metrics::SPACE_M))
                    .border_1()
                    .border_color(transparent_black())
                    .focus(|style| style.border_color(rgb(palette.focus_ring)))
                    .cursor_pointer()
                    .when(open, |this| this.bg(rgb(palette.selected_soft)))
                    .hover(|style| style.bg(rgb(palette.hover)))
                    .child(
                        icon_image(
                            layer_icon(one),
                            if open {
                                palette.accent
                            } else {
                                palette.text_muted
                            },
                        )
                        .flex_none()
                        .size(px(metrics::ICON_SMALL)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .when(open || depth == 0, |this| {
                                this.font_weight(designer_ui::FontWeight::SEMIBOLD)
                            })
                            .child(one.name.clone()),
                    )
                    .when(!open, |this| {
                        this.child(
                            muted(told(one), palette)
                                .flex_none()
                                .max_w(px(110.0))
                                .truncate()
                                .text_size(px(metrics::TEXT_S)),
                        )
                    })
                    .when(open, |this| {
                        use crate::inspector::Field;
                        this.child(self.layer_toggle(one, Field::Visible, true, palette, cx))
                            .when(self.screen != Screen::Preview, |this| {
                                this.child(self.layer_toggle(one, Field::Locked, true, palette, cx))
                            })
                    })
                    .child(
                        icon_image(
                            if open {
                                Icon::ChevronDown
                            } else {
                                Icon::ChevronRight
                            },
                            palette.text_muted,
                        )
                        .flex_none()
                        .size(px(metrics::ICON_SMALL)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let own = this.focused.node == Some(id);
                        this.focused.inner = (!own).then_some(id);
                        this.selection = Some(id);
                        this.redraw(cx);
                    }))
                    .into_any_element(),
            );
            if open {
                rows.extend(self.selected_sections(palette, cx));
            }
        }
        panel
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .max_h(px(room))
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .m(px(metrics::SPACE_M))
                            .h(px(84.0))
                            .rounded(px(metrics::RADIUS_L))
                            .overflow_hidden()
                            .children(sample.map(thumbnails::view))
                            .children(mark),
                    )
                    .child(
                        div()
                            .id("focus-scroll")
                            .min_h_0()
                            .overflow_y_scroll()
                            .child(
                                div()
                                    .relative()
                                    .flex()
                                    .flex_none()
                                    .flex_col()
                                    .children(rows)
                                    .child(self.natural_height(kind, above)),
                            ),
                    ),
            )
            .child(self.properties_area())
    }
}

fn find(nodes: &[SharedNode], id: NodeId) -> Option<&SharedNode> {
    nodes.iter().find_map(|node| {
        if node.id == id {
            Some(node)
        } else {
            find(&node.children, id)
        }
    })
}

/// What goes behind the miniature of a node: the color of the page, unless
/// it is a text that could not be read there.
fn behind(node: &Node, page: Color) -> Color {
    let NodeKind::Text { .. } = node.kind else {
        return page;
    };
    let light = |color: Color| {
        crate::theme::luminance(u32::from_be_bytes([0, color.r, color.g, color.b])) + 0.05
    };
    let Some(ink) = node.fill.map(light) else {
        return page;
    };
    let paper = light(page);
    if ink.max(paper) / ink.min(paper) >= 2.0 {
        page
    } else if ink > 0.4 {
        Color::rgb(30, 31, 36)
    } else {
        Color::rgb(250, 250, 252)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use designer_core::sample_document;

    #[test]
    fn notes_stay_at_their_sides_without_covering_each_other() {
        let piece = ((400.0, 300.0), (300.0, 100.0));
        let points = [
            (405.0, 305.0),
            (420.0, 310.0),
            (430.0, 390.0),
            (450.0, 350.0),
            (690.0, 380.0),
            (560.0, 305.0),
            (680.0, 320.0),
        ];
        let parts = points.map(|(x, y)| {
            let part = |at: f32, from: f32, size: f32| f64::from((at - from) / size);
            (part(x, 400.0, 300.0), part(y, 300.0, 100.0))
        });
        let places = arrange(&points, &parts, piece, (0.0, 1100.0));
        let right = |limit| {
            let places = arrange(&points, &parts, piece, (0.0, limit));
            let mut right = places.iter().flatten().filter(|(_, right)| *right);
            right.next().expect("a note at the right").0.0
        };
        // A panel moves them nearer, but not over the piece.
        assert_eq!(right(860.0), 860.0 - NOTE.0 - EDGE);
        assert!(right(860.0) < right(1100.0) && right(720.0) > 700.0);
        // The same at the left.
        let left = |limit| {
            let places = arrange(&points, &parts, piece, (limit, 1100.0));
            let mut left = places.iter().flatten().filter(|(_, right)| !*right);
            left.next().expect("a note at the left").0.0
        };
        assert_eq!(left(0.0), 400.0 - AWAY - NOTE.0);
        assert_eq!(left(240.0), 240.0 + EDGE);
        assert!(left(380.0) + NOTE.0 < 400.0);
        // Six fit; the one nearest to the middle that finds none goes without.
        assert_eq!(places.iter().flatten().count(), 6);
        for (index, a) in places.iter().enumerate() {
            let Some(((x, y), right)) = a else { continue };
            assert!(if *right {
                *x >= 700.0
            } else {
                x + NOTE.0 <= 400.0
            });
            for ((bx, by), _) in places.iter().skip(index + 1).flatten() {
                assert!(bx != x || (by - y).abs() >= NOTE.1 + NOTE_GAP - 0.01);
            }
        }
    }

    #[test]
    fn a_note_of_the_middle_keeps_its_side_while_the_zoom_moves() {
        for step in 0..200 {
            let size = 60.0 + step as f32 * 1.7;
            let left = 33.3 + step as f32 * 0.37;
            // What is left of the exact middle after the numbers of the zoom.
            let noise = if step % 2 == 0 { 0.01 } else { -0.01 };
            let points = [(left + size / 2.0 + noise, 200.0)];
            let parts = [(0.5 - 1.0e-9 * f64::from(step % 3), 0.5)];
            let piece = ((left, 150.0), (size, 100.0));
            let places = arrange(&points, &parts, piece, (0.0, 1100.0));
            assert!(places[0].is_some_and(|(_, right)| right), "{step}");
        }
    }

    #[test]
    fn a_piece_tells_what_it_has_and_its_children() {
        let document = sample_document();
        let page = &document.pages[0];
        let card = page
            .nodes
            .iter()
            .flat_map(|node| &node.children)
            .find(|node| node.children.len() >= 3)
            .unwrap();
        let notes = notes(page, card.id, Screen::Design);
        assert!(notes.len() > 3 && notes.len() <= 2 * NOTES);
        assert!(notes.iter().any(|note| note.goes.is_none()));
        assert!(notes.iter().any(|note| note.goes.is_some()));
        assert!(super::notes(page, NodeId(987_654), Screen::Design).is_empty());
    }

    #[test]
    fn the_siblings_are_those_with_the_same_holder() {
        let document = sample_document();
        let page = &document.pages[0];
        let holder = page.nodes.iter().find(|n| n.children.len() > 1).unwrap();
        let first = holder.children.iter().find(|n| n.visible).unwrap().id;
        let beside = siblings(page, Some(first));
        assert!(beside.iter().any(|node| node.id == first));
        assert!(
            beside
                .iter()
                .all(|node| holder.children.iter().any(|c| c.id == node.id))
        );
        assert_eq!(
            siblings(page, None).len(),
            page.nodes.iter().filter(|node| node.visible).count()
        );
    }

    #[test]
    fn texts_are_read_in_their_miniatures() {
        let document = designer_core::sample_document();
        let mut waiting: Vec<_> = document.pages[0].nodes.clone();
        let mut text = loop {
            let node = waiting.pop().expect("a text");
            if matches!(node.kind, NodeKind::Text { .. }) {
                break Node::clone(&node);
            }
            waiting.extend(node.children.iter().cloned());
        };
        let (dark, light) = (Color::rgb(30, 31, 36), Color::rgb(250, 250, 252));
        text.fill = Some(Color::rgb(20, 20, 20));
        assert_eq!((behind(&text, dark), behind(&text, light)), (light, light));
        text.fill = Some(Color::rgb(255, 255, 255));
        assert_eq!((behind(&text, dark), behind(&text, light)), (dark, dark));
        text.kind = NodeKind::Ellipse;
        assert_eq!(behind(&text, light), light);
    }
}
