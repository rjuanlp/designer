//! Resizing layers by their handles and lining them up with others while they
//! are dragged, without interface.
//!
//! Everything is worked out in page coordinates.
use std::collections::HashSet;

use designer_core::{
    Node, NodeId, NodeKind, NodeLayout, Operation, Page, Placement, Rect, SharedNode, Turn,
};

use crate::inspector::{self, Field};

/// How far outside a selection its edges can be grabbed, in screen pixels.
const REACH: f64 = 6.0;
/// How far inside, unless the selection is small.
const REACH_INSIDE: f64 = 4.0;
/// How far from a corner a selection can be grabbed to turn it.
const REACH_TURN: f64 = 20.0;
/// How close to an eighth of a turn it stops there, in degrees.
const REACH_EIGHTH: f64 = 3.0;
/// How close two edges count as lined up.
const SAME: f64 = 0.01;

/// The part of a selection being dragged to resize it: on each axis, -1 is
/// the start, 1 the end and 0 neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Handle {
    pub(crate) x: i8,
    pub(crate) y: i8,
}

/// The handle at a point, for a selection given in the same screen pixels.
pub(crate) fn handle_at(area: Rect, x: f64, y: f64) -> Option<Handle> {
    let near = |at: f64, start: f64, size: f64| {
        // A small selection keeps an inside to move it by.
        let inside = REACH_INSIDE.min(size / 4.0);
        let (from_start, from_end) = (at - start, at - start - size);
        if from_start < -REACH || from_end > REACH {
            None
        } else if from_start <= inside {
            Some(-1)
        } else if from_end >= -inside {
            Some(1)
        } else {
            Some(0)
        }
    };
    let handle = Handle {
        x: near(x, area.x, area.width)?,
        y: near(y, area.y, area.height)?,
    };
    (handle.x != 0 || handle.y != 0).then_some(handle)
}

/// The chosen layers that can be moved or resized, as [`crate::layers::roots`]
/// gives them, with where what holds each one is.
fn placed<'a>(page: &'a Page, chosen: &HashSet<NodeId>) -> Vec<(&'a Node, Placement)> {
    fn walk<'a>(
        nodes: &'a [SharedNode],
        parent: Placement,
        chosen: &HashSet<NodeId>,
        found: &mut Vec<(&'a Node, Placement)>,
    ) {
        for node in nodes.iter().filter(|node| !node.locked) {
            if !chosen.contains(&node.id) {
                walk(&node.children, parent.child(node), chosen, found);
            } else if !inspector::is_copy(node) {
                found.push((node, parent));
            }
        }
    }
    let mut found = Vec::new();
    walk(&page.nodes, Placement::PAGE, chosen, &mut found);
    found
}

/// The bounds of a layer once it moves by a distance of the page.
pub(crate) fn moved(page: &Page, node: &Node, dx: f64, dy: f64) -> Rect {
    let parent = page.placement(node.id).map(|at| at.angle - node.rotation);
    let straight = Turn::about(-parent.unwrap_or_default(), (0.0, 0.0));
    let (dx, dy) = straight.along((dx, dy));
    node.bounds.translated(dx, dy)
}

/// What the handles go around: a layer alone, turned as it is, or the straight
/// rectangle around several.
pub(crate) fn frame(page: &Page, chosen: &HashSet<NodeId>) -> Option<Placement> {
    if let [(node, parent)] = placed(page, chosen)[..] {
        return Some(parent.child(node));
    }
    let area = area(page, chosen)?;
    Some(Placement { area, angle: 0.0 })
}

/// Whether a point is by a corner, out of the selection and of its handles, all
/// in the same screen pixels.
pub(crate) fn turns_at(area: Rect, x: f64, y: f64) -> bool {
    let out = |at: f64, start: f64, size: f64| at < start - REACH || at > start + size + REACH;
    let near = |at: f64, start: f64, size: f64| {
        (at - start).abs().min((at - start - size).abs()) <= REACH_TURN
    };
    (out(x, area.x, area.width) || out(y, area.y, area.height))
        && near(x, area.x, area.width)
        && near(y, area.y, area.height)
}

/// How many degrees something turned `angle` turns when the pointer goes from a
/// point to another around `center`. It stops at whole degrees, and easily at
/// eighths of a turn; by `steps` it only stops at the marks of the dial.
pub(crate) fn aimed(
    angle: f64,
    center: (f64, f64),
    from: (f64, f64),
    to: (f64, f64),
    steps: bool,
    free: bool,
) -> f64 {
    let toward = |(x, y): (f64, f64)| (y - center.1).atan2(x - center.0).to_degrees();
    let wanted = angle + designer_core::turn::upright(toward(to) - toward(from));
    let by = |step: f64| (wanted / step).round() * step;
    let stopped = if steps {
        by(designer_render::document::DIAL_STEP)
    } else if free {
        (wanted * 10.0).round() / 10.0
    } else if (by(45.0) - wanted).abs() <= REACH_EIGHTH {
        by(45.0)
    } else {
        wanted.round()
    };
    stopped - angle
}

/// The operations that turn the chosen layers together around a point.
pub(crate) fn turn(
    page: &Page,
    chosen: &HashSet<NodeId>,
    center: (f64, f64),
    degrees: f64,
) -> Vec<Operation> {
    let turn = Turn::about(degrees, center);
    let layers = placed(page, chosen);
    let alone = layers.len() == 1;
    let mut operations = Vec::new();
    for (node, parent) in layers {
        let rotation = designer_core::turn::upright(node.rotation + degrees);
        // What typing would leave.
        let rotation = (rotation * 100.0).round() / 100.0;
        if !alone {
            let at = parent.child(node);
            let (bounds, _) = parent.relative(Placement {
                area: turn.carried(at.area),
                angle: at.angle + degrees,
            });
            operations.push(Operation::SetBounds {
                page: page.id,
                node: node.id,
                bounds,
            });
        }
        operations.push(Operation::SetRotation {
            page: page.id,
            node: node.id,
            rotation,
        });
    }
    operations
}

/// The rectangle around the chosen layers that can be moved or resized.
pub(crate) fn area(page: &Page, chosen: &HashSet<NodeId>) -> Option<Rect> {
    let rects =
        (placed(page, chosen).into_iter()).map(|(node, parent)| parent.child(node).around());
    rects.reduce(|a, b| {
        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
        let right = (a.x + a.width).max(b.x + b.width);
        let bottom = (a.y + a.height).max(b.y + b.height);
        Rect::new(x, y, right - x, bottom - y)
    })
}

/// A rectangle after dragging a handle until the edges it holds are at `x`
/// and `y`. `keep` holds the proportions and `center` the center. It never
/// gets smaller than one unit nor turns over.
pub(crate) fn resized(
    area: Rect,
    handle: Handle,
    (x, y): (f64, f64),
    keep: bool,
    center: bool,
) -> Rect {
    let size = |side: i8, start: f64, size: f64, edge: f64| {
        let new = match side {
            1 => edge - start,
            -1 => start + size - edge,
            _ => return size,
        };
        let new = if center { 2.0 * new - size } else { new };
        new.max(1.0)
    };
    let mut width = size(handle.x, area.x, area.width, x);
    let mut height = size(handle.y, area.y, area.height, y);
    if keep && area.width > 0.0 && area.height > 0.0 {
        let (across, down) = (width / area.width, height / area.height);
        let scale = match (handle.x, handle.y) {
            (_, 0) => across,
            (0, _) => down,
            _ if (across - 1.0).abs() >= (down - 1.0).abs() => across,
            _ => down,
        };
        let scale = scale.max(1.0 / area.width.min(area.height).max(1.0));
        (width, height) = (area.width * scale, area.height * scale);
    }
    let place = |side: i8, start: f64, old: f64, new: f64| {
        if center || side == 0 {
            start + (old - new) / 2.0
        } else if side == 1 {
            start
        } else {
            start + old - new
        }
    };
    Rect::new(
        place(handle.x, area.x, area.width, width),
        place(handle.y, area.y, area.height, height),
        width,
        height,
    )
}

/// The other side of a layer whose width or height was typed, so that it keeps
/// the proportions it had. Nothing if the layer had no size to keep.
pub(crate) fn other_side(field: Field, before: Rect, after: Rect) -> Option<(Field, f64)> {
    let (field, side, old, new) = match field {
        Field::Width => (Field::Height, before.height, before.width, after.width),
        Field::Height => (Field::Width, before.width, before.height, after.height),
        _ => return None,
    };
    (old > 0.0).then(|| (field, (side * new / old * 100.0).round() / 100.0))
}

/// The operations that stretch the chosen layers as `from` becomes `to`, both
/// before they turn as what holds the handles.
pub(crate) fn resize(
    page: &Page,
    chosen: &HashSet<NodeId>,
    from: Placement,
    to: Rect,
) -> Vec<Operation> {
    let (turn, angle, from) = (from.turn(), from.angle, from.area);
    let scale = |old: f64, new: f64| if old > 0.0 { new / old } else { 1.0 };
    let (across, down) = (scale(from.width, to.width), scale(from.height, to.height));
    let mut operations = Vec::new();
    for (node, parent) in placed(page, chosen) {
        let place = parent.child(node);
        // The layer as the handles see it, if it is as turned as they are.
        let at = turn.undo().carried(place.area);
        let own = Turn::about(place.angle - angle, (0.0, 0.0));
        let stretch = |side: (f64, f64)| {
            let (x, y) = own.along(side);
            (x * across).hypot(y * down)
        };
        let bounds = if own.is_none() {
            let area = Rect::new(
                to.x + (at.x - from.x) * across,
                to.y + (at.y - from.y) * down,
                at.width * across,
                at.height * down,
            );
            if place.angle == 0.0 && parent.angle == 0.0 {
                area.translated(-parent.area.x, -parent.area.y)
            } else {
                let area = turn.carried(area);
                parent.relative(Placement { area, ..place }).0
            }
        } else {
            let (x, y) = at.center();
            let (width, height) = (
                at.width * stretch((1.0, 0.0)),
                at.height * stretch((0.0, 1.0)),
            );
            let area = Rect::new(
                to.x + (x - from.x) * across - width / 2.0,
                to.y + (y - from.y) * down - height / 2.0,
                width,
                height,
            );
            let area = turn.carried(area);
            parent.relative(Placement { area, ..place }).0
        };
        if bounds == node.bounds {
            continue;
        }
        let (wider, taller) = (across != 1.0, down != 1.0);
        // The size given by hand wins over the one a layout works out.
        let layout = fixed(node.layout, wider, taller);
        if layout != node.layout {
            operations.push(Operation::SetLayout {
                page: page.id,
                node: node.id,
                layout,
            });
        }
        let field = if taller { Field::Height } else { Field::Width };
        if wider || taller {
            operations.extend(inspector::resize_sizing(page, node.id, field));
        }
        operations.push(Operation::SetBounds {
            page: page.id,
            node: node.id,
            bounds,
        });
    }
    operations
}

/// A layout that leaves the size of the layer alone on the given axes.
fn fixed(mut layout: NodeLayout, width: bool, height: bool) -> NodeLayout {
    layout.fill_width &= !width;
    layout.fill_height &= !height;
    if let Some(auto) = &mut layout.auto {
        auto.hug_width &= !width;
        auto.hug_height &= !height;
    }
    layout
}

/// An edge or center to line up with, and how far it runs across.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Line {
    at: f64,
    from: f64,
    to: f64,
}

/// A line shown while something is lined up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Guide {
    /// Whether it goes down the page, at a horizontal position.
    pub(crate) vertical: bool,
    /// Position across the line.
    pub(crate) at: f64,
    /// Ends of the line.
    pub(crate) from: f64,
    /// See [`Self::from`].
    pub(crate) to: f64,
    /// Empty stretch between what moves and the nearest layer on the line.
    pub(crate) gap: Option<(f64, f64)>,
}

/// What dragged layers line up with: the layers beside them and the frame
/// around. Gathered once, when a drag starts.
#[derive(Default)]
pub(crate) struct Magnets {
    across: Vec<Line>,
    down: Vec<Line>,
}

impl Magnets {
    pub(crate) fn new(page: &Page, chosen: &HashSet<NodeId>) -> Self {
        let Some((first, around_it)) = placed(page, chosen).into_iter().next() else {
            return Self::default();
        };
        let parent = inspector::parent_of(page, first.id);
        let beside = parent.map_or(&page.nodes[..], |parent| &parent.children[..]);
        let around = parent
            .filter(|parent| matches!(parent.kind, NodeKind::Frame { .. }))
            .map(|_| around_it.around());
        let mut magnets = Self::default();
        let rects = beside
            .iter()
            .filter(|node| node.visible && !chosen.contains(&node.id))
            .map(|node| around_it.child(node).around());
        for r in rects.chain(around) {
            for part in [0.0, 0.5, 1.0] {
                magnets.across.push(Line {
                    at: r.x + r.width * part,
                    from: r.y,
                    to: r.y + r.height,
                });
                magnets.down.push(Line {
                    at: r.y + r.height * part,
                    from: r.x,
                    to: r.x + r.width,
                });
            }
        }
        for lines in [&mut magnets.across, &mut magnets.down] {
            lines.sort_by(|a, b| a.at.total_cmp(&b.at));
        }
        magnets
    }

    /// How far to move a rectangle so that it lines up with something closer
    /// than `reach`.
    pub(crate) fn pull(&self, area: Rect, reach: f64) -> (f64, f64) {
        let pull = |lines: &[Line], start: f64, size: f64| {
            [start, start + size / 2.0, start + size]
                .into_iter()
                .filter_map(|at| Some(nearest(lines, at, reach)? - at))
                .min_by(|a, b| a.abs().total_cmp(&b.abs()))
                .unwrap_or(0.0)
        };
        (
            pull(&self.across, area.x, area.width),
            pull(&self.down, area.y, area.height),
        )
    }

    /// The place for a dragged edge: what it lines up with, or where it is.
    pub(crate) fn edge(&self, (x, y): (f64, f64), reach: f64) -> (f64, f64) {
        (
            nearest(&self.across, x, reach).unwrap_or(x),
            nearest(&self.down, y, reach).unwrap_or(y),
        )
    }

    /// The lines that a rectangle is on. While resizing, only those of the
    /// edges that move.
    pub(crate) fn guides(&self, area: Rect, handle: Option<Handle>) -> Vec<Guide> {
        let mut guides = Vec::new();
        for vertical in [true, false] {
            let (lines, side, start, size, from, to) = if vertical {
                let end = area.y + area.height;
                let side = handle.map(|handle| handle.x);
                (&self.across, side, area.x, area.width, area.y, end)
            } else {
                let end = area.x + area.width;
                let side = handle.map(|handle| handle.y);
                (&self.down, side, area.y, area.height, area.x, end)
            };
            let parts: &[f64] = match side {
                None => &[0.5, 0.0, 1.0],
                Some(-1) => &[0.0],
                Some(1) => &[1.0],
                Some(_) => &[],
            };
            let mut measured = None;
            for part in parts {
                let at = start + size * part;
                let first = lines.partition_point(|line| line.at < at - SAME);
                let on = lines[first..].iter().take_while(|l| l.at <= at + SAME);
                let mut guide = Guide {
                    vertical,
                    at,
                    from,
                    to,
                    gap: None,
                };
                let mut found = false;
                for line in on {
                    found = true;
                    guide.from = guide.from.min(line.from);
                    guide.to = guide.to.max(line.to);
                    let gap = if line.to < from {
                        (line.to, from)
                    } else if line.from > to {
                        (to, line.from)
                    } else {
                        continue;
                    };
                    if guide.gap.is_none_or(|(a, b)| gap.1 - gap.0 < b - a) {
                        guide.gap = Some(gap);
                    }
                }
                if found {
                    // The same distance is said once.
                    if guide.gap.is_some() && guide.gap == measured {
                        guide.gap = None;
                    } else if measured.is_none() {
                        measured = guide.gap;
                    }
                    guides.push(guide);
                }
            }
        }
        guides
    }
}

/// The position closest to `at` among sorted lines, if within `reach`.
fn nearest(lines: &[Line], at: f64, reach: f64) -> Option<f64> {
    let next = lines.partition_point(|line| line.at < at);
    [next.checked_sub(1), Some(next)]
        .into_iter()
        .flatten()
        .filter_map(|index| Some(lines.get(index)?.at))
        .filter(|line| (line - at).abs() <= reach)
        .min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use designer_core::{Document, PageId};

    const PAGE: PageId = PageId(1);
    const CORNER: Handle = Handle { x: 1, y: 1 };

    fn add(parent: Option<u64>, frame: bool, bounds: Rect) -> Operation {
        Operation::AddNode {
            page: PAGE,
            parent: parent.map(NodeId),
            name: "n".into(),
            kind: if frame {
                NodeKind::Frame {
                    clips_content: true,
                    corner_radius: 0.0,
                }
            } else {
                NodeKind::Rectangle { corner_radius: 0.0 }
            },
            bounds,
            fill: None,
        }
    }

    /// Frame 1 at (100, 50) with rectangles 2 and 3 inside.
    fn document() -> Document {
        let operations = [
            add(None, true, Rect::new(100.0, 50.0, 400.0, 300.0)),
            add(Some(1), false, Rect::new(10.0, 20.0, 40.0, 30.0)),
            add(Some(1), false, Rect::new(200.0, 100.0, 60.0, 30.0)),
        ];
        Document::empty("d").transact(&operations).unwrap().0
    }

    fn set(ids: &[u64]) -> HashSet<NodeId> {
        ids.iter().copied().map(NodeId).collect()
    }

    #[test]
    fn handles_are_at_the_edges_and_a_small_layer_can_still_be_moved() {
        let area = Rect::new(100.0, 100.0, 200.0, 100.0);
        let at = |x, y| handle_at(area, x, y).map(|h| (h.x, h.y));
        assert_eq!(at(100.0, 100.0), Some((-1, -1)));
        assert_eq!(at(304.0, 203.0), Some((1, 1)));
        assert_eq!(at(200.0, 98.0), Some((0, -1)));
        assert_eq!(at(298.0, 150.0), Some((1, 0)));
        assert_eq!(at(200.0, 150.0), None);
        assert_eq!(at(320.0, 150.0), None);
        let small = Rect::new(0.0, 0.0, 8.0, 8.0);
        assert_eq!(handle_at(small, 4.0, 4.0), None);
    }

    #[test]
    fn a_handle_moves_its_edges_and_nothing_turns_over() {
        let area = Rect::new(10.0, 10.0, 100.0, 50.0);
        let to = |handle, edge, keep, center| resized(area, handle, edge, keep, center);
        assert_eq!(
            to(CORNER, (130.0, 80.0), false, false),
            Rect::new(10.0, 10.0, 120.0, 70.0)
        );
        let start = Handle { x: -1, y: 0 };
        assert_eq!(
            to(start, (30.0, 0.0), false, false),
            Rect::new(30.0, 10.0, 80.0, 50.0)
        );
        assert_eq!(
            to(start, (500.0, 0.0), false, false),
            Rect::new(109.0, 10.0, 1.0, 50.0)
        );
        // Proportions, and from the center.
        assert_eq!(
            to(CORNER, (210.0, 65.0), true, false),
            Rect::new(10.0, 10.0, 200.0, 100.0)
        );
        assert_eq!(
            to(CORNER, (120.0, 70.0), false, true),
            Rect::new(0.0, 0.0, 120.0, 70.0)
        );
    }

    #[test]
    fn several_layers_stretch_together_keeping_their_places() {
        let doc = document();
        let page = doc.page(PAGE).unwrap();
        let chosen = set(&[2, 3]);
        let from = area(page, &chosen).unwrap();
        assert_eq!(from, Rect::new(110.0, 70.0, 250.0, 110.0));
        let mut to = from;
        to.width *= 2.0;
        let around = Placement {
            area: from,
            angle: 0.0,
        };
        let (doc, _) = doc.transact(&resize(page, &chosen, around, to)).unwrap();
        let page = doc.page(PAGE).unwrap();
        let bounds = |id| page.node(NodeId(id)).unwrap().bounds;
        assert_eq!(bounds(2), Rect::new(10.0, 20.0, 80.0, 30.0));
        assert_eq!(bounds(3), Rect::new(390.0, 100.0, 120.0, 30.0));
        assert_eq!(area(page, &chosen), Some(to));
    }

    /// The same document with the frame and one of its layers turned.
    fn askew() -> Document {
        let turn = |node, rotation| Operation::SetRotation {
            page: PAGE,
            node: NodeId(node),
            rotation,
        };
        document()
            .transact(&[turn(1, 30.0), turn(2, 20.0)])
            .unwrap()
            .0
    }

    fn near(a: Rect, b: Rect) -> bool {
        [a.x - b.x, a.y - b.y, a.width - b.width, a.height - b.height]
            .iter()
            .all(|off| off.abs() < 1e-6)
    }

    #[test]
    fn a_turned_layer_is_stretched_along_its_own_sides() {
        let doc = askew();
        let page = doc.page(PAGE).unwrap();
        let chosen = set(&[2]);
        let from = frame(page, &chosen).unwrap();
        assert_eq!(from.angle, 50.0);
        let mut to = from.area;
        to.width += 60.0;
        let corner = |place: Placement| place.turn().apply((place.area.x, place.area.y));
        let (after, _) = doc.transact(&resize(page, &chosen, from, to)).unwrap();
        let after = after.page(PAGE).unwrap();
        let now = frame(after, &chosen).unwrap();
        assert!((now.area.width - to.width).abs() < 1e-6);
        assert!((now.area.height - to.height).abs() < 1e-6);
        // The side that was not dragged does not move.
        let (a, b) = (corner(from), corner(now));
        assert!((a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6);
    }

    #[test]
    fn layers_move_as_far_as_the_pointer_in_a_turned_frame() {
        let doc = askew();
        let page = doc.page(PAGE).unwrap();
        let node = page.node(NodeId(2)).unwrap();
        let bounds = moved(page, node, 12.0, -7.0);
        let before = page.placement(NodeId(2)).unwrap();
        let step = Operation::SetBounds {
            page: PAGE,
            node: NodeId(2),
            bounds,
        };
        let (after, _) = doc.transact(&[step]).unwrap();
        let after = after.page(PAGE).unwrap().placement(NodeId(2)).unwrap();
        assert!(near(after.area, before.area.translated(12.0, -7.0)));
    }

    #[test]
    fn several_layers_turn_together_and_back() {
        let doc = askew();
        let page = doc.page(PAGE).unwrap();
        let chosen = set(&[2, 3]);
        let center = frame(page, &chosen).unwrap().area.center();
        let (after, _) = doc.transact(&turn(page, &chosen, center, 90.0)).unwrap();
        let turned = after.page(PAGE).unwrap();
        let place = |page: &Page, id| page.placement(NodeId(id)).unwrap();
        for id in [2, 3] {
            let (a, b) = (place(page, id), place(turned, id));
            assert!((b.angle - a.angle - 90.0).abs() < 1e-6);
            let quarter = Turn::about(90.0, center);
            assert!(near(b.area, quarter.carried(a.area)));
        }
        let (back, _) = after
            .transact(&turn(turned, &chosen, center, -90.0))
            .unwrap();
        let back = back.page(PAGE).unwrap();
        for id in [2, 3] {
            assert!(near(place(back, id).area, place(page, id).area));
        }
    }

    #[test]
    fn a_turn_stops_at_whole_degrees_marks_and_eighths() {
        let to = |degrees: f64| {
            let (sin, cos) = degrees.to_radians().sin_cos();
            (100.0 * cos, 100.0 * sin)
        };
        let by = |angle, degrees, steps, free| {
            aimed(angle, (0.0, 0.0), to(0.0), to(degrees), steps, free)
        };
        assert_eq!(by(0.0, 20.3, false, false), 20.0);
        assert_eq!(by(0.0, 43.0, false, false), 45.0);
        assert_eq!(by(0.0, 43.0, false, true), 43.0);
        assert_eq!(by(0.0, 20.0, true, false), 15.0);
        // The marks are those of the angle it ends with.
        assert_eq!(by(10.0, 22.0, true, false), 20.0);
        assert_eq!(by(0.0, -91.0, false, false), -90.0);
    }

    #[test]
    fn a_selection_is_turned_from_outside_its_corners() {
        let area = Rect::new(100.0, 100.0, 200.0, 80.0);
        assert!(turns_at(area, 88.0, 88.0));
        assert!(turns_at(area, 312.0, 190.0));
        assert!(!turns_at(area, 100.0, 100.0));
        assert!(!turns_at(area, 120.0, 120.0));
        assert!(!turns_at(area, 200.0, 88.0));
        assert!(!turns_at(area, 60.0, 60.0));
    }

    #[test]
    fn typing_one_side_works_out_the_other() {
        let before = Rect::new(5.0, 5.0, 200.0, 100.0);
        let wide = Rect::new(5.0, 5.0, 300.0, 100.0);
        assert_eq!(
            other_side(Field::Width, before, wide),
            Some((Field::Height, 150.0))
        );
        let tall = Rect::new(5.0, 5.0, 200.0, 33.0);
        assert_eq!(
            other_side(Field::Height, before, tall),
            Some((Field::Width, 66.0))
        );
        // Moving it is not resizing it.
        assert_eq!(other_side(Field::X, before, wide), None);
        let flat = Rect::new(0.0, 0.0, 0.0, 100.0);
        assert_eq!(other_side(Field::Width, flat, wide), None);
    }

    #[test]
    fn dragged_layers_line_up_with_others_and_show_the_distance() {
        let doc = document();
        let page = doc.page(PAGE).unwrap();
        let magnets = Magnets::new(page, &set(&[2]));
        // Its left edge is near the one of layer 3, at 300.
        let near = Rect::new(303.0, 70.0, 40.0, 30.0);
        assert_eq!(magnets.pull(near, 5.0), (-3.0, 0.0));
        assert_eq!(magnets.pull(near, 1.0), (0.0, 0.0));
        let guides = magnets.guides(near.translated(-3.0, 0.0), None);
        assert_eq!(
            guides,
            [Guide {
                vertical: true,
                at: 300.0,
                from: 50.0,
                to: 350.0,
                gap: Some((100.0, 150.0)),
            }]
        );
        // The center of the frame counts too.
        assert_eq!(magnets.edge((298.0, 0.0), 5.0).0, 300.0);
        // While resizing, only the edge that moves.
        let start = Handle { x: 1, y: 0 };
        assert!(
            magnets
                .guides(near.translated(-3.0, 0.0), Some(start))
                .is_empty()
        );
    }
}
