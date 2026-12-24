//! What changes in an animation besides numbers: fills, strokes and effects,
//! and the routes layers follow between their places.

use serde::{Deserialize, Serialize};

use crate::{
    Color, Easing, Effect, Gradient, MAX_EFFECTS, Node, NodeId, Page, Property, Stroke, Track,
    animation::validate_keys,
    prototype::{mix_fill, mix_stroke},
};

/// Longest handle of a route, in document units.
const MAX_REACH: f64 = 1.0e6;
/// Straight pieces a curve is measured with.
const PIECES: usize = 48;

/// A part of how a layer looks that is not a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaintPart {
    /// Color or gradient of the fill.
    Fill,
    /// Outline: its color and its width.
    Stroke,
    /// Shadows and blurs.
    Effects,
}

impl PaintPart {
    /// Every one, in the order they are shown.
    pub const ALL: [Self; 3] = [Self::Fill, Self::Stroke, Self::Effects];
}

/// How a layer has one of those parts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "part", rename_all = "snake_case")]
pub enum PaintValue {
    /// A fill, or none.
    Fill {
        /// Its color; with a gradient, the first one of it.
        #[serde(default)]
        color: Option<Color>,
        /// Painted instead of the color.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gradient: Option<Gradient>,
    },
    /// An outline, or none.
    Stroke {
        /// The outline.
        #[serde(default)]
        stroke: Option<Stroke>,
    },
    /// Shadows and blurs.
    Effects {
        /// All that the layer has.
        effects: Vec<Effect>,
    },
}

impl PaintValue {
    /// How a layer has a part now.
    pub fn of(node: &Node, part: PaintPart) -> Self {
        match part {
            PaintPart::Fill => Self::Fill {
                color: node.fill,
                gradient: node.gradient.clone(),
            },
            PaintPart::Stroke => Self::Stroke {
                stroke: node.stroke,
            },
            PaintPart::Effects => Self::Effects {
                effects: node.effects.clone(),
            },
        }
    }

    /// The part it is of.
    pub fn part(&self) -> PaintPart {
        match self {
            Self::Fill { .. } => PaintPart::Fill,
            Self::Stroke { .. } => PaintPart::Stroke,
            Self::Effects { .. } => PaintPart::Effects,
        }
    }

    /// Give it to a layer.
    pub fn give(&self, node: &mut Node) {
        match self {
            Self::Fill { color, gradient } => {
                node.fill = *color;
                node.gradient.clone_from(gradient);
            }
            Self::Stroke { stroke } => node.stroke = *stroke,
            Self::Effects { effects } => node.effects.clone_from(effects),
        }
    }

    /// Whether a layer can have it.
    pub fn is_valid(&self) -> bool {
        match self {
            Self::Fill { color, gradient } => gradient
                .as_ref()
                .is_none_or(|gradient| gradient.is_valid() && color.is_some()),
            Self::Stroke { stroke } => stroke.is_none_or(|stroke| stroke.is_valid()),
            Self::Effects { effects } => {
                effects.len() <= MAX_EFFECTS && effects.iter().all(Effect::is_valid)
            }
        }
    }

    /// What there is on the way to another one of the same part.
    fn towards(&self, to: &Self, progress: f64) -> Self {
        match (self, to) {
            (
                Self::Fill { color, gradient },
                Self::Fill {
                    color: to_color,
                    gradient: to_gradient,
                },
            ) => {
                let from = (*color, gradient.as_ref());
                let (color, gradient) = mix_fill(from, (*to_color, to_gradient.as_ref()), progress);
                Self::Fill { color, gradient }
            }
            (Self::Stroke { stroke }, Self::Stroke { stroke: to }) => Self::Stroke {
                stroke: mix_stroke(*stroke, *to, progress),
            },
            (Self::Effects { effects }, Self::Effects { effects: to }) => Self::Effects {
                effects: crate::effects::between(effects, to, progress),
            },
            _ => self.clone(),
        }
    }
}

/// How a layer looks at a time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PaintKeyframe {
    /// Time from the start of the animation or sequence.
    pub time_ms: u32,
    /// How it is at that time.
    pub value: PaintValue,
    /// Interpolation towards the next keyframe.
    pub easing: Easing,
}

/// The keyframes of a part of how a layer looks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PaintTrack {
    /// The animated layer.
    pub node: NodeId,
    /// The part all its keyframes are of.
    pub part: PaintPart,
    /// Keyframes in strictly increasing time order. Never empty.
    pub keys: Vec<PaintKeyframe>,
}

impl PaintTrack {
    /// How the part is at a time. The nearest key holds out of the keys.
    pub fn value_at(&self, time_ms: u32) -> Option<PaintValue> {
        let next = self.keys.partition_point(|key| key.time_ms <= time_ms);
        let Some(from) = next.checked_sub(1).map(|index| &self.keys[index]) else {
            return Some(self.keys.first()?.value.clone());
        };
        let Some(to) = self.keys.get(next) else {
            return Some(from.value.clone());
        };
        let span = f64::from(to.time_ms - from.time_ms);
        let progress = from
            .easing
            .progress(f64::from(time_ms - from.time_ms) / span);
        Some(from.value.towards(&to.value, progress))
    }
}

/// How a route comes to a place and leaves it: the handles of a curve,
/// measured from the place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Bend {
    /// Time of the position keyframes it goes with.
    pub time_ms: u32,
    /// Handle of the curve that arrives.
    #[serde(default)]
    pub before: (f64, f64),
    /// Handle of the curve that leaves.
    #[serde(default)]
    pub after: (f64, f64),
}

/// How a layer moves between its position keyframes: in a straight line, or
/// along the curves its bends give. It keeps the pace along all of a curve.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Route {
    /// The layer.
    pub node: NodeId,
    /// Places where the line bends, in increasing time order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bends: Vec<Bend>,
    /// The layer turns to face where it goes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub faces: bool,
}

/// A curve between two places, with the times of both.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leg {
    /// Time of the first place and of the second one.
    pub times: (u32, u32),
    /// The first place, both handles and the second one.
    pub points: [(f64, f64); 4],
    /// Whether it is not a straight line.
    pub bent: bool,
    easing: Easing,
}

impl Leg {
    /// Its point at a part of the curve, from 0 to 1.
    pub fn point(&self, t: f64) -> (f64, f64) {
        let [a, b, c, d] = self.points;
        let back = 1.0 - t;
        let mix = |a: f64, b: f64, c: f64, d: f64| {
            back.powi(3) * a + 3.0 * back * back * t * b + 3.0 * back * t * t * c + t.powi(3) * d
        };
        (mix(a.0, b.0, c.0, d.0), mix(a.1, b.1, c.1, d.1))
    }

    /// How far along the curve its layer is at a time, as a part of the
    /// curve and not of its length.
    fn part_at(&self, time_ms: u32) -> f64 {
        let (from, to) = self.times;
        let time = f64::from(time_ms.saturating_sub(from)) / f64::from((to - from).max(1));
        let progress = self.easing.progress(time).clamp(0.0, 1.0);
        let points: Vec<_> = (0..=PIECES)
            .map(|index| self.point(index as f64 / PIECES as f64))
            .collect();
        let lengths: Vec<f64> = (points.windows(2))
            .map(|two| (two[1].0 - two[0].0).hypot(two[1].1 - two[0].1))
            .collect();
        let mut left = progress * lengths.iter().sum::<f64>();
        for (index, length) in lengths.iter().enumerate() {
            if left <= *length {
                let inside = if *length > 0.0 { left / length } else { 0.0 };
                return (index as f64 + inside) / PIECES as f64;
            }
            left -= length;
        }
        1.0
    }

    /// The handles that leave the curve as it is when it gets a place at a
    /// time: the one that leaves the first end, both of the new place and
    /// the one that comes to the last end.
    pub fn split(&self, time_ms: u32) -> [(f64, f64); 4] {
        let t = self.part_at(time_ms);
        let mix = |a: (f64, f64), b: (f64, f64)| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        let from = |a: (f64, f64), to: (f64, f64)| (to.0 - a.0, to.1 - a.1);
        let [a, b, c, d] = self.points;
        let (ab, bc, cd) = (mix(a, b), mix(b, c), mix(c, d));
        let (before, after) = (mix(ab, bc), mix(bc, cd));
        let place = mix(before, after);
        [
            from(a, ab),
            from(place, before),
            from(place, after),
            from(d, cd),
        ]
    }

    /// The place at a part of its length, which can be out of it, and where
    /// it goes there, in degrees. No angle when it goes nowhere.
    fn along(&self, part: f64) -> ((f64, f64), Option<f64>) {
        let points: Vec<_> = (0..=PIECES)
            .map(|index| self.point(index as f64 / PIECES as f64))
            .collect();
        let lengths: Vec<f64> = (points.windows(2))
            .map(|two| (two[1].0 - two[0].0).hypot(two[1].1 - two[0].1))
            .collect();
        let whole: f64 = lengths.iter().sum();
        if whole < 1.0e-9 {
            return (points[0], None);
        }
        let mut left = part * whole;
        let first = lengths.iter().position(|length| *length > 0.0);
        let last = lengths.iter().rposition(|length| *length > 0.0);
        let (Some(first), Some(last)) = (first, last) else {
            return (points[0], None);
        };
        for index in first..=last {
            let length = lengths[index];
            if length > 0.0 && (left <= length || index == last) {
                let (from, to) = (points[index], points[index + 1]);
                let (dx, dy) = ((to.0 - from.0) / length, (to.1 - from.1) / length);
                let place = (from.0 + dx * left, from.1 + dy * left);
                return (place, Some(dy.atan2(dx).to_degrees()));
            }
            left -= length;
        }
        (points[PIECES], None)
    }
}

/// The lines between the places of a layer, by the keyframes both of its
/// coordinates share. None goes past a keyframe of only one of them.
pub fn legs(x: &Track, y: &Track, route: Option<&Route>) -> Vec<Leg> {
    let mut times: Vec<u32> = (x.keys.iter().chain(&y.keys))
        .map(|key| key.time_ms)
        .collect();
    times.sort_unstable();
    times.dedup();
    let find = |track: &Track, time| track.keys.iter().find(|key| key.time_ms == time).copied();
    let places: Vec<_> = (times.into_iter())
        .map(|time| Some((time, find(x, time)?, find(y, time)?)))
        .collect();
    let bend = |time: u32| {
        (route.and_then(|route| route.bends.iter().find(|bend| bend.time_ms == time)))
            .copied()
            .unwrap_or_default()
    };
    (places.windows(2))
        .filter_map(|two| {
            let ((from, x0, y0), (to, x1, y1)) = (two[0]?, two[1]?);
            let (after, before) = (bend(from).after, bend(to).before);
            let (a, d) = ((x0.value, y0.value), (x1.value, y1.value));
            Some(Leg {
                times: (from, to),
                points: [
                    a,
                    (a.0 + after.0, a.1 + after.1),
                    (d.0 + before.0, d.1 + before.1),
                    d,
                ],
                bent: after != (0.0, 0.0) || before != (0.0, 0.0),
                easing: x0.easing,
            })
        })
        .collect()
}

impl Route {
    /// Whether it says nothing: straight lines, and a layer that does not
    /// turn.
    pub fn is_plain(&self) -> bool {
        self.bends.is_empty() && !self.faces
    }
}

pub(crate) fn apply(page: &mut Page, tracks: &[PaintTrack], time_ms: u32) {
    for track in tracks {
        if let (Some(value), Some(node)) = (track.value_at(time_ms), page.node_mut(track.node)) {
            value.give(node);
        }
    }
}

/// Take the layers to where their routes have them, once their tracks have
/// given them their place.
pub(crate) fn apply_routes(page: &mut Page, routes: &[Route], tracks: &[Track], time_ms: u32) {
    for route in routes {
        let track = |property| {
            (tracks.iter()).find(|track| track.node == route.node && track.property == property)
        };
        let (Some(x), Some(y)) = (track(Property::X), track(Property::Y)) else {
            continue;
        };
        let legs = legs(x, y, Some(route));
        let Some(node) = page.node_mut(route.node) else {
            continue;
        };
        // Before and after all of them the layer is still, and faces the
        // nearest one.
        let now = legs
            .iter()
            .rposition(|leg| leg.times.0 <= time_ms)
            .unwrap_or(0);
        let Some(leg) = legs.get(now) else {
            continue;
        };
        let (from, to) = leg.times;
        let part = (f64::from(time_ms) - f64::from(from)) / f64::from(to - from);
        let (place, angle) = leg.along(leg.easing.progress(part));
        if leg.bent && (from..=to).contains(&time_ms) {
            (node.bounds.x, node.bounds.y) = place;
        }
        if route.faces {
            let before = || (legs[..now].iter().rev()).find_map(|leg| leg.along(1.0).1);
            let after = || (legs[now + 1..].iter()).find_map(|leg| leg.along(0.0).1);
            let angle = angle.or_else(before).or_else(after);
            node.rotation += angle.unwrap_or(0.0);
        }
    }
}

pub(crate) fn validate(
    (tracks, routes): (&[PaintTrack], &[Route]),
    duration_ms: u32,
    on_page: &impl Fn(NodeId) -> bool,
    owner: &str,
) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    for track in tracks {
        let label = format!("{owner} {:?} track of node {}", track.part, track.node.0);
        if !on_page(track.node) {
            return Err(format!("{label} targets a node that is not on the page"));
        }
        if !seen.insert((track.node, track.part)) {
            return Err(format!("{label} is defined twice"));
        }
        let keys = track.keys.iter().map(|key| (key.time_ms, &key.easing));
        validate_keys(keys, duration_ms, &label)?;
        let fits = |key: &PaintKeyframe| key.value.part() == track.part && key.value.is_valid();
        if !track.keys.iter().all(fits) {
            return Err(format!("{label} has an invalid value"));
        }
    }
    let mut seen = std::collections::HashSet::new();
    for route in routes {
        let label = format!("{owner} route of node {}", route.node.0);
        if !on_page(route.node) || !seen.insert(route.node) {
            return Err(format!(
                "{label} is repeated or of a node that is not there"
            ));
        }
        let bounded = |(x, y): (f64, f64)| x.abs() <= MAX_REACH && y.abs() <= MAX_REACH;
        let ordered = (route.bends.windows(2)).all(|two| two[0].time_ms < two[1].time_ms);
        let fits = (route.bends.iter())
            .all(|bend| bend.time_ms <= duration_ms && bounded(bend.before) && bounded(bend.after));
        if !ordered || !fits || route.bends.len() > crate::MAX_KEYS_PER_TRACK {
            return Err(format!("{label} has invalid bends"));
        }
    }
    Ok(())
}

/// Insert a keyframe, replacing one at the same time.
pub(crate) fn set_key(tracks: &mut Vec<PaintTrack>, node: NodeId, key: PaintKeyframe) {
    let part = key.value.part();
    let known = |track: &PaintTrack| track.node == node && track.part == part;
    let index = tracks.iter().position(known).unwrap_or_else(|| {
        tracks.push(PaintTrack {
            node,
            part,
            keys: Vec::new(),
        });
        tracks.len() - 1
    });
    let keys = &mut tracks[index].keys;
    match keys.binary_search_by_key(&key.time_ms, |existing| existing.time_ms) {
        Ok(found) => keys[found] = key,
        Err(at) => keys.insert(at, key),
    }
}

/// Remove a keyframe, and the track if it was the last one. Returns whether
/// it was there.
pub(crate) fn remove_key(
    tracks: &mut Vec<PaintTrack>,
    node: NodeId,
    part: PaintPart,
    time_ms: u32,
) -> bool {
    let known = |track: &PaintTrack| track.node == node && track.part == part;
    let Some(index) = tracks.iter().position(known) else {
        return false;
    };
    let keys = &mut tracks[index].keys;
    let before = keys.len();
    keys.retain(|key| key.time_ms != time_ms);
    let found = keys.len() < before;
    if keys.is_empty() {
        tracks.remove(index);
    }
    found
}

/// Give a layer its route, or straight lines again.
pub(crate) fn set_route(routes: &mut Vec<Route>, mut route: Route) {
    (route.bends).retain(|bend| bend.before != (0.0, 0.0) || bend.after != (0.0, 0.0));
    route.bends.sort_by_key(|bend| bend.time_ms);
    routes.retain(|other| other.node != route.node);
    if !route.is_plain() {
        routes.push(route);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Document, Keyframe, NodeKind, Operation, PageId, Rect};

    fn track(property: Property, values: &[(u32, f64)]) -> Track {
        Track {
            node: NodeId(1),
            property,
            keys: (values.iter())
                .map(|(time_ms, value)| Keyframe {
                    time_ms: *time_ms,
                    value: *value,
                    easing: Easing::Linear,
                })
                .collect(),
        }
    }

    fn made(more: Vec<Operation>) -> Document {
        let mut operations = vec![Operation::AddNode {
            page: PageId(1),
            parent: None,
            name: "Box".into(),
            kind: NodeKind::Rectangle { corner_radius: 0.0 },
            bounds: Rect::new(0.0, 0.0, 10.0, 10.0),
            fill: Some(Color::rgb(0, 0, 0)),
        }];
        operations.extend(more);
        Document::empty("t").transact(&operations).expect("valid").0
    }

    fn key(property: Property, time_ms: u32, value: f64) -> Operation {
        Operation::SetKeyframe {
            page: PageId(1),
            node: NodeId(1),
            property,
            time_ms,
            value,
            easing: Easing::Linear,
        }
    }

    fn painted(time_ms: u32, value: PaintValue) -> Operation {
        Operation::SetPaintKeyframe {
            page: PageId(1),
            sequence: None,
            node: NodeId(1),
            time_ms,
            value,
            easing: Easing::Linear,
        }
    }

    #[test]
    fn fills_strokes_effects_and_corners_change_with_time() {
        let fill = |r| PaintValue::Fill {
            color: Some(Color::rgb(r, 0, 0)),
            gradient: None,
        };
        let line = |width| PaintValue::Stroke {
            stroke: Some(Stroke {
                width,
                color: Color::rgb(0, 0, 0),
                align: Default::default(),
                sides: Default::default(),
            }),
        };
        let shadow = |blur| PaintValue::Effects {
            effects: vec![Effect {
                blur,
                ..Effect::new(crate::EffectKind::DropShadow)
            }],
        };
        let document = made(vec![
            painted(0, fill(0)),
            painted(1000, fill(200)),
            painted(0, line(2.0)),
            painted(1000, line(6.0)),
            painted(0, shadow(0.0)),
            painted(1000, shadow(20.0)),
            key(Property::Radius, 0, 0.0),
            key(Property::Radius, 1000, 5.0),
        ]);
        let page = document.pages[0].at_time(500);
        let node = page.node(NodeId(1)).unwrap();
        assert_eq!(node.fill, Some(Color::rgb(100, 0, 0)));
        assert_eq!(node.stroke.unwrap().width, 4.0);
        assert_eq!(node.effects[0].blur, 10.0);
        assert_eq!(node.kind.corner_radius(), Some(2.5));
        // And the last key goes with its track.
        let remove = |time_ms| Operation::RemovePaintKeyframe {
            page: PageId(1),
            sequence: None,
            node: NodeId(1),
            part: PaintPart::Fill,
            time_ms,
        };
        let (document, _) = document.transact(&[remove(0), remove(1000)]).unwrap();
        assert_eq!(document.pages[0].animation.paint_tracks.len(), 2);
        assert!(document.transact(&[remove(0)]).is_err());
    }

    #[test]
    fn a_route_goes_along_the_curve_at_an_even_pace() {
        let (x, y) = (
            track(Property::X, &[(0, 0.0), (1000, 100.0)]),
            track(Property::Y, &[(0, 0.0), (1000, 0.0)]),
        );
        let route = Route {
            node: NodeId(1),
            bends: vec![
                Bend {
                    time_ms: 0,
                    after: (0.0, 80.0),
                    ..Default::default()
                },
                Bend {
                    time_ms: 1000,
                    before: (0.0, 80.0),
                    ..Default::default()
                },
            ],
            faces: false,
        };
        let leg = legs(&x, &y, Some(&route))[0];
        assert!(leg.bent && !legs(&x, &y, None)[0].bent);
        let (middle, angle) = leg.along(0.5);
        assert!((middle.0 - 50.0).abs() < 0.1 && (middle.1 - 60.0).abs() < 0.1);
        assert!(angle.unwrap().abs() < 2.0);
        let step = |at: f64| {
            let (a, b) = (leg.along(at).0, leg.along(at + 0.05).0);
            (a.0 - b.0).hypot(a.1 - b.1)
        };
        for index in 1..18 {
            assert!((step(f64::from(index) / 20.0) - step(0.0)).abs() < 0.4);
        }
        // A curve that goes past the end follows the line it had.
        assert!(leg.along(1.1).0.1 < 0.0);
    }

    #[test]
    fn a_layer_follows_its_route_and_faces_it() {
        let bend = |time_ms, before, after| Bend {
            time_ms,
            before,
            after,
        };
        let route = |bends, faces| Operation::SetRoute {
            page: PageId(1),
            sequence: None,
            node: NodeId(1),
            bends,
            faces,
        };
        let document = made(vec![
            key(Property::X, 0, 0.0),
            key(Property::Y, 0, 0.0),
            key(Property::X, 1000, 100.0),
            key(Property::Y, 1000, 0.0),
            route(
                vec![
                    bend(0, (0.0, 0.0), (0.0, 80.0)),
                    bend(1000, (0.0, 80.0), (0.0, 0.0)),
                ],
                true,
            ),
        ]);
        let at = |document: &Document, time| {
            let node = document.pages[0].at_time(time);
            let node = node.node(NodeId(1)).unwrap();
            (node.bounds.x, node.bounds.y, node.rotation)
        };
        let (x, y, turn) = at(&document, 0);
        assert!((x, y) == (0.0, 0.0) && (turn - 90.0).abs() < 5.0);
        assert!((at(&document, 500).1 - 60.0).abs() < 0.1);
        // Once there it stays, facing where it came.
        let (x, y, turn) = at(&document, 1500);
        assert!((x, y) == (100.0, 0.0) && (turn + 90.0).abs() < 5.0);
        // Without the place there is nothing to bend.
        let gone = |property| Operation::RemoveKeyframe {
            page: PageId(1),
            node: NodeId(1),
            property,
            time_ms: 1000,
        };
        let (shorter, _) = (document.transact(&[gone(Property::X), gone(Property::Y)])).unwrap();
        assert_eq!(shorter.pages[0].animation.routes[0].bends.len(), 1);
        let (straight, _) = document.transact(&[route(Vec::new(), false)]).unwrap();
        assert!(straight.pages[0].animation.routes.is_empty());
        assert_eq!(at(&straight, 500), (50.0, 0.0, 0.0));
    }

    #[test]
    fn a_place_in_the_middle_leaves_the_curve_as_it_was() {
        let leg = Leg {
            times: (0, 1000),
            points: [(0.0, 0.0), (0.0, 60.0), (80.0, 90.0), (100.0, 0.0)],
            bent: true,
            easing: Easing::EaseIn,
        };
        let [after, before, next, last] = leg.split(600);
        let at = leg.point(leg.part_at(600));
        let seen = leg.along(Easing::EaseIn.progress(0.6)).0;
        assert!((at.0 - seen.0).hypot(at.1 - seen.1) < 0.1);
        let plus = |a: (f64, f64), b: (f64, f64)| (a.0 + b.0, a.1 + b.1);
        let second = Leg {
            points: [at, plus(at, next), plus((100.0, 0.0), last), (100.0, 0.0)],
            ..leg
        };
        let t = leg.part_at(600);
        let (a, b) = (second.point(0.5), leg.point(t + (1.0 - t) / 2.0));
        assert!((a.0 - b.0).hypot(a.1 - b.1) < 1.0e-9);
        assert!(after.1 > 0.0 && before.0 < 0.0);
    }

    #[test]
    fn values_out_of_the_limits_are_refused() {
        let document = made(Vec::new());
        let wrong = painted(
            0,
            PaintValue::Stroke {
                stroke: Some(Stroke {
                    width: f64::NAN,
                    color: Color::rgb(0, 0, 0),
                    align: Default::default(),
                    sides: Default::default(),
                }),
            },
        );
        assert!(document.transact(&[wrong]).is_err());
        let far = Operation::SetRoute {
            page: PageId(1),
            sequence: None,
            node: NodeId(1),
            bends: vec![Bend {
                time_ms: 0,
                before: (0.0, 0.0),
                after: (f64::INFINITY, 0.0),
            }],
            faces: false,
        };
        assert!(document.transact(&[far]).is_err());
    }
}
