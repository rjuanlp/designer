//! Resizing layers by their handles and lining them up with others while they
//! are dragged, without interface.
//!
//! Everything is worked out in page coordinates.
use std::collections::HashSet;

use designer_core::{Node, NodeId, NodeKind, NodeLayout, Operation, Page, Rect, SharedNode};

use crate::inspector::{self, Field};

/// How far outside a selection its edges can be grabbed, in screen pixels.
const REACH: f64 = 6.0;
/// How far inside, unless the selection is small.
const REACH_INSIDE: f64 = 4.0;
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
/// gives them, with their place on the page.
fn placed<'a>(page: &'a Page, chosen: &HashSet<NodeId>) -> Vec<(&'a Node, Rect)> {
    fn walk<'a>(
        nodes: &'a [SharedNode],
        origin: (f64, f64),
        chosen: &HashSet<NodeId>,
        found: &mut Vec<(&'a Node, Rect)>,
    ) {
        for node in nodes.iter().filter(|node| !node.locked) {
            let at = node.bounds.translated(origin.0, origin.1);
            if !chosen.contains(&node.id) {
                walk(&node.children, (at.x, at.y), chosen, found);
            } else if !inspector::is_copy(node) {
                found.push((node, at));
            }
        }
    }
    let mut found = Vec::new();
    walk(&page.nodes, (0.0, 0.0), chosen, &mut found);
    found
}

/// The rectangle around the chosen layers that can be moved or resized.
pub(crate) fn area(page: &Page, chosen: &HashSet<NodeId>) -> Option<Rect> {
    let rects = placed(page, chosen).into_iter().map(|(_, at)| at);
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

/// The operations that stretch the chosen layers as `from` becomes `to`.
pub(crate) fn resize(
    page: &Page,
    chosen: &HashSet<NodeId>,
    from: Rect,
    to: Rect,
) -> Vec<Operation> {
    let scale = |old: f64, new: f64| if old > 0.0 { new / old } else { 1.0 };
    let (across, down) = (scale(from.width, to.width), scale(from.height, to.height));
    let mut operations = Vec::new();
    for (node, at) in placed(page, chosen) {
        let mut bounds = node.bounds.translated(
            to.x + (at.x - from.x) * across - at.x,
            to.y + (at.y - from.y) * down - at.y,
        );
        bounds.width *= across;
        bounds.height *= down;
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
        let Some((first, at)) = placed(page, chosen).into_iter().next() else {
            return Self::default();
        };
        let origin = (at.x - first.bounds.x, at.y - first.bounds.y);
        let parent = inspector::parent_of(page, first.id);
        let beside = parent.map_or(&page.nodes[..], |parent| &parent.children[..]);
        let around = parent
            .filter(|parent| matches!(parent.kind, NodeKind::Frame { .. }))
            .map(|parent| {
                Rect::new(
                    origin.0,
                    origin.1,
                    parent.bounds.width,
                    parent.bounds.height,
                )
            });
        let mut magnets = Self::default();
        let rects = beside
            .iter()
            .filter(|node| node.visible && !chosen.contains(&node.id))
            .map(|node| node.bounds.translated(origin.0, origin.1));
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
        let (doc, _) = doc.transact(&resize(page, &chosen, from, to)).unwrap();
        let page = doc.page(PAGE).unwrap();
        let bounds = |id| page.node(NodeId(id)).unwrap().bounds;
        assert_eq!(bounds(2), Rect::new(10.0, 20.0, 80.0, 30.0));
        assert_eq!(bounds(3), Rect::new(390.0, 100.0, 120.0, 30.0));
        assert_eq!(area(page, &chosen), Some(to));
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
