//! Resizing the selection by its handles, and the lines and distances shown
//! while layers are dragged.

use super::*;
use crate::transform::{self, Guide, Handle, Magnets};
use designer_render::document::CanvasOverlay;

/// How close something has to be to line up with it, in logical pixels.
const PULL: f64 = 6.0;

/// The part of a drag of layers that does not change while it goes on.
#[derive(Default)]
pub(super) struct Dragged {
    /// The layers when the drag started.
    area: Option<Rect>,
    magnets: Magnets,
    pub(super) modifiers: designer_ui::Modifiers,
    guides: Vec<Guide>,
}

impl Shell {
    /// The rectangle with handles, when the selection can be resized.
    fn handles(&self) -> Option<Rect> {
        let ready = self.screen.edits()
            && self.tool == Tool::Move
            && !self.editing_text()
            && self.path_edit.is_none()
            && !self.animation.preview
            && self.selection_box.is_none()
            && self.selection.is_some();
        if !ready {
            return None;
        }
        transform::area(self.current_page()?, &self.selected_set())
    }

    /// The handle at a position of the window.
    fn handle_under(&self, position: Point<Pixels>) -> Option<Handle> {
        let area = self.handles()?;
        let canvas = self.canvas.borrow();
        let (left, top) = canvas.window_point(area.x, area.y)?;
        let zoom = canvas.zoom()?;
        let shown = Rect::new(
            f64::from(left),
            f64::from(top),
            area.width * zoom,
            area.height * zoom,
        );
        let (x, y) = (f32::from(position.x), f32::from(position.y));
        transform::handle_at(shown, f64::from(x), f64::from(y))
    }

    /// Start resizing if the press is on a handle.
    pub(super) fn press_handle(&mut self, event: &MouseDownEvent) -> Option<Drag> {
        if event.click_count > 1 || event.modifiers.shift || event.modifiers.control {
            return None;
        }
        let handle = self.handle_under(event.position)?;
        Some(Drag::Resize {
            handle,
            start: self.pointer(event.position)?,
        })
    }

    /// Gather what a drag of the selection needs.
    pub(super) fn begin_drag(&mut self) {
        let chosen = self.selected_set();
        self.dragged = match self.session.document().page(self.page) {
            Some(page) if self.drag.is_some() => Dragged {
                area: transform::area(page, &chosen),
                magnets: Magnets::new(page, &chosen),
                ..Dragged::default()
            },
            _ => Dragged::default(),
        };
    }

    /// Where the dragged layers would be with the pointer at a point; `None`
    /// before they move.
    fn drag_target(&self, point: (f64, f64)) -> Option<Rect> {
        let area = self.dragged.area?;
        let modifiers = &self.dragged.modifiers;
        let zoom = self.canvas.borrow().zoom().unwrap_or(1.0);
        // Ctrl leaves things exactly where the pointer puts them.
        let reach = if modifiers.control { -1.0 } else { PULL / zoom };
        match self.drag? {
            Drag::Move { start, .. } => {
                let (mut dx, mut dy) = ((point.0 - start.0).round(), (point.1 - start.1).round());
                if dx == 0.0 && dy == 0.0 {
                    return None;
                }
                if modifiers.shift {
                    if dx.abs() >= dy.abs() {
                        dy = 0.0;
                    } else {
                        dx = 0.0;
                    }
                }
                let pull = self.dragged.magnets.pull(area.translated(dx, dy), reach);
                if !modifiers.shift || dx != 0.0 {
                    dx += pull.0;
                }
                if !modifiers.shift || dy != 0.0 {
                    dy += pull.1;
                }
                Some(area.translated(dx, dy))
            }
            Drag::Resize { handle, start } => {
                let edge = |side: i8, start: f64, size: f64, by: f64| {
                    (start + if side == 1 { size } else { 0.0 } + by).round()
                };
                let edges = (
                    edge(handle.x, area.x, area.width, point.0 - start.0),
                    edge(handle.y, area.y, area.height, point.1 - start.1),
                );
                if (point.0 - start.0).abs() < 0.5 && (point.1 - start.1).abs() < 0.5 {
                    return None;
                }
                // Shift does the opposite of what is chosen.
                let keep = modifiers.shift != self.proportional;
                // Lining up would fight with keeping the proportions.
                let edges = if keep {
                    edges
                } else {
                    self.dragged.magnets.edge(edges, reach)
                };
                let to = transform::resized(area, handle, edges, keep, modifiers.alt);
                (to != area).then_some(to)
            }
            Drag::Create { .. } => None,
        }
    }

    /// The operations of the drag of layers in progress.
    pub(super) fn dragged_operations(&self, point: (f64, f64)) -> Option<Vec<Operation>> {
        let (from, to) = (self.dragged.area?, self.drag_target(point)?);
        let operations = match self.drag? {
            Drag::Move { node, .. } => {
                let page = self.session.document().page(self.page)?;
                let chosen = self.edited_with(node).into_iter().collect();
                let mut operations = self.move_operations(to.x - from.x, to.y - from.y, node);
                operations.extend(crate::layers::rehome(page, &chosen, point));
                operations
            }
            _ => {
                let page = self.session.document().page(self.page)?;
                transform::resize(page, &self.selected_set(), from, to)
            }
        };
        (!operations.is_empty()).then_some(operations)
    }

    /// Update the lines shown for the pointer at a point.
    pub(super) fn find_guides(&mut self, point: (f64, f64)) {
        let handle = match self.drag {
            Some(Drag::Resize { handle, .. }) => Some(handle),
            _ => None,
        };
        self.dragged.guides = self
            .drag_target(point)
            .map(|area| self.dragged.magnets.guides(area, handle))
            .unwrap_or_default();
    }

    /// Follow the pointer over the handles. Returns whether the cursor has to
    /// change.
    pub(super) fn hover_handle(&mut self, event: &MouseMoveEvent) -> bool {
        if event.pressed_button.is_some() {
            return false;
        }
        let over = self.handle_under(event.position);
        std::mem::replace(&mut self.hovered_handle, over) != over
    }

    /// The cursor over the canvas, when a handle decides it.
    pub(super) fn canvas_cursor(&self) -> Option<designer_ui::CursorStyle> {
        let handle = match self.drag {
            Some(Drag::Resize { handle, .. }) => handle,
            Some(_) => return None,
            None => self.hovered_handle.filter(|_| self.handles().is_some())?,
        };
        Some(match (handle.x, handle.y) {
            (_, 0) => designer_ui::CursorStyle::ResizeLeftRight,
            (0, _) => designer_ui::CursorStyle::ResizeUpDown,
            (x, y) if x == y => designer_ui::CursorStyle::ResizeUpLeftDownRight,
            _ => designer_ui::CursorStyle::ResizeUpRightDownLeft,
        })
    }

    /// The handles and lines, for the canvas.
    pub(super) fn transform_overlay(&self, overlay: &mut CanvasOverlay) {
        overlay.handles = self.handles();
        if self.drag.is_some() {
            overlay.guides = self
                .dragged
                .guides
                .iter()
                .map(|guide| {
                    let point = |along| {
                        if guide.vertical {
                            (guide.at, along)
                        } else {
                            (along, guide.at)
                        }
                    };
                    (point(guide.from), point(guide.to))
                })
                .collect();
        }
    }

    /// The distances and the size shown over the canvas during a drag, for a
    /// canvas at `origin` in the window.
    pub(super) fn measures(&self, origin: (f32, f32), palette: &Palette) -> Vec<Div> {
        let (Some(drag), Some(_)) = (self.drag, &self.preview) else {
            return Vec::new();
        };
        let canvas = self.canvas.borrow();
        let label = |(x, y): (f64, f64), below: f32, text: String| {
            let (x, y) = canvas.window_point(x, y)?;
            // A box of no width centers the text on the point.
            let holder = div()
                .absolute()
                .left(px(x - origin.0))
                .top(px(y - origin.1 + below))
                .w(px(0.0))
                .flex()
                .justify_center();
            Some(
                holder.child(
                    div()
                        .flex_none()
                        .px(px(metrics::SPACE_XS))
                        .rounded(px(metrics::SPACE_XS))
                        .bg(rgb(palette.accent))
                        .text_color(rgb(palette.panel))
                        .text_size(px(metrics::TEXT_S))
                        .child(text),
                ),
            )
        };
        let mut labels: Vec<Div> = self
            .dragged
            .guides
            .iter()
            .filter_map(|guide| {
                let (from, to) = guide.gap?;
                let middle = (from + to) / 2.0;
                let at = if guide.vertical {
                    (guide.at, middle)
                } else {
                    (middle, guide.at)
                };
                label(at, -metrics::SPACE_S, strings::measure(to - from))
            })
            .collect();
        if matches!(drag, Drag::Resize { .. })
            && let Some(area) = self.handles()
        {
            let bottom = (area.x + area.width / 2.0, area.y + area.height);
            let size = strings::size(area.width, area.height);
            labels.extend(label(bottom, metrics::SPACE_S, size));
        }
        labels
    }
}
