//! Canvas path interaction wiring.
use super::*;
use crate::path_edit::{Draft, Target};
use designer_core::{PathPoint, Placement};
use designer_render::document::{CanvasOverlay, ViewTransform};

pub(super) struct Editing {
    node: NodeId,
    draft: Draft,
    selected: Option<usize>,
    /// What is moved, how all was, and from where in it the pointer has it.
    drag: Option<(Target, Draft, (f64, f64))>,
    /// Where the layer was: the points are as if it were straight.
    place: Placement,
}
impl Shell {
    /// Leave path edit mode, dropping its status hint if it is still shown.
    fn leave_path_edit(&mut self) {
        if self.path_edit.take().is_some()
            && self
                .status
                .as_ref()
                .is_some_and(|status| status.says(strings::path_hint()))
        {
            self.status = None;
        }
    }
    pub(super) fn discard_paths(&mut self) {
        self.leave_path_edit();
        if !self.pen.anchors.is_empty() {
            self.status = Some(strings::pen_discarded().into());
        }
        self.pen = Draft::default();
        self.preview = None;
    }
    pub(super) fn refresh_path_edit(&mut self) {
        if self.path_edit.take().is_some() {
            self.enter_path();
        }
    }
    fn enter_path(&mut self) {
        if self.selection.is_some_and(|id| self.shape_between_keys(id)) {
            self.status = Some(strings::shape_between_keys().into());
            return;
        }
        let Some(page) = self.staged() else {
            return;
        };
        let Some(node) = self.selection.and_then(|id| page.node(id)) else {
            return;
        };
        if !crate::inspector::editable(&page.nodes, node.id) {
            return;
        }
        let NodeKind::Path { path } = &node.kind else {
            return;
        };
        let path = crate::path_edit::morph_key(&page, node.id, self.animation.time_ms)
            .map_or(path, |(_, k)| &k.path);
        let Some(place) = page.placement(node.id) else {
            return;
        };
        self.path_edit = Some(Editing {
            node: node.id,
            draft: Draft::from_path(path, place.area),
            selected: None,
            drag: None,
            place,
        });
        self.drag = None;
        self.status = Some(strings::path_hint().into());
    }
    fn commit_pen(&mut self, cx: &mut Context<Self>) {
        let ops = self.session.document().page(self.page).and_then(|p| {
            self.pen
                .create_operations(p, self.selection, self.session.document().next_node_id)
        });
        if let Some(ops) = ops {
            match self.session.apply(&ops) {
                Ok(ids) => {
                    self.selection = ids.first().copied();
                    self.pen = Draft::default();
                    self.tool = Tool::Move;
                }
                Err(e) => self.status = Some(Notice::lasting(strings::change_failed(&e))),
            }
        }
        self.redraw(cx);
    }
    pub(super) fn path_enter(&mut self, cx: &mut Context<Self>) {
        if !self.screen.edits() {
            return;
        }
        if self.tool == Tool::Pen {
            self.commit_pen(cx);
        } else if self.tool == Tool::Move {
            self.enter_path();
            self.redraw(cx);
        }
    }
    pub(super) fn path_delete(&mut self, cx: &mut Context<Self>) -> bool {
        if self.tool == Tool::Pen {
            self.pen.backspace();
            self.redraw(cx);
            return true;
        }
        let Some(page) = self.staged() else {
            return self.path_edit.is_some();
        };
        let Some(edit) = self.path_edit.as_mut() else {
            return false;
        };
        if crate::path_edit::has_morph(&page, edit.node) {
            self.status = Some(strings::path_topology().into());
        } else if edit.draft.anchors.len() > 2
            && let Some(i) = edit.selected.take()
        {
            edit.draft.anchors.remove(i);
            let ops =
                edit.draft
                    .edit_operations(&page, edit.node, self.animation.time_ms, edit.place);
            if let Some(ops) = ops.map(|ops| self.kept(ops))
                && let Err(e) = self.session.apply(&ops)
            {
                self.status = Some(Notice::lasting(strings::change_failed(&e)));
            }
        }
        self.redraw(cx);
        true
    }
    pub(super) fn path_down(
        &mut self,
        point: (f64, f64),
        clicks: usize,
        cx: &mut Context<Self>,
    ) -> bool {
        let zoom = self.canvas.borrow().zoom().unwrap_or(1.0);
        let p = PathPoint {
            x: point.0,
            y: point.1,
        };
        if self.tool == Tool::Pen {
            // Closing it waits for the release, as its last line can still be
            // curved.
            self.pen.down(p, zoom);
            self.redraw(cx);
            return true;
        }
        let under = self.staged().and_then(|page| self.hit(&page, point));
        if let Some(edit) = &mut self.path_edit {
            let view = ViewTransform {
                scale: zoom,
                offset_x: 0.0,
                offset_y: 0.0,
            };
            let own = edit.place.turn().undo().apply(point);
            if let Some(target) = edit.draft.hit((own.0 * zoom, own.1 * zoom), view) {
                edit.selected = Some(match target {
                    Target::Anchor(i) | Target::In(i) | Target::Out(i) => i,
                });
                let at = edit.draft.target_point(target);
                let grab = (at.x - own.0, at.y - own.1);
                edit.drag = Some((target, edit.draft.clone(), grab));
                self.redraw(cx);
                return true;
            }
            if under == Some(edit.node) {
                return true;
            }
            self.leave_path_edit();
        }
        if self.tool == Tool::Move && clicks >= 2 {
            // Inside a group, a double click goes in one step at a time.
            let path = self.session.document().page(self.page).and_then(|page| {
                let id = under?;
                let picked = crate::layers::pick(page, id, &self.selected_set(), true);
                let node = page.node(id).filter(|_| picked == id)?;
                matches!(node.kind, NodeKind::Path { .. }).then_some(id)
            });
            if let Some(id) = path {
                self.selection = Some(id);
                self.reveal_layer(id);
                self.enter_path();
                self.redraw(cx);
            }
            return self.path_edit.is_some();
        }
        false
    }
    pub(super) fn path_motion(&mut self, point: (f64, f64), cx: &mut Context<Self>) -> bool {
        let p = PathPoint {
            x: point.0,
            y: point.1,
        };
        if self.tool == Tool::Pen {
            self.pen
                .motion(p, self.canvas.borrow().zoom().unwrap_or(1.0));
            self.redraw(cx);
            return true;
        }
        let dragging = (self.path_edit.as_ref()).is_some_and(|edit| edit.drag.is_some());
        let Some(page) = dragging.then(|| self.staged()).flatten() else {
            return false;
        };
        let Some(edit) = &mut self.path_edit else {
            return false;
        };
        let Some((target, original, grab)) = &edit.drag else {
            return false;
        };
        edit.draft = original.clone();
        let (x, y) = edit.place.turn().undo().apply(point);
        let (x, y) = (x + grab.0, y + grab.1);
        edit.draft.move_target(*target, PathPoint { x, y });
        if crate::path_edit::has_morph(&page, edit.node) {
            edit.draft.clamp(edit.place.area);
        }
        let ops = edit
            .draft
            .edit_operations(&page, edit.node, self.animation.time_ms, edit.place);
        self.preview = ops
            .map(|ops| self.kept(ops))
            .and_then(|ops| self.session.document().transact(&ops).ok())
            .map(|(d, _)| d);
        self.redraw(cx);
        true
    }
    pub(super) fn path_up(&mut self, cx: &mut Context<Self>) -> bool {
        if self.tool == Tool::Pen {
            self.pen.pressed = false;
            if self.pen.closed {
                self.commit_pen(cx);
            }
            self.redraw(cx);
            return true;
        }
        let Some(edit) = &mut self.path_edit else {
            return false;
        };
        let Some((_, original, _)) = edit.drag.take() else {
            return false;
        };
        let (selected, node, place) = (edit.selected, edit.node, edit.place);
        let draft = (edit.draft != original).then(|| edit.draft.clone());
        let time = self.animation.time_ms;
        if let (Some(draft), Some(page)) = (draft, self.staged())
            && let Some(ops) = draft.edit_operations(&page, node, time, place)
            && let Err(e) = self.session.apply(&self.kept(ops))
        {
            self.status = Some(Notice::lasting(strings::change_failed(&e)));
        }
        self.preview = None;
        self.enter_path();
        if let Some(edit) = &mut self.path_edit {
            edit.selected = selected;
        }
        self.redraw(cx);
        true
    }
    pub(super) fn show_path_edit(&self, page: &mut Page) {
        if let Some(edit) = &self.path_edit
            && let Some(shown) = page.placement(edit.node)
            && let bounds = edit.place.turn().undo().carried(shown.area)
            && let Some(path) = edit.draft.path(bounds)
            && let Some(node) = page.node_mut(edit.node)
        {
            node.kind = NodeKind::Path { path };
        }
    }
    pub(super) fn path_overlay(&self, selection: Option<NodeId>) -> CanvasOverlay {
        let mut overlay = CanvasOverlay {
            selection,
            ..CanvasOverlay::default()
        };
        let draft = if self.tool == Tool::Pen {
            Some(&self.pen)
        } else {
            self.path_edit.as_ref().map(|e| &e.draft)
        };
        if let Some(edit) = self.path_edit.as_ref().filter(|_| self.tool != Tool::Pen) {
            overlay.turn = edit.place.turn();
        }
        if let Some(draft) = draft {
            overlay.anchors = draft
                .anchors
                .iter()
                .map(|a| (a.point, a.in_handle, a.out_handle))
                .collect();
            if self.tool == Tool::Pen {
                let mut rubber = draft.clone();
                if let Some(p) = rubber.pointer.filter(|_| !rubber.closed) {
                    overlay.closing = rubber.anchors.len() >= 3
                        && rubber.anchors.first().is_some_and(|a| {
                            (a.point.x - p.x).hypot(a.point.y - p.y)
                                * self.canvas.borrow().zoom().unwrap_or(1.0)
                                <= 8.0
                        });
                    rubber.anchors.push(crate::path_edit::Anchor::corner(p));
                }
                overlay.pen = rubber.bounds().and_then(|b| Some((rubber.path(b)?, b)));
            }
        }
        overlay
    }
    pub(super) fn validate_path_edit(&mut self) {
        if self.path_edit.as_ref().is_some_and(|e| {
            self.selection != Some(e.node)
                || self
                    .session
                    .document()
                    .page(self.page)
                    .and_then(|p| p.node(e.node))
                    .is_none()
                // Between its keys the shape is made up; only a key can change.
                || self.shape_between_keys(e.node)
        }) {
            self.leave_path_edit();
        }
    }
}
