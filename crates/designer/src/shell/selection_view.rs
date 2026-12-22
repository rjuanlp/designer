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

/// A press on a layer row that may go on over other rows.
pub(super) struct RowDrag {
    from: NodeId,
    base: Vec<NodeId>,
    moved: bool,
}

/// Commands of the layer menu.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Command {
    Rename,
    Duplicate,
    Order(Order),
    Visible(bool),
    Locked(bool),
    Fold(bool),
    FoldAll,
    UnfoldAll,
    SelectAll,
    Fit,
    AutoLayout,
    Component,
    Delete,
}

fn additive(modifiers: &gpui::Modifiers) -> bool {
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

    /// Press on the canvas with the move tool. Returns the drag it starts.
    pub(super) fn press_layers(
        &mut self,
        point: (f64, f64),
        modifiers: &gpui::Modifiers,
    ) -> Option<Drag> {
        let page = self.session.document().page(self.page)?;
        let hit = hit_test(page, point.0, point.1)
            .and_then(|id| page.node(id))
            .map(|node| (node.id, node.bounds));
        let selected = self.selected_nodes();
        let add = additive(modifiers);
        let moves = hit
            .filter(|(id, _)| !add && (selected.contains(id) || !layers::is_backdrop(page, *id)));
        let Some((node, original)) = moves else {
            self.selection_box = Some(SelectionBox {
                start: point,
                base: if add { selected } else { Vec::new() },
                pressed: hit.map(|(id, _)| id),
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
        Some(Drag::Move {
            node,
            start: point,
            original,
        })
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
                bounds: node.bounds.translated(dx, dy),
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

    /// Unfold what hides a layer in the tree and scroll to it.
    pub(super) fn reveal_layer(&mut self, id: NodeId) {
        let Some(page) = self.session.document().page(self.page) else {
            return;
        };
        for ancestor in layers::ancestors(&page.nodes, id) {
            self.folded.remove(&ancestor);
        }
        let rows = layers::rows(&page.nodes, &self.folded);
        if let Some(index) = rows.iter().position(|row| row.node.id == id) {
            self.layers_scroll
                .scroll_to_item(index, gpui::ScrollStrategy::Center);
        }
    }

    /// Fold the selected layer, or go to the one that contains it.
    pub(super) fn fold_selected(
        &mut self,
        _: &FoldLayer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
        if let Some(id) = self.selection {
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
        let Some(page) = self.current_page() else {
            return;
        };
        let rows = layers::rows(&page.nodes, &self.folded);
        let mut nodes = base;
        nodes.extend(layers::range(&rows, from, to));
        self.set_selected(nodes);
    }

    fn click_row(&mut self, id: NodeId, event: &gpui::ClickEvent, cx: &mut Context<Self>) {
        if self.row_drag.take().is_some_and(|drag| drag.moved) {
            return;
        }
        let modifiers = event.modifiers();
        match self.selection {
            Some(anchor) if modifiers.shift => self.select_range(Vec::new(), anchor, id),
            _ if modifiers.control => self.toggle_selected(id),
            _ => return self.select_layer(id, cx),
        }
        self.redraw(cx);
    }

    /// The pointer went over a row with the button held.
    fn drag_over_row(&mut self, id: NodeId, cx: &mut Context<Self>) {
        let Some(drag) = &mut self.row_drag else {
            return;
        };
        if !drag.moved && drag.from == id {
            return;
        }
        drag.moved = true;
        let (from, base) = (drag.from, drag.base.clone());
        let before = self.selected_nodes();
        self.select_range(base, from, id);
        if self.selected_nodes() == before {
            return;
        }
        // Bring the next row into view, so the drag can go on past the edge.
        if let Some(page) = self.session.document().page(self.page) {
            let rows = layers::rows(&page.nodes, &self.folded);
            let at = |id| rows.iter().position(|row| row.node.id == id);
            if let (Some(from), Some(to)) = (at(from), at(id)) {
                let (next, strategy) = if to >= from {
                    ((to + 1).min(rows.len() - 1), gpui::ScrollStrategy::Bottom)
                } else {
                    (to.saturating_sub(1), gpui::ScrollStrategy::Top)
                };
                self.layers_scroll.scroll_to_item(next, strategy);
            }
        }
        self.redraw(cx);
    }

    /// The row of a layer with the line that separates it from the next.
    pub(super) fn layer_item(
        &self,
        row: layers::Row,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = row.node.id;
        // List items are sized to their content; the column makes the row
        // span the panel width.
        div()
            .w_full()
            .flex()
            .flex_col()
            .border_b_1()
            .border_color(rgb(palette.border))
            .child(
                self.layer_row(row.depth, row.node, palette, cx)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, _| {
                            this.row_drag = Some(RowDrag {
                                from: id,
                                base: if event.modifiers.control {
                                    this.selected_nodes()
                                } else {
                                    Vec::new()
                                },
                                moved: false,
                            });
                        }),
                    )
                    .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                        if event.dragging() {
                            this.drag_over_row(id, cx);
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            if !this.selected_nodes().contains(&id) {
                                this.select_layer(id, cx);
                            }
                            this.layer_menu = Some(event.position);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .on_click(
                        cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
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
        if node.children.is_empty() {
            return place.into_any_element();
        }
        let id = node.id;
        let folded = self.folded.contains(&id);
        let (icon, label) = if folded {
            (Icon::ChevronRight, strings::UNFOLD_LAYER)
        } else {
            (Icon::ChevronDown, strings::FOLD_LAYER)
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

    fn apply_to_selection(&mut self, operations: &[Operation], cx: &mut Context<Self>) {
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
        let first_new = self.session.document().next_node_id;
        match self.session.apply(&operations) {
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
        event: &MouseDownEvent,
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
        let Some(point) = self.pointer(event.position) else {
            return;
        };
        window.focus(&self.focus);
        let hit = self
            .current_page()
            .and_then(|page| hit_test(page, point.0, point.1));
        match hit {
            Some(id) if !self.selected_nodes().contains(&id) => {
                self.selection = Some(id);
                self.reveal_layer(id);
            }
            None => self.selection = None,
            _ => {}
        }
        self.layer_menu = Some(event.position);
        self.redraw(cx);
    }

    /// The commands for the selection, in groups.
    fn menu_groups(&self) -> Vec<Vec<Command>> {
        let Some(page) = self.current_page() else {
            return Vec::new();
        };
        let Some(node) = self.selection.and_then(|id| page.node(id)) else {
            return vec![vec![Command::SelectAll, Command::Fit]];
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
            edit.push(Command::Duplicate);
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
        if one && !node.children.is_empty() {
            tree.push(Command::Fold(!self.folded.contains(&node.id)));
        }
        if page.nodes.iter().any(|node| !node.children.is_empty()) {
            tree.extend([Command::FoldAll, Command::UnfoldAll]);
        }
        let delete = whole.then_some(Command::Delete).into_iter().collect();
        [edit, order, state, build, tree, delete]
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
            Command::Rename => (Icon::Pencil, strings::RENAME, "F2"),
            Command::Duplicate => (Icon::Duplicate, strings::DUPLICATE, "Ctrl+D"),
            Command::Order(Order::Front) => (Icon::ToFront, strings::TO_FRONT, ""),
            Command::Order(Order::Raise) => (Icon::ArrowUp, strings::RAISE, ""),
            Command::Order(Order::Lower) => (Icon::ArrowDown, strings::LOWER, ""),
            Command::Order(Order::Back) => (Icon::ToBack, strings::TO_BACK, ""),
            Command::Visible(true) => (Icon::Eye, strings::SHOW, ""),
            Command::Visible(false) => (Icon::EyeOff, strings::HIDE, ""),
            Command::Locked(true) => (Icon::Lock, strings::LOCK, ""),
            Command::Locked(false) => (Icon::Unlock, strings::UNLOCK, ""),
            Command::Fold(true) => (Icon::ChevronUp, strings::FOLD_LAYER, ""),
            Command::Fold(false) => (Icon::ChevronDown, strings::UNFOLD_LAYER, ""),
            Command::FoldAll => (Icon::ChevronUp, strings::FOLD_ALL, ""),
            Command::UnfoldAll => (Icon::ChevronDown, strings::UNFOLD_ALL, ""),
            Command::SelectAll => (Icon::Shapes, strings::SELECT_ALL, "Ctrl+A"),
            Command::Fit => (Icon::ZoomFit, strings::ZOOM_FIT, "Ctrl+0"),
            Command::AutoLayout if auto => (
                Icon::AutoLayout,
                strings::MENU_REMOVE_AUTO_LAYOUT,
                "Mayús+A",
            ),
            Command::AutoLayout => (Icon::AutoLayout, strings::MENU_ADD_AUTO_LAYOUT, "Mayús+A"),
            Command::Component => (Icon::Component, strings::MAKE_COMPONENT, "Ctrl+Alt+K"),
            Command::Delete => (Icon::Trash, strings::DELETE, "Supr"),
        }
    }

    fn run_command(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        self.layer_menu = None;
        cx.notify();
        if command != Command::Rename {
            window.focus(&self.focus);
        }
        match command {
            Command::SelectAll => return self.select_all(&SelectAll, window, cx),
            Command::Fit => return self.zoom_fit(&ZoomFit, window, cx),
            Command::Duplicate => return self.duplicate(&DuplicateSelection, window, cx),
            Command::Order(to) => return self.order_selection(to, cx),
            Command::Delete => return self.delete_layers(cx),
            Command::FoldAll => {
                if let Some(page) = self.session.document().page(self.page) {
                    self.folded.extend(layers::parents(&page.nodes));
                }
                return;
            }
            Command::UnfoldAll => return self.folded.clear(),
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
        let groups = self.menu_groups();
        if groups.is_empty() {
            return None;
        }
        let items: usize = groups.iter().map(Vec::len).sum();
        let gap = metrics::SPACE_XS * 2.0 + 1.0;
        let height = items as f32 * metrics::ROW_HEIGHT
            + (groups.len() - 1) as f32 * gap
            + metrics::SPACE_S
            + 2.0;
        let room = window.viewport_size();
        let place = |at: Pixels, size: f32, room: Pixels| {
            let most = f32::from(room) - size - metrics::SPACE_XS;
            px(f32::from(at).min(most).max(metrics::SPACE_XS))
        };
        let mut menu = div()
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
        for (index, group) in groups.into_iter().enumerate() {
            if index > 0 {
                menu = menu.child(
                    div()
                        .flex_none()
                        .h(px(1.0))
                        .my(px(metrics::SPACE_XS))
                        .bg(rgb(palette.border)),
                );
            }
            menu = menu.children(group.into_iter().map(|command| {
                let (icon, label, keys) = self.command_look(command);
                control(label, palette, false)
                    .gap(px(metrics::SPACE_S))
                    .child(icon_image(icon, palette.text))
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .child(muted(keys, palette).text_size(px(metrics::TEXT_S)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.run_command(command, window, cx);
                    }))
            }));
        }
        let close =
            |this: &mut Self, _: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>| {
                this.layer_menu = None;
                cx.stop_propagation();
                cx.notify();
            };
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(close))
                .on_mouse_down(MouseButton::Right, cx.listener(close))
                .child(
                    menu.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation()),
                )
                .into_any_element(),
        )
    }
}
