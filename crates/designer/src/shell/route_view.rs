//! The route of the selected layer on the canvas, while animating.

use super::pieces::Area;
use super::*;
use crate::route::{Grab, Shown};
use crate::timeline::Channel;
use designer_core::Property;
use designer_render::document::CanvasOverlay;

/// Something of a route being dragged.
pub(super) struct RouteDrag {
    route: Shown,
    grab: Grab,
    /// From the pointer to what it took.
    away: (f64, f64),
    /// What it stands for now.
    operations: Vec<Operation>,
}

impl Shell {
    /// The route of the selected layer, if it moves between places.
    pub(super) fn shown_route(&self) -> Option<Shown> {
        if !self.showing_moment() || self.many_selected() || self.animation.is_playing() {
            return None;
        }
        let id = self.selection?;
        let page = self.document().page(self.page)?;
        let sequence = self.owner(id, Channel::Property(Property::X))?;
        Shown::new(page, &page.at_time(self.animation.time_ms), sequence, id)
    }

    pub(super) fn route_overlay(&self, overlay: &mut CanvasOverlay) {
        if self.path_edit.is_some() || self.editing_text() || self.tool != Tool::Move {
            return;
        }
        let Some(route) = self.shown_route() else {
            return;
        };
        let zoom = self.canvas.borrow().zoom().unwrap_or(1.0);
        let at = |point| route.to_page(point);
        overlay.route = (route.legs.iter()).map(|leg| leg.points.map(at)).collect();
        if self.route_drag.is_none() {
            let middles = route.middles(zoom);
            overlay.route_middles = middles.into_iter().map(|(_, at)| at).collect();
        }
        let point = |(x, y): (f64, f64)| designer_core::PathPoint { x, y };
        overlay.anchors = (route.places().into_iter())
            .map(|(time, (x, y))| {
                let bend = route.bend(time);
                let handle = |(dx, dy): (f64, f64)| {
                    ((dx, dy) != (0.0, 0.0)).then(|| point(at((x + dx, y + dy))))
                };
                (point(at((x, y))), handle(bend.before), handle(bend.after))
            })
            .collect();
    }

    /// Room around what can be taken of the route, so that nothing is put
    /// over it.
    pub(super) fn route_marks(&self, origin: (f32, f32)) -> Vec<Area> {
        const ROOM: f32 = 44.0;
        let Some(route) = self.shown_route() else {
            return Vec::new();
        };
        let host = self.canvas.borrow();
        let mut points = Vec::new();
        for (time, _) in route.places() {
            let bend = route.bend(time);
            points.extend(route.point_of(Grab::Place(time)));
            if bend.before != (0.0, 0.0) {
                points.extend(route.point_of(Grab::Before(time)));
            }
            if bend.after != (0.0, 0.0) {
                points.extend(route.point_of(Grab::After(time)));
            }
        }
        let middles = route.middles(host.zoom().unwrap_or(1.0));
        points.extend(middles.into_iter().map(|(_, at)| at));
        (points.into_iter())
            .filter_map(|(x, y)| host.window_point(x, y))
            .map(|(x, y)| {
                let corner = (x - origin.0 - ROOM / 2.0, y - origin.1 - ROOM / 2.0);
                Area::new(corner, (ROOM, ROOM))
            })
            .collect()
    }

    /// Take something of the route. Returns whether there was something.
    pub(super) fn press_route(&mut self, point: (f64, f64), cx: &mut Context<Self>) -> bool {
        if self.tool != Tool::Move {
            return false;
        }
        let Some(route) = self.shown_route() else {
            return false;
        };
        let Some(page) = self.staged() else {
            return false;
        };
        if !crate::inspector::editable(&page.nodes, route.node) {
            return false;
        }
        let zoom = self.canvas.borrow().zoom().unwrap_or(1.0);
        let document = self.session.document();
        let now = (document.page(self.page)).map_or(0, |page| self.time_in(page, route.sequence).1);
        let over = page
            .placement(route.node)
            .is_some_and(|own| own.contains(point));
        let Some(grab) = route.hit(point, zoom, now, over) else {
            return false;
        };
        let Some((x, y)) = route.point_of(grab) else {
            return false;
        };
        self.route_drag = Some(RouteDrag {
            away: (x - point.0, y - point.1),
            route,
            grab,
            operations: Vec::new(),
        });
        self.redraw(cx);
        true
    }

    /// Follow the pointer with what was taken. Returns whether something was.
    pub(super) fn route_motion(
        &mut self,
        point: (f64, f64),
        alone: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(mut drag) = self.route_drag.take() else {
            return false;
        };
        if self.selection != Some(drag.route.node) || !self.showing_moment() {
            // Something else was chosen with the keyboard meanwhile.
            self.preview = None;
            self.redraw(cx);
            return false;
        }
        let to = (point.0 + drag.away.0, point.1 + drag.away.1);
        let (sequence, node) = (drag.route.sequence, drag.route.node);
        drag.operations = match drag.grab {
            Grab::Place(time_ms) => {
                let (x, y) = drag.route.moved(to);
                (drag.route.still(time_ms).into_iter())
                    .flat_map(|time| [(time, Property::X, x), (time, Property::Y, y)])
                    .filter_map(|(time, property, value)| {
                        self.key_at((sequence, time), node, property, value)
                    })
                    .collect()
            }
            grab => (drag.route.bent(grab, to, alone).into_iter())
                .map(|bends| Operation::SetRoute {
                    page: self.page,
                    sequence,
                    node,
                    bends,
                    faces: drag.route.route.faces,
                })
                .collect(),
        };
        self.preview =
            (self.session.document().transact(&drag.operations).ok()).map(|(document, _)| document);
        self.route_drag = Some(drag);
        self.redraw(cx);
        true
    }

    /// Keep what was dragged. Returns whether something was.
    pub(super) fn route_up(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(drag) = self.route_drag.take() else {
            return false;
        };
        self.preview = None;
        // A press that did not move changes nothing.
        let changes = (self.session.document().transact(&drag.operations))
            .is_ok_and(|(after, _)| after != *self.session.document());
        if changes {
            self.apply_edit(&drag.operations, cx);
        } else {
            self.redraw(cx);
        }
        true
    }

    pub(super) fn cancel_route(&mut self, cx: &mut Context<Self>) -> bool {
        if self.route_drag.take().is_none() {
            return false;
        }
        self.preview = None;
        self.redraw(cx);
        true
    }

    /// The name of the route and its buttons, for a layer that has one.
    pub(super) fn route_row(
        &self,
        node: &Node,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Vec<AnyElement>> {
        let shown = (self.shown_route()).filter(|own| own.node == node.id)?;
        let (sequence, id) = (shown.sequence, node.id);
        let route = shown.route;
        let give = move |this: &mut Self, bends: Vec<designer_core::Bend>, faces: bool| {
            Operation::SetRoute {
                page: this.page,
                sequence,
                node: id,
                bends,
                faces,
            }
        };
        let (bends, faces) = (route.bends.clone(), !route.faces);
        let label = strings::route_faces();
        let face = icon_button("route-faces", Icon::RouteFaces, label, palette, route.faces);
        let face = face.on_click(cx.listener(move |this, _, _, cx| {
            let operation = give(this, bends.clone(), faces);
            this.animation_commands(&[operation], cx);
        }));
        let faces = route.faces;
        let straight = command(
            "route-straight",
            Icon::RouteStraight,
            strings::route_straight(),
            !route.bends.is_empty() && !node.locked,
            palette,
            cx.listener(move |this, _, _, cx| {
                let operation = give(this, Vec::new(), faces);
                this.animation_commands(&[operation], cx);
            }),
        );
        let head = div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .child(muted(strings::route(), palette).flex_1().min_w_0())
            .child(face)
            .child(straight);
        let mut rows = vec![head.into_any_element()];
        if route.bends.is_empty() {
            let hint = muted(strings::route_hint(), palette).text_size(px(metrics::TEXT_S));
            rows.push(hint.into_any_element());
        }
        Some(rows)
    }
}
