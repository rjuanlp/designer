//! Selections of several layers, the layer tree and the layer menu.

use super::*;
use crate::inspector::Field;
use crate::layers::{self, Order};
use designer_render::document::CanvasOverlay;
use std::collections::HashSet;

/// Width of the layer menu.
const MENU_WIDTH: f32 = 248.0;
/// Side of the control that folds a layer.
const FOLD: f32 = 16.0;

/// The layers selected besides the main one, [`Shell::selection`]. They
/// count only while that one stays selected, so code that selects a single
/// layer does not need to know about them.
#[derive(Default)]
pub(super) struct Others {
    main: Option<NodeId>,
    nodes: Vec<NodeId>,
}

/// A selection box being drawn on the canvas.
pub(super) struct SelectionBox {
    start: (f64, f64),
    /// What was selected before, kept while Shift or Ctrl is held.
    base: Vec<NodeId>,
    /// The layer under the press, which a plain click selects.
    pressed: Option<NodeId>,
    area: Option<Rect>,
}

/// A press on a layer row that may go on over other rows, moving the layer
/// in the tree or selecting a range.
pub(super) struct RowDrag {
    from: NodeId,
    base: Vec<NodeId>,
    moves: bool,
    moved: bool,
    start: Point<Pixels>,
    pointer: Point<Pixels>,
    /// Where the layers would go.
    place: Option<layers::Place>,
    /// The folded layer under the pointer, which opens after a moment.
    waiting: Option<(NodeId, Instant)>,
    last: Instant,
}

/// How long to rest on a folded layer until it opens.
const UNFOLD_AFTER: Duration = Duration::from_millis(600);

/// Whether a press has become a drag.
pub(super) fn far(from: Point<Pixels>, to: Point<Pixels>) -> bool {
    f32::from(to.x - from.x).hypot(f32::from(to.y - from.y)) >= 4.0
}

type Run = dyn Fn(&mut Shell, &mut Window, &mut Context<Shell>);

/// One entry of a menu opened with the right button.
pub(super) struct MenuItem {
    icon: Icon,
    label: SharedString,
    keys: &'static str,
    run: Box<Run>,
}

impl MenuItem {
    pub(super) fn new(
        icon: Icon,
        label: impl Into<SharedString>,
        keys: &'static str,
        run: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
    ) -> Self {
        Self {
            icon,
            label: label.into(),
            keys,
            run: Box::new(run),
        }
    }
}

/// Commands of the layer menu.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Command {
    Rename,
    Copy,
    Cut,
    Paste,
    Duplicate,
    Group,
    Ungroup,
    Order(Order),
    Visible(bool),
    Locked(bool),
    Fold(bool),
    FoldAll,
    UnfoldAll,
    CanvasColor,
    SelectAll,
    Fit,
    AutoLayout,
    Component,
    Export,
    Delete,
}

fn additive(modifiers: &designer_ui::Modifiers) -> bool {
    modifiers.shift || modifiers.control
}

impl Shell {
    /// Every selected layer, the main one first.
    pub(super) fn selected_nodes(&self) -> Vec<NodeId> {
        let Some(main) = self.selection else {
            return Vec::new();
        };
        let mut nodes = vec![main];
        if self.others.main == Some(main) {
            nodes.extend(&self.others.nodes);
        }
        nodes
    }

    /// Whether several layers are selected.
    pub(super) fn many_selected(&self) -> bool {
        self.selection.is_some()
            && self.others.main == self.selection
            && !self.others.nodes.is_empty()
    }

    pub(super) fn selected_set(&self) -> HashSet<NodeId> {
        self.selected_nodes().into_iter().collect()
    }

    /// Select these layers; the first one is the main one.
    pub(super) fn set_selected(&mut self, nodes: Vec<NodeId>) {
        let mut seen = HashSet::new();
        let mut nodes = nodes.into_iter().filter(|id| seen.insert(*id));
        self.selection = nodes.next();
        self.others = Others {
            main: self.selection,
            nodes: nodes.collect(),
        };
    }

    /// Drop the selected layers that no longer exist, as after undo.
    pub(super) fn prune_selection(&mut self) {
        let mut nodes = self.selected_nodes();
        nodes.retain(|id| {
            self.current_page()
                .is_some_and(|page| page.node(*id).is_some())
        });
        self.set_selected(nodes);
    }

    fn toggle_selected(&mut self, id: NodeId) {
        let mut nodes = self.selected_nodes();
        if nodes.contains(&id) {
            nodes.retain(|other| *other != id);
        } else {
            nodes.push(id);
        }
        self.set_selected(nodes);
    }

    /// The layers an edit of `id` reaches: the whole selection when it is
    /// part of it.
    pub(super) fn edited_with(&self, id: NodeId) -> Vec<NodeId> {
        let nodes = self.selected_nodes();
        if nodes.contains(&id) { nodes } else { vec![id] }
    }

    /// Select everything beside the main layer, or on the page.
    pub(super) fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        if self.covered() || self.editing_text() || self.path_edit.is_some() {
            return;
        }
        let Some(page) = self.current_page() else {
            return;
        };
        let siblings = self
            .selection
            .and_then(|id| crate::inspector::parent_of(page, id))
            .map_or(&page.nodes, |parent| &parent.children);
        let nodes = siblings
            .iter()
            .filter(|node| node.visible && !node.locked)
            .map(|node| node.id)
            .collect();
        self.set_selected(nodes);
        self.redraw(cx);
    }

    // The canvas.

    /// Press on the canvas with the move tool; `inside` goes into the group
    /// pressed. Returns the drag it starts.
    pub(super) fn press_layers(
        &mut self,
        point: (f64, f64),
        modifiers: &designer_ui::Modifiers,
        inside: bool,
    ) -> Option<Drag> {
        let page = self.session.document().page(self.page)?;
        let selected = self.selected_nodes();
        let hit = hit_test(page, point.0, point.1)
            .map(|id| {
                let whole = layers::pick(page, id, &self.selected_set(), inside);
                // Ctrl takes the very object pressed, also inside a group,
                // unless it is the group that would leave the selection.
                if modifiers.control && !selected.contains(&whole) {
                    id
                } else {
                    whole
                }
            })
            .filter(|id| page.node(*id).is_some());
        let add = additive(modifiers);
        let moves =
            hit.filter(|id| !add && (selected.contains(id) || !layers::is_backdrop(page, *id)));
        let Some(node) = moves else {
            self.selection_box = Some(SelectionBox {
                start: point,
                base: if add { selected } else { Vec::new() },
                pressed: hit,
                area: None,
            });
            if !add {
                self.selection = None;
            }
            return None;
        };
        if !selected.contains(&node) {
            self.selection = Some(node);
            self.reveal_layer(node);
        }
        Some(Drag::Move { node, start: point })
    }

    /// Follow the pointer with the selection box. Returns whether there is
    /// one.
    pub(super) fn move_selection_box(
        &mut self,
        event: &MouseMoveEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(mut selecting) = self.selection_box.take() else {
            return false;
        };
        let zoom = self.canvas.borrow().zoom().unwrap_or(1.0);
        if let Some(point) = self.pointer(event.position)
            && event.dragging()
            && let Some(page) = self.session.document().page(self.page)
        {
            let (x, y) = selecting.start;
            let far = (point.0 - x).hypot(point.1 - y) * zoom >= 3.0;
            if far || selecting.area.is_some() {
                let area = Rect::new(
                    x.min(point.0),
                    y.min(point.1),
                    (point.0 - x).abs(),
                    (point.1 - y).abs(),
                );
                let mut nodes = selecting.base.clone();
                nodes.extend(layers::in_box(page, area, selecting.start));
                selecting.area = Some(area);
                self.set_selected(nodes);
                self.redraw(cx);
            }
        }
        self.selection_box = Some(selecting);
        true
    }

    /// Finish the selection box; without movement it was a click. Returns
    /// whether there was one.
    pub(super) fn end_selection_box(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(selecting) = self.selection_box.take() else {
            return false;
        };
        if selecting.area.is_none()
            && let Some(id) = selecting.pressed
        {
            self.toggle_selected(id);
        }
        if let Some(id) = self.selection {
            self.reveal_layer(id);
        }
        self.redraw(cx);
        true
    }

    /// Give up the selection box. Returns whether there was one.
    pub(super) fn cancel_selection_box(&mut self) -> bool {
        let Some(selecting) = self.selection_box.take() else {
            return false;
        };
        self.set_selected(selecting.base);
        true
    }

    /// The box and the other selected layers, for the canvas.
    pub(super) fn selection_overlay(&self, overlay: &mut CanvasOverlay) {
        overlay.others = self.selected_nodes().into_iter().skip(1).collect();
        overlay.selection_box = self.selection_box.as_ref().and_then(|s| s.area);
    }

    /// Moving any selected layer moves them all by the same distance.
    pub(super) fn move_operations(&self, dx: f64, dy: f64, node: NodeId) -> Vec<Operation> {
        let Some(page) = self.session.document().page(self.page) else {
            return Vec::new();
        };
        let chosen = self.edited_with(node).into_iter().collect();
        layers::roots(&page.nodes, &chosen)
            .into_iter()
            .map(|node| Operation::SetBounds {
                page: page.id,
                node: node.id,
                bounds: crate::transform::moved(page, node, dx, dy),
            })
            .collect()
    }

    // The tree.

    fn fold(&mut self, id: NodeId, folded: bool) {
        if folded {
            self.folded.insert(id);
        } else {
            self.folded.remove(&id);
        }
    }

    /// Leave only the outermost layers in the tree, or show every one.
    fn fold_all(&mut self, folded: bool) {
        if !folded {
            self.folded.clear();
        } else if let Some(page) = self.session.document().page(self.page) {
            self.folded.extend(layers::parents(&page.nodes));
            self.layers_scroll
                .scroll_to_item(0, designer_ui::ScrollStrategy::Top);
        }
    }

    /// Fold the whole tree, or unfold it when it already is.
    pub(super) fn toggle_fold_all(&mut self, cx: &mut Context<Self>) {
        let open = self
            .current_page()
            .is_some_and(|page| layers::any_open(&page.nodes, &self.folded));
        self.fold_all(open);
        cx.notify();
    }

    /// Unfold what hides a layer in the tree and scroll to it.
    pub(super) fn reveal_layer(&mut self, id: NodeId) {
        let Some(page) = self.session.document().page(self.page) else {
            return;
        };
        // What is found has no folds; those of the tree wait for it.
        if !self.layer_search.filter.is_on() {
            for ancestor in layers::ancestors(&page.nodes, id) {
                self.folded.remove(&ancestor);
            }
        }
        let rows = layers::listed(&page.nodes, &self.folded, &self.layer_search.filter);
        if let Some(index) = rows.iter().position(|row| row.node.id == id) {
            self.rows_scroll()
                .scroll_to_item(index, designer_ui::ScrollStrategy::Center);
        }
    }

    /// Fold the selected layer, or go to the one that contains it.
    pub(super) fn fold_selected(
        &mut self,
        _: &FoldLayer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.layer_search.filter.is_on() {
            return;
        }
        let Some((id, open, parent)) = self.selection.and_then(|id| {
            let page = self.current_page()?;
            let open = !page.node(id)?.children.is_empty() && !self.folded.contains(&id);
            let parent = crate::inspector::parent_of(page, id).map(|parent| parent.id);
            Some((id, open, parent))
        }) else {
            return;
        };
        if open {
            self.fold(id, true);
        } else if let Some(parent) = parent {
            self.select_layer(parent, cx);
            self.reveal_layer(parent);
            window.focus(&self.item_handle(FocusItem::Layer(parent), cx));
        }
        cx.notify();
    }

    pub(super) fn unfold_selected(
        &mut self,
        _: &UnfoldLayer,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = self.selection.filter(|_| !self.layer_search.filter.is_on()) {
            self.fold(id, false);
            cx.notify();
        }
    }

    /// Fold or unfold one layer, as from a screen reader.
    pub(super) fn set_folded(&mut self, id: NodeId, folded: bool, cx: &mut Context<Self>) {
        self.fold(id, folded);
        cx.notify();
    }

    fn select_range(&mut self, base: Vec<NodeId>, from: NodeId, to: NodeId) {
        let rows = self.layer_rows();
        let mut nodes = base;
        nodes.extend(layers::range(&rows, from, to));
        self.set_selected(nodes);
    }

    fn click_row(&mut self, id: NodeId, event: &designer_ui::ClickEvent, cx: &mut Context<Self>) {
        if self.row_drag.as_ref().is_some_and(|drag| drag.moved) {
            return self.end_row_drag(cx);
        }
        self.row_drag = None;
        let modifiers = event.modifiers();
        match self.selection {
            Some(anchor) if modifiers.shift => self.select_range(Vec::new(), anchor, id),
            _ if modifiers.control => self.toggle_selected(id),
            _ => return self.select_layer(id, cx),
        }
        self.redraw(cx);
    }

    /// Press on a row, on the name of its layer or beside it.
    pub(super) fn press_row(&mut self, id: NodeId, name: bool, event: &MouseDownEvent) {
        // The press on the name reaches the row afterwards.
        if self
            .row_drag
            .as_ref()
            .is_some_and(|drag| drag.from == id && drag.start == event.position && !name)
        {
            return;
        }
        let add = additive(&event.modifiers);
        let selected = self.selected_nodes();
        self.row_drag = Some(RowDrag {
            from: id,
            moves: !add
                && self.screen.edits()
                && !self.layer_search.filter.is_on()
                && (name || selected.contains(&id)),
            base: if event.modifiers.control {
                selected
            } else {
                Vec::new()
            },
            moved: false,
            start: event.position,
            pointer: event.position,
            place: None,
            waiting: None,
            last: Instant::now(),
        });
    }

    pub(super) fn row_drag_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(drag) = &mut self.row_drag else {
            return;
        };
        if !event.dragging() {
            // Released outside the window.
            self.row_drag = None;
            return cx.notify();
        }
        drag.pointer = event.position;
        if !drag.moved && far(drag.start, drag.pointer) {
            drag.moved = true;
            let (from, moves) = (drag.from, drag.moves);
            if moves && !self.selected_nodes().contains(&from) {
                self.select_layer(from, cx);
            }
        }
        cx.notify();
    }

    /// The row at a height of the window, and how far into it.
    fn row_at(&self, y: Pixels, count: usize) -> Option<(usize, f32)> {
        let state = self.rows_scroll().0.borrow();
        let height = f32::from(state.last_item_size?.contents.height) / count.max(1) as f32;
        if count == 0 || height <= 0.0 {
            return None;
        }
        let list = &state.base_handle;
        let at = f32::from(y - list.bounds().top() - list.offset().y) / height;
        let index = (at.max(0.0) as usize).min(count - 1);
        Some((index, (at - index as f32).clamp(0.0, 1.0)))
    }

    /// Scroll near the edges and find the place under the pointer, once per
    /// frame.
    pub(super) fn follow_row_drag(&mut self, window: &mut Window) {
        let Some(mut drag) = self.row_drag.take() else {
            return;
        };
        if drag.moved {
            self.follow_rows(&mut drag, window);
        }
        self.row_drag = Some(drag);
    }

    fn follow_rows(&mut self, drag: &mut RowDrag, window: &mut Window) {
        let list = self.rows_scroll().0.borrow().base_handle.clone();
        let bounds = list.bounds();
        let inside = (bounds.left()..bounds.right()).contains(&drag.pointer.x);
        let by = edge_scroll(drag.pointer.y, bounds, drag.last.elapsed());
        drag.last = Instant::now();
        if (inside || !drag.moves) && by != 0.0 && scroll_by(&list, by) {
            window.request_animation_frame();
        }
        drag.place = None;
        let Some(page) = self.session.document().page(self.page) else {
            return;
        };
        let rows = layers::listed(&page.nodes, &self.folded, &self.layer_search.filter);
        // Past the edges, the last row in view is the one that counts.
        let y = drag
            .pointer
            .y
            .clamp(bounds.top(), (bounds.bottom() - px(1.0)).max(bounds.top()));
        let Some((index, part)) = self.row_at(y, rows.len()) else {
            return;
        };
        let over = rows[index].node.id;
        if !drag.moves {
            let before = self.selected_nodes();
            self.select_range(drag.base.clone(), drag.from, over);
            if self.selected_nodes() != before {
                self.touch();
            }
            return;
        }
        if !inside {
            return;
        }
        let x = f32::from(drag.pointer.x - bounds.left()) - metrics::SPACE_S - ROW_START - FOLD;
        let depth = (x / metrics::INDENT).round().max(0.0) as usize;
        let place = layers::place(page, &rows, &self.selected_set(), index, part, depth);
        let folded = place.filter(|place| {
            place.mark == layers::Mark::Inside
                && self.folded.contains(&over)
                && !rows[index].node.children.is_empty()
        });
        drag.place = place;
        match (folded, drag.waiting) {
            (None, _) => drag.waiting = None,
            (Some(_), Some((id, since))) if id == over => {
                if since.elapsed() >= UNFOLD_AFTER {
                    drag.waiting = None;
                    self.folded.remove(&over);
                }
                window.request_animation_frame();
            }
            _ => {
                drag.waiting = Some((over, Instant::now()));
                window.request_animation_frame();
            }
        }
    }

    /// Drop what is being dragged in the tree.
    pub(super) fn end_row_drag(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.row_drag.take() else {
            return;
        };
        cx.notify();
        let Some(place) = drag.place.filter(|_| drag.moved && drag.moves) else {
            return;
        };
        let operations = self
            .session
            .document()
            .page(self.page)
            .map(|page| layers::put(page, &self.selected_set(), &place))
            .unwrap_or_default();
        self.apply_to_selection(&operations, cx);
        if let Some(parent) = place.parent {
            self.folded.remove(&parent);
        }
        self.reveal_layer(drag.from);
    }

    /// Give up a drag in the tree or in the pages. Returns whether there was
    /// one.
    pub(super) fn cancel_list_drag(&mut self) -> bool {
        let rows = self.row_drag.take().is_some_and(|drag| drag.moved);
        let pages = self.page_drag.take().is_some();
        rows || pages
    }

    /// What is being dragged in the tree, beside the pointer.
    pub(super) fn dragged_label(&self, palette: &Palette) -> Option<Div> {
        let drag = self
            .row_drag
            .as_ref()
            .filter(|drag| drag.moved && drag.moves)?;
        let count = self.selected_nodes().len();
        let node = self.current_page()?.node(drag.from)?;
        let icon = layer_icon(node);
        let ink = node.mark.map_or(palette.text_muted, marks::ink);
        let label = if count > 1 {
            strings::layers_moving(count)
        } else {
            node.name.clone()
        };
        Some(
            div()
                .absolute()
                .left(drag.pointer.x + px(metrics::SPACE_M))
                .top(drag.pointer.y + px(metrics::SPACE_S))
                .max_w(px(MENU_WIDTH))
                .px(px(metrics::SPACE_S))
                .py(px(metrics::SPACE_XS))
                .rounded(px(metrics::RADIUS))
                .border_1()
                .border_color(rgb(palette.accent))
                .bg(rgb(palette.raised))
                .font_weight(designer_ui::FontWeight::SEMIBOLD)
                .shadow(vec![raised_shadow(palette, 0.5)])
                .flex()
                .items_center()
                .gap(px(metrics::SPACE_S))
                .child(icon_image(icon, ink))
                .child(div().min_w_0().truncate().child(label)),
        )
    }

    /// The row of a layer, with the line that separates it from the next and
    /// the mark of what would be dropped there.
    pub(super) fn layer_item(
        &self,
        index: usize,
        row: layers::Row,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = row.node.id;
        let place = self
            .row_drag
            .as_ref()
            .and_then(|drag| drag.place)
            .filter(|place| place.row == index);
        let mark = place.map(|place| match place.mark {
            layers::Mark::Inside => div()
                .absolute()
                .inset_0()
                .rounded(px(metrics::RADIUS))
                .border_2()
                .border_color(rgb(palette.accent)),
            layers::Mark::Line { after, depth } => drop_line(
                ROW_START + FOLD + metrics::INDENT * depth as f32,
                after,
                palette,
            ),
        });
        // List items are sized to their content; the column makes the row
        // span the panel width.
        div().w_full().flex().flex_col().child(
            self.layer_row(row.depth, row.node, palette, cx)
                .children(mark)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, _| {
                        this.press_row(id, false, event);
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        if !this.selected_nodes().contains(&id) {
                            this.select_layer(id, cx);
                        }
                        this.layer_menu = Some(event.position);
                        window.focus(&this.menu_focus);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .on_click(
                    cx.listener(move |this, event: &designer_ui::ClickEvent, window, cx| {
                        this.click_row(id, event, cx);
                        if event.click_count() == 2 && !this.many_selected() {
                            this.rename_layer(window, cx);
                        }
                    }),
                ),
        )
    }

    /// The control that shows or hides what a layer holds; an empty space of
    /// the same width when it holds nothing.
    pub(super) fn fold_toggle(
        &self,
        node: &Node,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let place = div().flex_none().size(px(FOLD));
        if node.children.is_empty() || self.layer_search.filter.is_on() {
            return place.into_any_element();
        }
        let id = node.id;
        let folded = self.folded.contains(&id);
        let (icon, label) = if folded {
            (Icon::ChevronRight, strings::unfold_layer())
        } else {
            (Icon::ChevronDown, strings::fold_layer())
        };
        let hover = palette.hover;
        place
            .id(("layer-fold", id.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(metrics::SPACE_XS))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(hover)))
            .tooltip(tooltip(label, palette))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.set_folded(id, !folded, cx);
            }))
            .child(icon_image(icon, palette.text_muted).size(px(metrics::ICON_SMALL)))
            .into_any_element()
    }

    // Commands.

    pub(super) fn order_selection(&mut self, to: Order, cx: &mut Context<Self>) {
        let operations = self
            .current_page()
            .map(|page| layers::order(page, &self.selected_set(), to))
            .unwrap_or_default();
        self.apply_to_selection(&operations, cx);
    }

    /// Whether [`Self::order_selection`] would change anything.
    pub(super) fn can_order(&self, to: Order) -> bool {
        self.selection.is_some()
            && self
                .current_page()
                .is_some_and(|page| !layers::order(page, &self.selected_set(), to).is_empty())
    }

    pub(super) fn apply_to_selection(&mut self, operations: &[Operation], cx: &mut Context<Self>) {
        if operations.is_empty() {
            return;
        }
        self.status = self
            .session
            .apply(operations)
            .err()
            .map(|error| strings::change_failed(&error).into());
        self.settle(cx);
    }

    pub(super) fn duplicate(
        &mut self,
        _: &DuplicateSelection,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.covered() || self.editing_text() || self.path_edit.is_some() {
            return;
        }
        let operations = self
            .current_page()
            .map(|page| layers::copies(page, &self.selected_set()))
            .unwrap_or_default();
        if operations.is_empty() {
            return;
        }
        self.add_layers(&operations, cx);
    }

    /// Apply operations that add layers, and select those.
    pub(super) fn add_layers(&mut self, operations: &[Operation], cx: &mut Context<Self>) {
        let first_new = self.session.document().next_node_id;
        match self.session.apply(operations) {
            Ok(affected) => {
                self.status = None;
                self.set_selected(
                    affected
                        .into_iter()
                        .filter(|id| id.0 >= first_new)
                        .collect(),
                );
                self.settle(cx);
                if let Some(id) = self.selection {
                    self.reveal_layer(id);
                }
            }
            Err(error) => {
                self.status = Some(strings::change_failed(&error).into());
                cx.notify();
            }
        }
    }

    /// Whether some selected layer can go in a group.
    pub(super) fn can_group(&self) -> bool {
        self.screen.edits()
            && self
                .current_page()
                .is_some_and(|page| layers::group(page, &self.selected_set()).is_some())
    }

    /// Whether the selected layers are groups.
    pub(super) fn can_ungroup(&self) -> bool {
        self.screen.edits() && !self.groups().is_empty()
    }

    /// The selected groups, when nothing else is selected.
    fn groups(&self) -> Vec<NodeId> {
        let Some(page) = self.current_page() else {
            return Vec::new();
        };
        let nodes = layers::roots(&page.nodes, &self.selected_set());
        let groups = nodes
            .iter()
            .all(|node| matches!(node.kind, NodeKind::Group) && !node.children.is_empty());
        if groups {
            nodes.iter().map(|node| node.id).collect()
        } else {
            Vec::new()
        }
    }

    /// Put the selected layers in a new group and select it.
    pub(super) fn group_layers(&mut self, cx: &mut Context<Self>) {
        let Some(operation) = self
            .current_page()
            .and_then(|page| layers::group(page, &self.selected_set()))
        else {
            return;
        };
        let new = NodeId(self.session.document().next_node_id);
        self.apply_to_selection(&[operation], cx);
        if self.current_page().is_some_and(|p| p.node(new).is_some()) {
            // Its content is known already; one row stands for it.
            self.folded.insert(new);
            self.set_selected(vec![new]);
            self.reveal_layer(new);
            self.redraw(cx);
        }
    }

    /// Take out what the selected groups hold and select it.
    pub(super) fn ungroup_layers(&mut self, cx: &mut Context<Self>) {
        let groups = self.groups();
        let Some(page) = self.current_page() else {
            return;
        };
        let inside: Vec<NodeId> = groups
            .iter()
            .filter_map(|id| page.node(*id))
            .flat_map(|node| node.children.iter().map(|child| child.id))
            .collect();
        let page = page.id;
        let operations: Vec<Operation> = groups
            .into_iter()
            .map(|node| Operation::UngroupNode { page, node })
            .collect();
        self.apply_to_selection(&operations, cx);
        if self.selection.is_none() && !inside.is_empty() {
            self.set_selected(inside);
            self.redraw(cx);
        }
    }

    /// Whether the keyboard acts on the selected layers.
    pub(super) fn commands_reach(&self) -> bool {
        !self.covered() && !self.editing_text() && self.path_edit.is_none()
    }

    pub(super) fn group_action(
        &mut self,
        _: &GroupSelection,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.commands_reach() && self.can_group() {
            self.group_layers(cx);
        }
    }

    pub(super) fn ungroup_action(
        &mut self,
        _: &UngroupSelection,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.commands_reach() && self.can_ungroup() {
            self.ungroup_layers(cx);
        }
    }

    pub(super) fn delete_layers(&mut self, cx: &mut Context<Self>) {
        let page = self.page;
        let operations: Vec<Operation> = self
            .current_page()
            .map(|p| layers::roots(&p.nodes, &self.selected_set()))
            .unwrap_or_default()
            .into_iter()
            .map(|node| Operation::DeleteNode {
                page,
                node: node.id,
            })
            .collect();
        self.apply_to_selection(&operations, cx);
    }

    /// Type a new name for the selected layer.
    fn rename_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.many_selected() {
            return;
        }
        if let Some((_, view)) = self.fields.iter().find(|(field, _)| *field == Field::Name) {
            window.focus(&view.read(cx).focus);
            view.clone().update(cx, |view, cx| view.select_all(cx));
            cx.notify();
        }
    }

    pub(super) fn rename_action(
        &mut self,
        _: &RenameLayer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.covered() && !self.editing_text() {
            self.rename_layer(window, cx);
        }
    }

    // The menu.

    /// Right button on the canvas.
    pub(super) fn canvas_menu(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.screen.edits()
            || self.editing_text()
            || self.path_edit.is_some()
            || self.tool != Tool::Move
            || self.drag.is_some()
            || self.selection_box.is_some()
        {
            return;
        }
        let Some(point) = self.pointer(at) else {
            return;
        };
        window.focus(&self.focus);
        let hit = self.current_page().and_then(|page| {
            let id = hit_test(page, point.0, point.1)?;
            Some(layers::pick(page, id, &self.selected_set(), false))
        });
        match hit {
            Some(id) if !self.selected_nodes().contains(&id) => {
                self.selection = Some(id);
                self.reveal_layer(id);
            }
            None => self.selection = None,
            _ => {}
        }
        self.layer_menu = Some(at);
        self.redraw(cx);
    }

    /// The commands for the selection, in groups.
    fn menu_groups(&self) -> Vec<Vec<Command>> {
        let Some(page) = self.current_page() else {
            return Vec::new();
        };
        let Some(node) = self.selection.and_then(|id| page.node(id)) else {
            return vec![
                vec![Command::Paste],
                vec![Command::SelectAll, Command::Fit],
                vec![Command::CanvasColor],
                vec![Command::Export],
            ];
        };
        let one = !self.many_selected();
        let whole = !layers::roots(&page.nodes, &self.selected_set()).is_empty();
        let frame = matches!(node.kind, NodeKind::Frame { .. });
        let own = !node.locked && !crate::inspector::is_copy(node);
        let mut edit = Vec::new();
        if one && own {
            edit.push(Command::Rename);
        }
        if whole {
            edit.extend([Command::Copy, Command::Cut]);
        }
        edit.push(Command::Paste);
        if whole {
            edit.push(Command::Duplicate);
        }
        let mut group = Vec::new();
        if self.can_group() {
            group.push(Command::Group);
        }
        if self.can_ungroup() {
            group.push(Command::Ungroup);
        }
        let order = [Order::Front, Order::Raise, Order::Lower, Order::Back]
            .into_iter()
            .filter(|to| self.can_order(*to))
            .map(Command::Order)
            .collect();
        let mut state = Vec::new();
        if !node.locked {
            state.push(Command::Visible(!node.visible));
        }
        state.push(Command::Locked(!node.locked));
        let mut build = Vec::new();
        if one && frame && own {
            build.push(Command::AutoLayout);
            if node.component.is_none() {
                build.push(Command::Component);
            }
        }
        let mut tree = Vec::new();
        let whole_tree = !self.layer_search.filter.is_on();
        if one && whole_tree && !node.children.is_empty() {
            tree.push(Command::Fold(!self.folded.contains(&node.id)));
        }
        if whole_tree && layers::nested(&page.nodes) {
            tree.extend([Command::FoldAll, Command::UnfoldAll]);
        }
        let export = vec![Command::Export];
        let delete = whole.then_some(Command::Delete).into_iter().collect();
        [edit, group, order, state, build, tree, export, delete]
            .into_iter()
            .filter(|group: &Vec<Command>| !group.is_empty())
            .collect()
    }

    fn command_look(&self, command: Command) -> (Icon, &'static str, &'static str) {
        let auto = self
            .selection
            .and_then(|id| self.current_page()?.node(id))
            .is_some_and(|node| node.layout.auto.is_some());
        match command {
            Command::Rename => (Icon::Pencil, strings::rename(), "F2"),
            Command::Copy => (Icon::Copy, strings::copy(), "Ctrl+C"),
            Command::Cut => (Icon::Cut, strings::cut(), "Ctrl+X"),
            Command::Paste => (Icon::Paste, strings::paste(), "Ctrl+V"),
            Command::Duplicate => (Icon::Duplicate, strings::duplicate(), "Ctrl+D"),
            Command::Group => (Icon::Group, strings::group(), "Ctrl+G"),
            Command::Ungroup => (Icon::Ungroup, strings::ungroup(), "Ctrl+Mayús+G"),
            Command::Order(Order::Front) => (Icon::ToFront, strings::to_front(), ""),
            Command::Order(Order::Raise) => (Icon::ArrowUp, strings::raise(), ""),
            Command::Order(Order::Lower) => (Icon::ArrowDown, strings::lower(), ""),
            Command::Order(Order::Back) => (Icon::ToBack, strings::to_back(), ""),
            Command::Visible(true) => (Icon::Eye, strings::show(), ""),
            Command::Visible(false) => (Icon::EyeOff, strings::hide(), ""),
            Command::Locked(true) => (Icon::Lock, strings::lock(), ""),
            Command::Locked(false) => (Icon::Unlock, strings::unlock(), ""),
            Command::Fold(true) => (Icon::ChevronUp, strings::fold_layer(), ""),
            Command::Fold(false) => (Icon::ChevronDown, strings::unfold_layer(), ""),
            Command::FoldAll => (Icon::FoldAll, strings::fold_all(), ""),
            Command::UnfoldAll => (Icon::UnfoldAll, strings::unfold_all(), ""),
            Command::CanvasColor => (Icon::FillAdd, strings::canvas_color(), ""),
            Command::SelectAll => (Icon::Shapes, strings::select_all(), "Ctrl+A"),
            Command::Fit => (Icon::ZoomFit, strings::zoom_fit(), "Ctrl+0"),
            Command::AutoLayout if auto => (
                Icon::AutoLayout,
                strings::menu_remove_auto_layout(),
                "Mayús+A",
            ),
            Command::AutoLayout => (Icon::AutoLayout, strings::menu_add_auto_layout(), "Mayús+A"),
            Command::Component => (Icon::Component, strings::make_component(), "Ctrl+Alt+K"),
            Command::Export => (Icon::Export, strings::export(), strings::export_keys()),
            Command::Delete => (Icon::Trash, strings::delete(), "Supr"),
        }
    }

    fn run_command(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        if command != Command::Rename {
            window.focus(&self.focus);
        }
        match command {
            Command::CanvasColor => return self.edit_canvas_color(window, cx),
            Command::SelectAll => return self.select_all(&SelectAll, window, cx),
            Command::Fit => return self.zoom_fit(&ZoomFit, window, cx),
            Command::Copy => {
                self.copy_layers(cx);
                return;
            }
            Command::Cut => return self.cut_layers(cx),
            Command::Paste => return self.paste_layers(cx),
            Command::Duplicate => return self.duplicate(&DuplicateSelection, window, cx),
            Command::Group => return self.group_layers(cx),
            Command::Ungroup => return self.ungroup_layers(cx),
            Command::Order(to) => return self.order_selection(to, cx),
            Command::Export => return self.show_export(&Export, window, cx),
            Command::Delete => return self.delete_layers(cx),
            Command::FoldAll => return self.fold_all(true),
            Command::UnfoldAll => return self.fold_all(false),
            _ => {}
        }
        let Some(id) = self.selection else {
            return;
        };
        match command {
            Command::Rename => self.rename_layer(window, cx),
            Command::Visible(on) => {
                self.commit_field(id, Field::Visible, &on.to_string(), false, cx);
            }
            Command::Locked(on) => {
                self.commit_field(id, Field::Locked, &on.to_string(), false, cx);
            }
            Command::Fold(folded) => self.fold(id, folded),
            Command::AutoLayout => self.toggle_auto_layout(id, cx),
            Command::Component => self.create_component(id, cx),
            _ => {}
        }
    }

    pub(super) fn layer_menu_view(
        &self,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let at = self.layer_menu?;
        let groups = self
            .menu_groups()
            .into_iter()
            .map(|group| {
                let item = |command| {
                    let (icon, label, keys) = self.command_look(command);
                    MenuItem::new(icon, label, strings::keys(keys), move |this, window, cx| {
                        this.run_command(command, window, cx);
                    })
                };
                group.into_iter().map(item).collect()
            })
            .collect();
        let marks = self.marks_card(palette, cx);
        Some(self.popup_menu_with(marks, at, groups, window, palette, cx))
    }

    /// A menu at a point of the window.
    pub(super) fn popup_menu(
        &self,
        at: Point<Pixels>,
        groups: Vec<Vec<MenuItem>>,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.popup_menu_with(None, at, groups, window, palette, cx)
    }

    /// The same, with something else over the commands and its height.
    fn popup_menu_with(
        &self,
        top: Option<(Div, f32)>,
        at: Point<Pixels>,
        mut groups: Vec<Vec<MenuItem>>,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        groups.retain(|group| !group.is_empty());
        let items: usize = groups.iter().map(Vec::len).sum();
        let gap = metrics::SPACE_XS * 2.0 + 1.0;
        let height = items as f32 * metrics::ROW_HEIGHT
            + groups.len().saturating_sub(1) as f32 * gap
            + metrics::SPACE_S
            + 2.0
            + top.as_ref().map_or(0.0, |(_, height)| height + gap);
        let room = window.viewport_size();
        let place = |at: Pixels, size: f32, room: Pixels| {
            let most = f32::from(room) - size - metrics::SPACE_XS;
            px(f32::from(at).min(most).max(metrics::SPACE_XS))
        };
        let mut menu = div()
            // Its commands can have the names of buttons that are behind.
            .id("popup-menu")
            .absolute()
            .left(place(at.x, MENU_WIDTH, room.width))
            .top(place(at.y, height, room.height))
            .w(px(MENU_WIDTH))
            .occlude()
            .flex()
            .flex_col()
            .p(px(metrics::SPACE_XS))
            .rounded(px(metrics::RADIUS_L))
            .border_1()
            .border_color(rgb(palette.border))
            .bg(rgb(palette.raised))
            .shadow(vec![raised_shadow(palette, 1.5)]);
        let over = top.is_some();
        menu = menu.children(top.map(|(card, _)| card));
        for (index, group) in groups.into_iter().enumerate() {
            if index > 0 || over {
                menu = menu.child(
                    div()
                        .flex_none()
                        .h(px(1.0))
                        .my(px(metrics::SPACE_XS))
                        .bg(rgb(palette.border)),
                );
            }
            menu = menu.children(group.into_iter().map(|item| {
                let run = item.run;
                control(item.label.clone(), palette, false)
                    .gap(px(metrics::SPACE_S))
                    .child(icon_image(item.icon, palette.text))
                    .child(div().flex_1().min_w_0().truncate().child(item.label))
                    .child(muted(item.keys, palette).text_size(px(metrics::TEXT_S)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.layer_menu = None;
                        this.page_menu = None;
                        this.projects.menu = None;
                        this.pieces.tab_menu = None;
                        this.shelf.menu = None;
                        cx.notify();
                        run(this, window, cx);
                    }))
            }));
        }
        let close =
            |this: &mut Self, _: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>| {
                if this.layer_menu.is_some() && this.menu_focus.contains_focused(window, cx) {
                    this.focus_selected_row(window, cx);
                }
                this.layer_menu = None;
                this.page_menu = None;
                this.projects.menu = None;
                this.shelf.menu = None;
                if let Some((kind, _)) = this.pieces.tab_menu.take()
                    && this.menu_focus.contains_focused(window, cx)
                {
                    this.focus_tab(kind, window, cx);
                }
                cx.stop_propagation();
                cx.notify();
            };
        div()
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(close))
            .on_mouse_down(MouseButton::Right, cx.listener(close))
            .child(
                menu.track_focus(&self.menu_focus)
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                        let step = match event.keystroke.key.as_str() {
                            "down" | "right" => Window::focus_next,
                            "up" | "left" => Window::focus_prev,
                            _ => return,
                        };
                        cx.stop_propagation();
                        this.step_inside(&this.menu_focus, step, window, cx);
                    }))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation()),
            )
            .into_any_element()
    }
}
