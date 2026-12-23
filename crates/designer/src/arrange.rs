//! Lining up several layers and spacing them evenly.
//!
//! Everything is worked out in page coordinates, so layers of different
//! containers can be arranged together.
use std::collections::HashSet;

use designer_core::{Node, NodeId, NodeKind, Operation, Page, Rect};

use crate::{inspector, layers};

/// Where layers line up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Align {
    Left,
    CenterX,
    Right,
    Top,
    CenterY,
    Bottom,
}

/// The direction layers follow each other in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Axis {
    Row,
    Column,
}

/// How far apart two edges may be and still count as lined up.
const NEAR: f64 = 0.51;

struct Item<'a> {
    node: &'a Node,
    at: Rect,
}

impl Item<'_> {
    /// Start and size along an axis.
    fn span(&self, axis: Axis) -> (f64, f64) {
        match axis {
            Axis::Row => (self.at.x, self.at.width),
            Axis::Column => (self.at.y, self.at.height),
        }
    }

    fn center(&self, axis: Axis) -> f64 {
        let (start, size) = self.span(axis);
        start + size / 2.0
    }

    fn moved(&self, page: &Page, dx: f64, dy: f64) -> Option<Operation> {
        (dx != 0.0 || dy != 0.0).then(|| Operation::SetBounds {
            page: page.id,
            node: self.node.id,
            bounds: crate::transform::moved(page, self.node, dx, dy),
        })
    }
}

fn across(axis: Axis) -> Axis {
    match axis {
        Axis::Row => Axis::Column,
        Axis::Column => Axis::Row,
    }
}

fn along(axis: Axis, distance: f64) -> (f64, f64) {
    match axis {
        Axis::Row => (distance, 0.0),
        Axis::Column => (0.0, distance),
    }
}

/// The chosen layers that can be placed freely: not locked, nor placed by
/// the auto layout around them.
fn items<'a>(page: &'a Page, chosen: &HashSet<NodeId>) -> Vec<Item<'a>> {
    layers::roots(&page.nodes, chosen)
        .into_iter()
        .filter(|node| {
            node.layout.absolute
                || inspector::parent_of(page, node.id)
                    .is_none_or(|parent| parent.layout.auto.is_none())
        })
        .filter_map(|node| {
            let at = designer_render::document::absolute_bounds(page, node.id)?;
            Some(Item { node, at })
        })
        .collect()
}

fn union(items: &[Item]) -> Option<Rect> {
    let first = items.first()?.at;
    Some(items.iter().fold(first, |all, item| {
        let (left, top) = (all.x.min(item.at.x), all.y.min(item.at.y));
        let right = (all.x + all.width).max(item.at.x + item.at.width);
        let bottom = (all.y + all.height).max(item.at.y + item.at.height);
        Rect::new(left, top, right - left, bottom - top)
    }))
}

/// The frame a single layer lines up with.
fn frame_around(page: &Page, id: NodeId) -> Option<Rect> {
    let parent = inspector::parent_of(page, id)?;
    matches!(parent.kind, NodeKind::Frame { .. })
        .then(|| designer_render::document::absolute_bounds(page, parent.id))?
}

/// Whether there is something to line up with: other layers, or the frame
/// that holds the only one.
pub(crate) fn can_align(page: &Page, chosen: &HashSet<NodeId>) -> bool {
    match &items(page, chosen)[..] {
        [] => false,
        [only] => frame_around(page, only.node.id).is_some(),
        _ => true,
    }
}

/// Line up the layers with each other, or a single one with its frame.
pub(crate) fn align(page: &Page, chosen: &HashSet<NodeId>, to: Align) -> Vec<Operation> {
    let items = items(page, chosen);
    let area = match &items[..] {
        [only] => frame_around(page, only.node.id),
        _ => union(&items),
    };
    let Some(area) = area else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let at = item.at;
            let (dx, dy) = match to {
                Align::Left => (area.x - at.x, 0.0),
                Align::CenterX => (area.x - at.x + (area.width - at.width) / 2.0, 0.0),
                Align::Right => (area.x + area.width - at.x - at.width, 0.0),
                Align::Top => (0.0, area.y - at.y),
                Align::CenterY => (0.0, area.y - at.y + (area.height - at.height) / 2.0),
                Align::Bottom => (0.0, area.y + area.height - at.y - at.height),
            };
            item.moved(page, dx, dy)
        })
        .collect()
}

fn in_order(items: &mut [Item], axis: Axis) {
    items.sort_by(|a, b| {
        let key = |item: &Item| (item.center(axis).round(), item.center(across(axis)));
        key(a)
            .partial_cmp(&key(b))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
}

/// Put the layers one after another, `gap` apart and centered on one line.
pub(crate) fn line_up(
    page: &Page,
    chosen: &HashSet<NodeId>,
    axis: Axis,
    gap: f64,
) -> Vec<Operation> {
    let mut items = items(page, chosen);
    let Some(area) = union(&items) else {
        return Vec::new();
    };
    in_order(&mut items, axis);
    let (mut next, middle) = match axis {
        Axis::Row => (area.x, area.y + area.height / 2.0),
        Axis::Column => (area.y, area.x + area.width / 2.0),
    };
    items
        .iter()
        .filter_map(|item| {
            let (start, size) = item.span(axis);
            let step = next - start;
            next += size + gap;
            let side = middle - item.center(across(axis));
            let (dx, dy) = match axis {
                Axis::Row => (step, side),
                Axis::Column => (side, step),
            };
            item.moved(page, dx, dy)
        })
        .collect()
}

/// Leave the same room between the layers, keeping the first and the last.
pub(crate) fn spread(page: &Page, chosen: &HashSet<NodeId>, axis: Axis) -> Vec<Operation> {
    let mut items = items(page, chosen);
    if items.len() < 3 {
        return Vec::new();
    }
    in_order(&mut items, axis);
    let (first, last) = (items[0].span(axis), items[items.len() - 1].span(axis));
    let filled: f64 = items.iter().map(|item| item.span(axis).1).sum();
    let gap = (last.0 + last.1 - first.0 - filled) / (items.len() - 1) as f64;
    let mut next = first.0;
    items
        .iter()
        .filter_map(|item| {
            let (start, size) = item.span(axis);
            let (dx, dy) = along(axis, next - start);
            next += size + gap;
            item.moved(page, dx, dy)
        })
        .collect()
}

/// The line the layers are on, if they are centered on one without
/// overlapping, and the room between them when it is always the same.
pub(crate) fn current(page: &Page, chosen: &HashSet<NodeId>) -> Option<(Axis, Option<f64>)> {
    let mut items = items(page, chosen);
    if items.len() < 2 {
        return None;
    }
    for axis in [Axis::Row, Axis::Column] {
        let middle = items[0].center(across(axis));
        if items
            .iter()
            .any(|item| (item.center(across(axis)) - middle).abs() > NEAR)
        {
            continue;
        }
        in_order(&mut items, axis);
        let gaps: Vec<f64> = items
            .windows(2)
            .map(|pair| {
                let (start, size) = pair[0].span(axis);
                pair[1].span(axis).0 - start - size
            })
            .collect();
        // On top of each other they are no line in either direction.
        if items
            .windows(2)
            .any(|pair| pair[1].center(axis) - pair[0].center(axis) <= NEAR)
        {
            continue;
        }
        let same = gaps.iter().all(|gap| (gap - gaps[0]).abs() <= NEAR);
        return Some((axis, same.then_some(gaps[0])));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use designer_core::{Color, Document};

    fn page(bounds: &[Rect]) -> (Document, HashSet<NodeId>) {
        let document = Document::empty("t");
        let id = document.pages[0].id;
        let operations: Vec<_> = bounds
            .iter()
            .map(|bounds| Operation::AddNode {
                page: id,
                parent: None,
                name: "a".into(),
                kind: NodeKind::Ellipse,
                bounds: *bounds,
                fill: Some(Color::rgb(1, 2, 3)),
            })
            .collect();
        let (document, nodes) = document.transact(&operations).unwrap();
        (document, nodes.into_iter().collect())
    }

    fn after(document: &Document, operations: Vec<Operation>) -> Document {
        document.transact(&operations).unwrap().0
    }

    fn places(document: &Document) -> Vec<(f64, f64)> {
        document.pages[0]
            .nodes
            .iter()
            .map(|node| (node.bounds.x, node.bounds.y))
            .collect()
    }

    fn three() -> (Document, HashSet<NodeId>) {
        page(&[
            Rect::new(100.0, 0.0, 20.0, 20.0),
            Rect::new(0.0, 40.0, 40.0, 60.0),
            Rect::new(300.0, 10.0, 10.0, 10.0),
        ])
    }

    #[test]
    fn a_row_keeps_the_order_and_centers_every_layer() {
        let (document, chosen) = three();
        assert_eq!(current(&document.pages[0], &chosen), None);
        let row = line_up(&document.pages[0], &chosen, Axis::Row, 16.0);
        let document = after(&document, row);
        assert_eq!(places(&document), [(56.0, 40.0), (0.0, 20.0), (92.0, 45.0)]);
        assert_eq!(
            current(&document.pages[0], &chosen),
            Some((Axis::Row, Some(16.0)))
        );
        // Another gap only moves them along the row.
        let wide = line_up(&document.pages[0], &chosen, Axis::Row, 30.0);
        let document = after(&document, wide);
        assert_eq!(
            places(&document),
            [(70.0, 40.0), (0.0, 20.0), (120.0, 45.0)]
        );
    }

    #[test]
    fn a_row_turns_into_a_column() {
        let (document, chosen) = three();
        let row = line_up(&document.pages[0], &chosen, Axis::Row, 10.0);
        let document = after(&document, row);
        let column = line_up(&document.pages[0], &chosen, Axis::Column, 8.0);
        let document = after(&document, column);
        assert_eq!(
            current(&document.pages[0], &chosen),
            Some((Axis::Column, Some(8.0)))
        );
    }

    #[test]
    fn layers_line_up_with_each_other_and_one_with_its_frame() {
        let (document, chosen) = three();
        let right = align(&document.pages[0], &chosen, Align::Right);
        let moved = after(&document, right);
        assert_eq!(places(&moved), [(290.0, 0.0), (270.0, 40.0), (300.0, 10.0)]);
        let alone: HashSet<_> = chosen.iter().copied().take(1).collect();
        assert!(!can_align(&document.pages[0], &alone));
        assert!(align(&document.pages[0], &alone, Align::Left).is_empty());

        let page = document.pages[0].id;
        let (document, frame) = document
            .transact(&[Operation::AddNode {
                page,
                parent: None,
                name: "f".into(),
                kind: NodeKind::Frame {
                    clips_content: false,
                    corner_radius: 0.0,
                },
                bounds: Rect::new(1000.0, 1000.0, 100.0, 50.0),
                fill: None,
            }])
            .unwrap();
        let (document, inner) = document
            .transact(&[Operation::AddNode {
                page,
                parent: Some(frame[0]),
                name: "i".into(),
                kind: NodeKind::Ellipse,
                bounds: Rect::new(3.0, 4.0, 10.0, 10.0),
                fill: None,
            }])
            .unwrap();
        let chosen = HashSet::from([inner[0]]);
        let center = align(&document.pages[0], &chosen, Align::CenterX);
        let document = after(&document, center);
        assert_eq!(
            document.pages[0].node(inner[0]).unwrap().bounds,
            Rect::new(45.0, 4.0, 10.0, 10.0)
        );
    }

    #[test]
    fn spreading_keeps_the_ends() {
        let (document, chosen) = three();
        let even = spread(&document.pages[0], &chosen, Axis::Row);
        let document = after(&document, even);
        let places = places(&document);
        assert_eq!((places[1].0, places[2].0), (0.0, 300.0));
        // 310 wide with 70 filled leaves 120 on each side.
        assert_eq!(places[0].0, 160.0);
    }
}
