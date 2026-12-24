//! Resizing the selection by its handles, and the lines and distances shown
//! while layers are dragged.

use super::*;
use crate::transform::{self, Guide, Handle, Magnets};
use designer_core::Placement;
use designer_render::document::{CanvasOverlay, Dial};

/// How close something has to be to line up with it, in logical pixels.
const PULL: f64 = 6.0;
/// Radius of the dial shown while something turns, in logical pixels.
const DIAL: (f64, f64) = (56.0, 150.0);

/// What the pointer can do with the edges of the selection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Grip {
    /// Change its size by a handle.
    Size(Handle),
    /// Turn it. The direction of the pointer from the center, in degrees.
    Turn(f64),
}

/// The part of a drag of layers that does not change while it goes on.
#[derive(Default)]
pub(super) struct Dragged {
    /// The layers when the drag started.
    place: Option<Placement>,
    magnets: Magnets,
    pub(super) modifiers: designer_ui::Modifiers,
    /// Degrees it has turned.
    turned: f64,
    guides: Vec<Guide>,
}

impl Shell {
    /// The rectangle with handles, when the selection can be resized.
    fn handles(&self) -> Option<Placement> {
        let ready = self.handles_layers()
            && self.tool == Tool::Move
            && !self.editing_text()
            && self.path_edit.is_none()
            && self.selection_box.is_none()
            && self.selection.is_some();
        if !ready {
            return None;
        }
        transform::frame(&*self.staged_now()?, &self.selected_set())
    }

    /// What the selection can be grabbed for at a position of the window.
    fn grip_under(&self, position: Point<Pixels>) -> Option<Grip> {
        let place = self.handles()?;
        let zoom = self.canvas.borrow().zoom()?;
        // In screen pixels, as if the selection were straight.
        let seen = self.pointer(position)?;
        let (x, y) = place.turn().undo().apply(seen);
        let (x, y) = (x * zoom, y * zoom);
        let area = place.area;
        let shown = Rect::new(
            area.x * zoom,
            area.y * zoom,
            area.width * zoom,
            area.height * zoom,
        );
        if let Some(handle) = transform::handle_at(shown, x, y) {
            return Some(Grip::Size(handle));
        }
        let center = area.center();
        transform::turns_at(shown, x, y)
            .then(|| Grip::Turn((seen.1 - center.1).atan2(seen.0 - center.0).to_degrees()))
    }

    /// Start resizing if the press is on a handle.
    pub(super) fn press_handle(&mut self, event: &MouseDownEvent) -> Option<Drag> {
        if event.click_count > 1 || event.modifiers.shift || event.modifiers.control {
            return None;
        }
        let start = self.pointer(event.position)?;
        Some(match self.grip_under(event.position)? {
            Grip::Size(handle) => Drag::Resize { handle, start },
            Grip::Turn(_) => Drag::Turn { start },
        })
    }

    /// Gather what a drag of the selection needs.
    pub(super) fn begin_drag(&mut self) {
        let chosen = self.selected_set();
        self.dragged = match self.staged().filter(|_| self.drag.is_some()) {
            Some(page) => Dragged {
                place: transform::frame(&page, &chosen),
                magnets: Magnets::new(&page, &chosen),
                ..Dragged::default()
            },
            _ => Dragged::default(),
        };
    }

    /// Where the dragged layers would be with the pointer at a point; `None`
    /// before they move.
    fn drag_target(&self, point: (f64, f64)) -> Option<Rect> {
        let place = self.dragged.place?;
        let modifiers = &self.dragged.modifiers;
        let zoom = self.canvas.borrow().zoom().unwrap_or(1.0);
        // Ctrl leaves things exactly where the pointer puts them.
        let reach = if modifiers.control { -1.0 } else { PULL / zoom };
        match self.drag? {
            Drag::Move { start, .. } => {
                let area = place.around();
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
                let area = place.area;
                // Along the sides of the selection, however turned it is.
                let straight = place.turn().undo();
                let (start, point) = (straight.apply(start), straight.apply(point));
                let edge = |side: i8, start: f64, size: f64, by: f64| {
                    if place.angle != 0.0 {
                        // Its place is not whole, but its size can be.
                        return match side {
                            1 => start + (size + by).round(),
                            _ => start + size - (size - by).round(),
                        };
                    }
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
                let edges = if keep || place.angle != 0.0 {
                    edges
                } else {
                    self.dragged.magnets.edge(edges, reach)
                };
                let to = transform::resized(area, handle, edges, keep, modifiers.alt);
                (to != area).then_some(to)
            }
            Drag::Create { .. } | Drag::Turn { .. } => None,
        }
    }

    /// How many degrees the selection turns with the pointer at a point.
    fn turned_by(&self, point: (f64, f64)) -> Option<f64> {
        let (Some(Drag::Turn { start }), Some(place)) = (self.drag, self.dragged.place) else {
            return None;
        };
        let modifiers = &self.dragged.modifiers;
        let center = place.area.center();
        let by = transform::aimed(
            place.angle,
            center,
            start,
            point,
            modifiers.shift,
            modifiers.control,
        );
        (by != 0.0).then_some(by)
    }

    /// The operations of the drag of layers in progress.
    pub(super) fn dragged_operations(&self, point: (f64, f64)) -> Option<Vec<Operation>> {
        let place = self.dragged.place?;
        if let Drag::Turn { .. } = self.drag? {
            let by = self.turned_by(point)?;
            let page = self.staged()?;
            let turned = transform::turn(&page, &self.selected_set(), place.area.center(), by);
            let turned = self.kept(turned);
            return (!turned.is_empty()).then_some(turned);
        }
        let to = self.drag_target(point)?;
        let operations = match self.drag? {
            Drag::Move { node, .. } => {
                let from = place.around();
                let page = self.staged()?;
                let chosen = self.edited_with(node).into_iter().collect();
                let mut operations = self.move_operations(to.x - from.x, to.y - from.y, node);
                if !self.is_held(&chosen) {
                    operations.extend(crate::layers::rehome(&page, &chosen, point));
                }
                operations
            }
            _ => {
                let page = self.staged()?;
                transform::resize(&page, &self.selected_set(), place, to)
            }
        };
        let operations = self.kept(operations);
        (!operations.is_empty()).then_some(operations)
    }

    /// Update the lines shown for the pointer at a point.
    pub(super) fn find_guides(&mut self, point: (f64, f64)) {
        self.dragged.turned = self.turned_by(point).unwrap_or_default();
        if let (Some(Drag::Turn { .. }), Some(place)) = (self.drag, self.dragged.place) {
            let (x, y) = place.area.center();
            let toward = (point.1 - y).atan2(point.0 - x).to_degrees();
            self.hovered_handle = Some(Grip::Turn(toward));
        }
        let handle = match self.drag {
            Some(Drag::Resize { handle, .. }) => Some(handle),
            _ => None,
        };
        // What is turned lines up with nothing while its size changes.
        let askew = handle.is_some() && self.dragged.place.is_some_and(|place| place.angle != 0.0);
        self.dragged.guides = self
            .drag_target(point)
            .filter(|_| !askew)
            .map(|area| self.dragged.magnets.guides(area, handle))
            .unwrap_or_default();
    }

    /// Follow the pointer over the handles. Returns whether the cursor has to
    /// change.
    pub(super) fn hover_handle(&mut self, event: &MouseMoveEvent) -> bool {
        if event.pressed_button.is_some() {
            return false;
        }
        let over = self.grip_under(event.position);
        std::mem::replace(&mut self.hovered_handle, over) != over
    }

    /// The cursor over the canvas, when a handle decides it.
    pub(super) fn canvas_cursor(&self) -> Option<designer_ui::CursorStyle> {
        let grip = match self.drag {
            Some(Drag::Resize { handle, .. }) => Grip::Size(handle),
            Some(Drag::Turn { .. }) => self.hovered_handle?,
            Some(_) => return None,
            None => self.hovered_handle.filter(|_| self.handles().is_some())?,
        };
        let handle = match grip {
            Grip::Size(handle) => handle,
            Grip::Turn(toward) => {
                // It follows the pointer around.
                let step = (toward / designer_ui::CursorStyle::TURN_STEP).round();
                let steps = 360.0 / designer_ui::CursorStyle::TURN_STEP;
                return Some(designer_ui::CursorStyle::Turn(step.rem_euclid(steps) as u8));
            }
        };
        let angle = self.handles().map_or(0.0, |place| place.angle);
        let toward = f64::from(handle.y).atan2(f64::from(handle.x)).to_degrees() + angle;
        // The four there are, an eighth of a turn from each other.
        Some(match (toward / 45.0).round().rem_euclid(4.0) as u8 {
            0 => designer_ui::CursorStyle::ResizeLeftRight,
            1 => designer_ui::CursorStyle::ResizeUpLeftDownRight,
            2 => designer_ui::CursorStyle::ResizeUpDown,
            _ => designer_ui::CursorStyle::ResizeUpRightDownLeft,
        })
    }

    /// The dial of what is being turned.
    fn dial(&self) -> Option<Dial> {
        let (Some(Drag::Turn { .. }), Some(start)) = (self.drag, self.dragged.place) else {
            return None;
        };
        let zoom = self.canvas.borrow().zoom()?;
        let area = start.area;
        // Around small layers, and inside the large ones.
        let reach = area.width.hypot(area.height) / 2.0 * zoom + 16.0;
        Some(Dial {
            center: area.center(),
            angle: designer_core::turn::upright(start.angle + self.dragged.turned),
            radius: reach.clamp(DIAL.0, DIAL.1) / zoom,
        })
    }

    /// The handles and lines, for the canvas.
    pub(super) fn transform_overlay(&self, overlay: &mut CanvasOverlay) {
        overlay.handles = self.handles();
        overlay.dial = self.dial();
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
            && let Some(place) = self.handles()
        {
            let (area, around) = (place.area, place.around());
            let bottom = (around.x + around.width / 2.0, around.y + around.height);
            let size = strings::size(area.width, area.height);
            labels.extend(label(bottom, metrics::SPACE_S, size));
        }
        if let Some(dial) = self.dial() {
            // Beside the knob, out of the circle.
            let zoom = canvas.zoom().unwrap_or(1.0);
            let (sin, cos) = dial.angle.to_radians().sin_cos();
            let far = dial.radius + 26.0 / zoom;
            let at = (dial.center.0 + sin * far, dial.center.1 - cos * far);
            labels.extend(label(at, -metrics::SPACE_S, strings::degrees(dial.angle)));
        }
        labels
    }
}
