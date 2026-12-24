//! The route of a layer between its places, as it is bent on the canvas.

use designer_core::{Bend, Leg, NodeId, Operation, Page, Property, Route, SequenceId, Turn};

/// What is taken of a route.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Grab {
    /// The place of a time.
    Place(u32),
    /// The handle that comes to the place of a time.
    Before(u32),
    /// The handle that leaves it.
    After(u32),
    /// A point of the line that begins at a time, by its part of the curve.
    Line(u32, f64),
}

/// The route of a layer and where it is seen.
#[derive(Clone, Debug)]
pub(crate) struct Shown {
    pub sequence: Option<SequenceId>,
    pub node: NodeId,
    pub legs: Vec<Leg>,
    pub route: Route,
    /// Where the layer is now, in the coordinates of its keys.
    now: (f64, f64),
    /// The middle of the layer now, in the page.
    center: (f64, f64),
    /// How turned is what holds the layer.
    turn: Turn,
}

/// Less than this between two things, in logical pixels, and one is taken.
const REACH: f64 = 8.0;
/// Lines shorter than this have no point in the middle.
const SHORT: f64 = 36.0;

fn far(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

impl Shown {
    /// The route of a layer in a sequence, if it goes through some places.
    /// `seen` is the page at the moment shown.
    pub fn new(
        page: &Page,
        seen: &Page,
        sequence: Option<SequenceId>,
        node: NodeId,
    ) -> Option<Self> {
        let track = |property| match sequence {
            Some(id) => page.animation.sequence(id)?.track(node, property),
            None => page.animation.track(node, property),
        };
        let route = page.animation.route(sequence, node);
        let legs = designer_core::legs(track(Property::X)?, track(Property::Y)?, route);
        // One that stays in its place has nothing to show.
        let goes = |leg: &Leg| leg.bent || leg.points[0] != leg.points[3];
        if !legs.iter().any(goes) {
            return None;
        }
        let (layer, place) = (seen.node(node)?, seen.placement(node)?);
        // What faces its route is turned by it, and what holds it is not.
        let own = layer.rotation;
        Some(Self {
            sequence,
            node,
            legs,
            route: route.cloned().unwrap_or(Route {
                node,
                bends: Vec::new(),
                faces: false,
            }),
            now: (layer.bounds.x, layer.bounds.y),
            center: place.area.center(),
            turn: Turn::about(place.angle - own, (0.0, 0.0)),
        })
    }

    /// A point of the route, in the page: where the middle of the layer goes.
    pub fn to_page(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let (dx, dy) = self.turn.along((x - self.now.0, y - self.now.1));
        (self.center.0 + dx, self.center.1 + dy)
    }

    /// The opposite.
    fn to_route(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let away = (x - self.center.0, y - self.center.1);
        let (dx, dy) = self.turn.undo().along(away);
        (self.now.0 + dx, self.now.1 + dy)
    }

    /// The times of its places and where each one is.
    pub fn places(&self) -> Vec<(u32, (f64, f64))> {
        let mut places: Vec<(u32, (f64, f64))> = Vec::new();
        for leg in &self.legs {
            if places.last().is_none_or(|(time, _)| *time != leg.times.0) {
                places.push((leg.times.0, leg.points[0]));
            }
            places.push((leg.times.1, leg.points[3]));
        }
        places
    }

    /// The times around one in which the layer stays in the same place: they
    /// are one place for whoever looks at the route.
    pub fn still(&self, time_ms: u32) -> Vec<u32> {
        let places = self.places();
        let Some(own) = places.iter().position(|(time, _)| *time == time_ms) else {
            return Vec::new();
        };
        let same = |(_, at): &&(u32, (f64, f64))| *at == places[own].1;
        let after = places[own..].iter().take_while(same);
        let before = places[..own].iter().rev().take_while(same);
        after.chain(before).map(|(time, _)| *time).collect()
    }

    pub fn bend(&self, time_ms: u32) -> Bend {
        let mut bends = self.route.bends.iter();
        let own = bends.find(|bend| bend.time_ms == time_ms).copied();
        own.unwrap_or(Bend {
            time_ms,
            ..Default::default()
        })
    }

    /// The lines with a point in the middle, by the time they begin at.
    pub fn middles(&self, zoom: f64) -> Vec<(u32, (f64, f64))> {
        (self.legs.iter())
            .filter(|leg| {
                let across = [leg.point(0.5), leg.points[3]];
                let mut length = far(leg.points[0], across[0]);
                length += far(across[0], across[1]);
                length * zoom >= SHORT
            })
            .map(|leg| (leg.times.0, self.to_page(leg.point(0.5))))
            .collect()
    }

    /// What there is at a point of the page. `time_ms` is the moment shown,
    /// whose place is the layer itself, and `over` whether it is over it.
    pub fn hit(&self, point: (f64, f64), zoom: f64, time_ms: u32, over: bool) -> Option<Grab> {
        let near = |at: (f64, f64)| far(self.to_page(at), point) * zoom <= REACH;
        let places = self.places();
        for (time, (x, y)) in &places {
            let bend = self.bend(*time);
            for (handle, grab) in [
                (bend.before, Grab::Before(*time)),
                (bend.after, Grab::After(*time)),
            ] {
                if handle != (0.0, 0.0) && near((x + handle.0, y + handle.1)) {
                    return Some(grab);
                }
            }
        }
        if let Some((time, _)) =
            (self.middles(zoom).into_iter()).find(|(_, at)| far(*at, point) * zoom <= REACH)
        {
            return Some(Grab::Line(time, 0.5));
        }
        let place = (places.iter()).find(|(time, at)| *time != time_ms && near(*at));
        if let Some((time, _)) = place {
            return Some(Grab::Place(*time));
        }
        if over {
            return None;
        }
        self.legs.iter().find_map(|leg| {
            let parts = (1..40).map(|part| f64::from(part) / 40.0);
            let closest = parts.min_by(|a, b| {
                let away = |part: f64| far(self.to_page(leg.point(part)), point);
                away(*a).total_cmp(&away(*b))
            })?;
            near(leg.point(closest)).then_some(Grab::Line(leg.times.0, closest))
        })
    }

    /// Where what is taken is, in the page.
    pub fn point_of(&self, grab: Grab) -> Option<(f64, f64)> {
        let place = |time: u32| {
            let places = self.places();
            places
                .iter()
                .find(|(own, _)| *own == time)
                .map(|(_, at)| *at)
        };
        let along = |(x, y): (f64, f64), (dx, dy): (f64, f64)| (x + dx, y + dy);
        Some(self.to_page(match grab {
            Grab::Place(time) => place(time)?,
            Grab::Before(time) => along(place(time)?, self.bend(time).before),
            Grab::After(time) => along(place(time)?, self.bend(time).after),
            Grab::Line(time, part) => {
                let leg = self.legs.iter().find(|leg| leg.times.0 == time)?;
                leg.point(part)
            }
        }))
    }

    /// The bends after taking a handle or a line to a point of the page.
    /// The other handle of a place that was smooth follows, unless `alone`.
    pub fn bent(&self, grab: Grab, to: (f64, f64), alone: bool) -> Option<Vec<Bend>> {
        let to = self.to_route(to);
        let mut bends = self.route.bends.clone();
        let mut set = |bend: Bend| {
            bends.retain(|other| other.time_ms != bend.time_ms);
            bends.push(bend);
        };
        match grab {
            Grab::Place(_) => return None,
            Grab::Before(time) | Grab::After(time) => {
                let places = self.places();
                let (_, at) = places.iter().find(|(own, _)| *own == time)?;
                let mut bend = self.bend(time);
                let moved = (to.0 - at.0, to.1 - at.1);
                let (own, other) = match grab {
                    Grab::Before(_) => (&mut bend.before, &mut bend.after),
                    _ => (&mut bend.after, &mut bend.before),
                };
                let (length, size) = (other.0.hypot(other.1), own.0.hypot(own.1));
                let smooth = length > 0.0
                    && size > 0.0
                    && (own.0 * other.0 + own.1 * other.1) / (length * size) < -0.999;
                *own = moved;
                let reach = moved.0.hypot(moved.1);
                if smooth && !alone && reach > 0.0 {
                    *other = (-moved.0 / reach * length, -moved.1 / reach * length);
                }
                set(bend);
            }
            Grab::Line(time, part) => {
                let leg = self.legs.iter().find(|leg| leg.times.0 == time)?;
                let part = part.clamp(0.15, 0.85);
                let [a, mut b, mut c, d] = leg.points;
                if !leg.bent {
                    let third = ((d.0 - a.0) / 3.0, (d.1 - a.1) / 3.0);
                    b = (a.0 + third.0, a.1 + third.1);
                    c = (d.0 - third.0, d.1 - third.1);
                }
                // Both handles go the same way, as far as it takes for the
                // curve to pass by the point.
                let mut straight = *leg;
                straight.points = [a, b, c, d];
                let was = straight.point(part);
                let weight = 3.0 * part * (1.0 - part);
                let (dx, dy) = ((to.0 - was.0) / weight, (to.1 - was.1) / weight);
                let mut first = self.bend(leg.times.0);
                first.after = (b.0 + dx - a.0, b.1 + dy - a.1);
                let mut last = self.bend(leg.times.1);
                last.before = (c.0 + dx - d.0, c.1 + dy - d.1);
                set(first);
                set(last);
            }
        }
        Some(bends)
    }

    /// The place of a time once taken to a point of the page.
    pub fn moved(&self, to: (f64, f64)) -> (f64, f64) {
        let round = |value: f64| (value * 100.0).round() / 100.0;
        let (x, y) = self.to_route(to);
        (round(x), round(y))
    }
}

/// These operations and those that keep the curves as they were where they
/// put a place in the middle of one.
pub(crate) fn splitting(page: &Page, mut operations: Vec<Operation>) -> Vec<Operation> {
    let mut places: Vec<(Option<SequenceId>, NodeId, u32)> = Vec::new();
    for operation in &operations {
        let place = match operation {
            Operation::SetKeyframe {
                node,
                property: Property::X | Property::Y,
                time_ms,
                ..
            } => (None, *node, *time_ms),
            Operation::SetSequenceKeyframe {
                sequence,
                node,
                property: Property::X | Property::Y,
                time_ms,
                ..
            } => (Some(*sequence), *node, *time_ms),
            _ => continue,
        };
        if !places.contains(&place) {
            places.push(place);
        }
    }
    for (sequence, node, time_ms) in places {
        let Some(shown) = Shown::new(page, page, sequence, node) else {
            continue;
        };
        let inside = |leg: &&Leg| leg.bent && leg.times.0 < time_ms && time_ms < leg.times.1;
        let Some(leg) = shown.legs.iter().find(inside) else {
            continue;
        };
        let [after, before, next, last] = leg.split(time_ms);
        let mut first = shown.bend(leg.times.0);
        first.after = after;
        let mut end = shown.bend(leg.times.1);
        end.before = last;
        let middle = Bend {
            time_ms,
            before,
            after: next,
        };
        let mut bends = shown.route.bends.clone();
        bends.retain(|bend| ![leg.times.0, leg.times.1].contains(&bend.time_ms));
        bends.extend([first, middle, end]);
        operations.push(Operation::SetRoute {
            page: page.id,
            sequence,
            node,
            bends,
            faces: shown.route.faces,
        });
    }
    operations
}

#[cfg(test)]
mod tests {
    use super::*;
    use designer_core::{Animation, Document, Easing, sample_document};

    fn key(node: NodeId, property: Property, time_ms: u32, value: f64) -> Operation {
        Operation::SetKeyframe {
            page: sample_document().pages[0].id,
            node,
            property,
            time_ms,
            value,
            easing: Easing::Linear,
        }
    }

    fn moving() -> (Document, NodeId) {
        let mut document = sample_document();
        document.pages[0].animation = Animation::default();
        let id = document.pages[0].nodes[0].id;
        let keys = [
            key(id, Property::X, 0, 0.0),
            key(id, Property::Y, 0, 0.0),
            key(id, Property::X, 1000, 300.0),
            key(id, Property::Y, 1000, 0.0),
        ];
        (document.transact(&keys).unwrap().0, id)
    }

    fn shown(document: &Document, id: NodeId, time: u32) -> Shown {
        let page = &document.pages[0];
        Shown::new(page, &page.at_time(time), None, id).unwrap()
    }

    fn bent(document: &Document, id: NodeId, bends: Vec<Bend>) -> Document {
        let route = Operation::SetRoute {
            page: document.pages[0].id,
            sequence: None,
            node: id,
            bends,
            faces: false,
        };
        document.transact(&[route]).unwrap().0
    }

    #[test]
    fn a_line_bends_to_pass_by_the_pointer() {
        let (document, id) = moving();
        let route = shown(&document, id, 0);
        let middle = route.point_of(Grab::Line(0, 0.5)).unwrap();
        assert_eq!(route.hit(middle, 1.0, 0, true), Some(Grab::Line(0, 0.5)));
        let to = (middle.0 + 10.0, middle.1 + 90.0);
        let bends = route.bent(Grab::Line(0, 0.5), to, false).unwrap();
        let document = bent(&document, id, bends);
        let after = shown(&document, id, 0);
        let now = after.point_of(Grab::Line(0, 0.5)).unwrap();
        assert!(far(now, to) < 1.0e-6);
        // The layer goes through there, and its handles can be taken.
        let page = document.pages[0].at_time(500);
        assert!((page.node(id).unwrap().bounds.y - 90.0).abs() < 3.0);
        let handle = after.point_of(Grab::After(0)).unwrap();
        assert_eq!(after.hit(handle, 1.0, 0, true), Some(Grab::After(0)));
        // The route stays where it is while the layer goes along it.
        let later = shown(&document, id, 500);
        assert!(far(later.point_of(Grab::Line(0, 0.5)).unwrap(), to) < 1.0e-6);
    }

    #[test]
    fn a_smooth_place_stays_smooth_unless_told() {
        let (document, id) = moving();
        let more = [
            key(id, Property::X, 500, 150.0),
            key(id, Property::Y, 500, 50.0),
        ];
        let document = document.transact(&more).unwrap().0;
        let bend = Bend {
            time_ms: 500,
            before: (-30.0, 0.0),
            after: (60.0, 0.0),
        };
        let route = shown(&bent(&document, id, vec![bend]), id, 0);
        let at = route.point_of(Grab::Place(500)).unwrap();
        let to = (at.0, at.1 + 40.0);
        let near = |a: (f64, f64), b: (f64, f64)| assert!(far(a, b) < 1.0e-9, "{a:?} {b:?}");
        let moved = route.bent(Grab::After(500), to, false).unwrap()[0];
        near(moved.after, (0.0, 40.0));
        near(moved.before, (0.0, -30.0));
        near(
            route.bent(Grab::After(500), to, true).unwrap()[0].before,
            (-30.0, 0.0),
        );
    }

    #[test]
    fn where_the_layer_waits_is_one_place() {
        let (document, id) = moving();
        let wait = [
            key(id, Property::X, 1500, 300.0),
            key(id, Property::Y, 1500, 0.0),
        ];
        let mut document = document;
        document.pages[0].animation.duration_ms = 2000;
        let document = document.transact(&wait).unwrap().0;
        let route = shown(&document, id, 0);
        assert_eq!(route.still(1000), [1000, 1500]);
        assert_eq!(route.still(1500), [1500, 1000]);
        assert_eq!(route.still(0), [0]);
    }

    #[test]
    fn a_new_place_in_a_curve_keeps_it() {
        let (document, id) = moving();
        let route = shown(&document, id, 0);
        let middle = route.point_of(Grab::Line(0, 0.5)).unwrap();
        let to = (middle.0, middle.1 + 90.0);
        let bends = route.bent(Grab::Line(0, 0.5), to, false).unwrap();
        let document = bent(&document, id, bends);
        let page = &document.pages[0];
        let at = |document: &Document, time| {
            let page = document.pages[0].at_time(time);
            let bounds = page.node(id).unwrap().bounds;
            (bounds.x, bounds.y)
        };
        let (x, y) = at(&document, 300);
        let keys = vec![key(id, Property::X, 300, x), key(id, Property::Y, 300, y)];
        let operations = splitting(page, keys);
        assert_eq!(operations.len(), 3);
        let after = document.transact(&operations).unwrap().0;
        for time in [100, 200, 300, 500, 800] {
            assert!(far(at(&document, time), at(&after, time)) < 0.5, "{time}");
        }
        // Where there was a place already, nothing changes.
        let known = vec![key(id, Property::X, 1000, 310.0)];
        assert_eq!(splitting(page, known).len(), 1);
    }
}
