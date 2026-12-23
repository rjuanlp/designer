//! The layer tree and selections of several layers, without interface.

use std::collections::HashSet;

use designer_core::{
    ComponentRole, Node, NodeId, NodeKind, Operation, Page, Placement, Rect, SharedNode,
};

use crate::inspector;

/// How far a copy lands from its original, in document units.
const COPY_OFFSET: f64 = 10.0;

/// One row of the layer list.
#[derive(Clone, Copy)]
pub(crate) struct Row<'a> {
    pub(crate) depth: usize,
    pub(crate) node: &'a Node,
}

/// The rows in view, topmost layer first, without what is folded away.
pub(crate) fn rows<'a>(nodes: &'a [SharedNode], folded: &HashSet<NodeId>) -> Vec<Row<'a>> {
    fn walk<'a>(
        nodes: &'a [SharedNode],
        depth: usize,
        folded: &HashSet<NodeId>,
        rows: &mut Vec<Row<'a>>,
    ) {
        for node in nodes.iter().rev() {
            rows.push(Row { depth, node });
            if !folded.contains(&node.id) {
                walk(&node.children, depth + 1, folded, rows);
            }
        }
    }
    let mut rows = Vec::new();
    walk(nodes, 0, folded, &mut rows);
    rows
}

/// A kind of layer that can be looked for, as its icon tells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Frame,
    Text,
    Picture,
    Component,
    /// Any of them, with a color mark.
    Marked,
}

impl Kind {
    pub(crate) const ALL: [Self; 5] = [
        Self::Frame,
        Self::Text,
        Self::Picture,
        Self::Component,
        Self::Marked,
    ];

    fn has(self, node: &Node) -> bool {
        // An override is a layer of an instance like any other.
        let component = matches!(
            node.component,
            Some(ComponentRole::Main { .. } | ComponentRole::Set | ComponentRole::Instance { .. })
        );
        match self {
            Self::Marked => node.mark.is_some(),
            Self::Component => component,
            Self::Frame => !component && matches!(node.kind, NodeKind::Frame { .. }),
            Self::Text => !component && matches!(node.kind, NodeKind::Text { .. }),
            Self::Picture => !component && matches!(node.kind, NodeKind::Image { .. }),
        }
    }
}

/// What the tree is asked to show: part of a name, a kind of layer or both.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Filter {
    /// The letters looked for, without case nor accents.
    letters: Vec<char>,
    pub(crate) kind: Option<Kind>,
}

/// Do something with the letters of a character, without case nor accents.
fn bare(character: char, each: &mut impl FnMut(char)) {
    use icu_normalizer::properties::{CanonicalDecompositionBorrowed, Decomposed};
    fn apart(character: char, each: &mut impl FnMut(char)) {
        match CanonicalDecompositionBorrowed::new().decompose(character) {
            // Accents that go over or under a letter.
            Decomposed::Default if ('\u{300}'..='\u{36f}').contains(&character) => {}
            Decomposed::Default => each(character),
            Decomposed::Singleton(one) => apart(one, each),
            Decomposed::Expansion(first, second) => {
                apart(first, each);
                apart(second, each);
            }
        }
    }
    if character.is_ascii() {
        return each(character.to_ascii_lowercase());
    }
    for lower in character.to_lowercase() {
        apart(lower, each);
    }
}

impl Filter {
    /// Look for this in the names.
    pub(crate) fn search(&mut self, text: &str) {
        self.letters.clear();
        for character in text.trim().chars() {
            bare(character, &mut |letter| self.letters.push(letter));
        }
    }

    /// Whether it leaves something out of the tree.
    pub(crate) fn is_on(&self) -> bool {
        self.kind.is_some() || !self.letters.is_empty()
    }

    /// The first part of a name that is what was looked for, in bytes.
    pub(crate) fn found_in(&self, name: &str) -> Option<std::ops::Range<usize>> {
        if self.letters.is_empty() {
            return None;
        }
        name.char_indices().find_map(|(start, _)| {
            let (mut known, mut end, mut same) = (0, None, true);
            for (at, character) in name[start..].char_indices() {
                let mut accent = true;
                bare(character, &mut |letter| {
                    accent = false;
                    // Past the end the rest of a character does not matter.
                    if let Some(wanted) = self.letters.get(known) {
                        same &= *wanted == letter;
                        known += 1;
                    }
                });
                // An accent on its own belongs to the letter before it.
                let more = if accent { at > 0 } else { end.is_none() };
                if !same || !more {
                    break;
                }
                if known == self.letters.len() {
                    end = Some(start + at + character.len_utf8());
                }
            }
            end.map(|end| start..end)
        })
    }

    fn shows(&self, node: &Node) -> bool {
        self.kind.is_none_or(|kind| kind.has(node))
            && (self.letters.is_empty() || self.found_in(&node.name).is_some())
    }
}

/// Which layers the filter finds, folded away or not, as their places in the
/// whole tree from the top.
pub(crate) fn places(nodes: &[SharedNode], filter: &Filter) -> Vec<usize> {
    fn walk(nodes: &[SharedNode], filter: &Filter, at: &mut usize, found: &mut Vec<usize>) {
        for node in nodes.iter().rev() {
            if filter.shows(node) {
                found.push(*at);
            }
            *at += 1;
            walk(&node.children, filter, at, found);
        }
    }
    let mut found = Vec::new();
    walk(nodes, filter, &mut 0, &mut found);
    found
}

/// The layers in these places, one under the other.
pub(crate) fn rows_at<'a>(nodes: &'a [SharedNode], places: &[usize]) -> Vec<Row<'a>> {
    fn walk<'a>(
        nodes: &'a [SharedNode],
        at: &mut usize,
        places: &[usize],
        rows: &mut Vec<Row<'a>>,
    ) {
        for node in nodes.iter().rev() {
            if rows.len() == places.len() {
                return;
            }
            if places[rows.len()] == *at {
                rows.push(Row { depth: 0, node });
            }
            *at += 1;
            walk(&node.children, at, places, rows);
        }
    }
    let mut rows = Vec::with_capacity(places.len());
    walk(nodes, &mut 0, places, &mut rows);
    rows
}

/// The rows to show: the tree, or all that the filter finds in it.
pub(crate) fn listed<'a>(
    nodes: &'a [SharedNode],
    folded: &HashSet<NodeId>,
    filter: &Filter,
) -> Vec<Row<'a>> {
    if filter.is_on() {
        rows_at(nodes, &places(nodes, filter))
    } else {
        rows(nodes, folded)
    }
}

/// The rows between two layers, both included, starting at `from`.
pub(crate) fn range(rows: &[Row], from: NodeId, to: NodeId) -> Vec<NodeId> {
    let at = |id| rows.iter().position(|row| row.node.id == id);
    let (Some(from), Some(to)) = (at(from), at(to)) else {
        return Vec::new();
    };
    let mut ids: Vec<NodeId> = rows[from.min(to)..=from.max(to)]
        .iter()
        .map(|row| row.node.id)
        .collect();
    if from > to {
        ids.reverse();
    }
    ids
}

/// The layers that contain `id`, outermost first.
pub(crate) fn ancestors(nodes: &[SharedNode], id: NodeId) -> Vec<NodeId> {
    fn walk(nodes: &[SharedNode], id: NodeId, path: &mut Vec<NodeId>) -> bool {
        nodes.iter().any(|node| {
            if node.id == id {
                return true;
            }
            path.push(node.id);
            let found = walk(&node.children, id, path);
            if !found {
                path.pop();
            }
            found
        })
    }
    let mut path = Vec::new();
    walk(nodes, id, &mut path);
    path
}

/// Every layer that has layers inside.
pub(crate) fn parents(nodes: &[SharedNode]) -> Vec<NodeId> {
    nodes
        .iter()
        .filter(|node| !node.children.is_empty())
        .flat_map(|node| std::iter::once(node.id).chain(parents(&node.children)))
        .collect()
}

/// Whether some outermost layer has layers inside.
pub(crate) fn nested(nodes: &[SharedNode]) -> bool {
    nodes.iter().any(|node| !node.children.is_empty())
}

/// Whether some layer shows what it has inside, so the tree can be gathered
/// down to its outermost layers.
pub(crate) fn any_open(nodes: &[SharedNode], folded: &HashSet<NodeId>) -> bool {
    nodes
        .iter()
        .any(|node| !node.children.is_empty() && !folded.contains(&node.id))
}

/// The chosen layers in paint order, without those inside another chosen one
/// nor those that are locked or follow a main component: what can be moved,
/// deleted or copied as a whole.
pub(crate) fn roots<'a>(nodes: &'a [SharedNode], chosen: &HashSet<NodeId>) -> Vec<&'a Node> {
    nodes
        .iter()
        .filter(|node| !node.locked)
        .flat_map(|node| {
            if chosen.contains(&node.id) {
                if inspector::is_copy(node) {
                    Vec::new()
                } else {
                    vec![&**node]
                }
            } else {
                roots(&node.children, chosen)
            }
        })
        .collect()
}

/// Whether pressing on this layer starts a selection box instead of moving
/// it: a frame on the page that holds other layers.
pub(crate) fn is_backdrop(page: &Page, id: NodeId) -> bool {
    page.nodes.iter().any(|node| {
        node.id == id && matches!(node.kind, NodeKind::Frame { .. }) && !node.children.is_empty()
    })
}

/// Whether a turned layer and a box that is over the rectangle around it really
/// touch: neither is all to one side of the other, seen as the layer is.
fn crosses(place: Placement, area: Rect) -> bool {
    let (own, seen) = (place.area, place.turn().undo().around(area));
    seen.x < own.x + own.width
        && own.x < seen.x + seen.width
        && seen.y < own.y + own.height
        && own.y < seen.y + seen.height
}

/// The layers a selection box takes. A frame with layers inside is taken
/// whole when the box covers it; otherwise the box takes what it touches
/// inside a frame of the page, or of the frame it started in.
pub(crate) fn in_box(page: &Page, area: Rect, start: (f64, f64)) -> Vec<NodeId> {
    fn walk(
        nodes: &[SharedNode],
        parent: Placement,
        top: bool,
        area: Rect,
        start: (f64, f64),
        found: &mut Vec<NodeId>,
    ) {
        for node in nodes.iter().filter(|node| node.visible && !node.locked) {
            let place = parent.child(node);
            let b = place.around();
            let (left, top_edge) = (b.x, b.y);
            let (right, bottom) = (left + b.width, top_edge + b.height);
            let touches = left < area.x + area.width
                && area.x < right
                && top_edge < area.y + area.height
                && area.y < bottom
                && (place.angle == 0.0 || crosses(place, area));
            if !touches {
                continue;
            }
            let covered = area.x <= left
                && area.y <= top_edge
                && right <= area.x + area.width
                && bottom <= area.y + area.height;
            let holds_start = place.contains(start);
            let opens = matches!(node.kind, NodeKind::Frame { .. })
                && !node.children.is_empty()
                && (top || holds_start);
            if opens && !covered {
                walk(&node.children, place, false, area, start, found);
            } else {
                found.push(node.id);
            }
        }
    }
    let mut found = Vec::new();
    walk(&page.nodes, Placement::PAGE, true, area, start, &mut found);
    found
}

/// The layer a press on `hit` takes. A group is taken whole, until something
/// inside it is selected; `inside` goes one group further in, as a double
/// click does.
pub(crate) fn pick(page: &Page, hit: NodeId, selected: &HashSet<NodeId>, inside: bool) -> NodeId {
    let path = ancestors(&page.nodes, hit);
    // Everything down to the deepest selected layer around the hit, or beside
    // it in the same group, is already open.
    let opens = |id: &NodeId| {
        let holds = page.node(*id).is_some_and(|node| {
            let mut found = Vec::new();
            find_chosen(&node.children, selected, &mut found);
            !found.is_empty()
        });
        holds || (inside && selected.contains(id))
    };
    path.iter()
        .filter(|id| !opens(id))
        .find(|id| {
            page.node(**id).is_some_and(|node| {
                matches!(node.kind, NodeKind::Group) && !inspector::is_copy(node)
            })
        })
        .copied()
        .unwrap_or(hit)
}

fn find_chosen(nodes: &[SharedNode], chosen: &HashSet<NodeId>, found: &mut Vec<NodeId>) {
    if chosen.is_empty() {
        return;
    }
    for node in nodes {
        if chosen.contains(&node.id) {
            found.push(node.id);
            return;
        }
        find_chosen(&node.children, chosen, found);
    }
}

/// Put the chosen layers in a new group, if that is possible.
pub(crate) fn group(page: &Page, chosen: &HashSet<NodeId>) -> Option<Operation> {
    let nodes = roots(&page.nodes, chosen);
    let top = nodes.last()?;
    let in_set = inspector::parent_of(page, top.id)
        .is_some_and(|parent| matches!(parent.component, Some(ComponentRole::Set)));
    (!in_set).then(|| Operation::GroupNodes {
        page: page.id,
        nodes: nodes.iter().map(|node| node.id).collect(),
        name: crate::strings::group_name().into(),
    })
}

/// How the place where dragged layers would go is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    /// The whole row: inside its layer.
    Inside,
    /// A line over or under the row, indented to its depth.
    Line { after: bool, depth: usize },
}

/// A place in the tree for dragged layers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    pub(crate) parent: Option<NodeId>,
    /// The sibling they would go right above, or at the bottom.
    over: Option<NodeId>,
    pub(crate) row: usize,
    pub(crate) mark: Mark,
}

/// Whether the chosen layers can go inside a layer, or on the page.
fn can_hold(page: &Page, parent: Option<NodeId>, chosen: &HashSet<NodeId>) -> bool {
    let Some(parent) = parent else {
        return true;
    };
    let mut path = ancestors(&page.nodes, parent);
    path.push(parent);
    let open = path
        .iter()
        .all(|id| !chosen.contains(id) && page.node(*id).is_some_and(|node| !node.locked));
    open && page.node(parent).is_some_and(|node| {
        matches!(node.kind, NodeKind::Frame { .. } | NodeKind::Group)
            && match &node.component {
                None | Some(ComponentRole::Main { .. }) => true,
                // Its children are the variants of one component.
                Some(ComponentRole::Set) => roots(&page.nodes, chosen)
                    .iter()
                    .all(|moving| node.children.iter().any(|child| child.id == moving.id)),
                _ => false,
            }
    })
}

/// Where the chosen layers would go with the pointer over a row, `part` of
/// the way down it. Under the last layer of a frame, `depth` tells whether
/// they stay in it or go out.
pub(crate) fn place(
    page: &Page,
    rows: &[Row],
    chosen: &HashSet<NodeId>,
    index: usize,
    part: f32,
    depth: usize,
) -> Option<Place> {
    let row = rows.get(index)?;
    let siblings = |parent: Option<NodeId>| {
        parent
            .and_then(|id| page.node(id))
            .map_or(&page.nodes, |node| &node.children)
    };
    let found = |parent: Option<NodeId>, at: usize, mark| {
        let below = siblings(parent)[..at].iter().rev();
        can_hold(page, parent, chosen).then(|| Place {
            parent,
            over: below.map(|node| node.id).find(|id| !chosen.contains(id)),
            row: index,
            mark,
        })
    };
    let node = row.node;
    let holds = can_hold(page, Some(node.id), chosen);
    let top = node.children.len();
    if holds && (0.25..0.75).contains(&part) {
        return found(Some(node.id), top, Mark::Inside);
    }
    let path = ancestors(&page.nodes, node.id);
    let mut parent = path.last().copied();
    let mut at = siblings(parent)
        .iter()
        .position(|sibling| sibling.id == node.id)?;
    if part < 0.5 {
        let line = Mark::Line {
            after: false,
            depth: row.depth,
        };
        return found(parent, at + 1, line);
    }
    let unfolded = rows
        .get(index + 1)
        .is_some_and(|next| next.depth > row.depth);
    if unfolded {
        let line = Mark::Line {
            after: true,
            depth: row.depth + 1,
        };
        return found(Some(node.id), top, line);
    }
    let mut level = row.depth;
    while level > depth && at == 0 {
        let Some(id) = parent else {
            break;
        };
        level -= 1;
        parent = level.checked_sub(1).map(|above| path[above]);
        at = siblings(parent)
            .iter()
            .position(|sibling| sibling.id == id)?;
    }
    found(
        parent,
        at,
        Mark::Line {
            after: true,
            depth: level,
        },
    )
}

/// The operations that put the chosen layers in a place, keeping their
/// order. Nothing when they are already there.
pub(crate) fn put(page: &Page, chosen: &HashSet<NodeId>, place: &Place) -> Vec<Operation> {
    let siblings = place
        .parent
        .and_then(|id| page.node(id))
        .map_or(&page.nodes, |node| &node.children);
    let before: Vec<NodeId> = siblings.iter().map(|node| node.id).collect();
    let mut after = before.clone();
    let mut over = place.over;
    let mut operations = Vec::new();
    for node in roots(&page.nodes, chosen) {
        after.retain(|id| *id != node.id);
        let index = over
            .and_then(|over| after.iter().position(|id| *id == over))
            .map_or(0, |at| at + 1);
        after.insert(index, node.id);
        over = Some(node.id);
        operations.push(Operation::MoveNode {
            page: page.id,
            node: node.id,
            parent: place.parent,
            index: Some(index),
        });
    }
    if before == after {
        operations.clear();
    }
    operations
}

/// The frames under a page point, innermost first, looking through the
/// chosen layers.
fn frames_under<'a>(
    nodes: &'a [SharedNode],
    parent: Placement,
    chosen: &HashSet<NodeId>,
    point: (f64, f64),
) -> Vec<&'a Node> {
    for node in nodes.iter().rev() {
        if !node.visible || node.locked || chosen.contains(&node.id) {
            continue;
        }
        let place = parent.child(node);
        let inside = place.contains(point);
        if !inside && clips(node) {
            continue;
        }
        let mut found = frames_under(&node.children, place, chosen, point);
        if inside && matches!(node.kind, NodeKind::Frame { .. }) {
            found.push(node);
        }
        if !found.is_empty() {
            return found;
        }
    }
    Vec::new()
}

fn clips(node: &Node) -> bool {
    matches!(
        node.kind,
        NodeKind::Frame {
            clips_content: true,
            ..
        }
    )
}

/// The innermost frame that contains a layer.
fn home(page: &Page, id: NodeId) -> Option<&Node> {
    ancestors(&page.nodes, id)
        .into_iter()
        .rev()
        .filter_map(|id| page.node(id))
        .find(|node| matches!(node.kind, NodeKind::Frame { .. }))
}

/// The instance a layer is a part of. Parts only move with all of it.
pub(crate) fn instance_of(page: &Page, id: NodeId) -> Option<NodeId> {
    page.node(id).filter(|node| inspector::is_copy(node))?;
    ancestors(&page.nodes, id)
        .into_iter()
        .rev()
        .find(|id| page.node(*id).is_some_and(|node| !inspector::is_copy(node)))
}

/// The operations that put dragged layers in the frame under the pointer, or
/// on the page. Without them a layer would vanish when it leaves a frame
/// that clips. A layer does not go into a smaller frame, nor into one that
/// arranges its own layers.
pub(crate) fn rehome(page: &Page, chosen: &HashSet<NodeId>, point: (f64, f64)) -> Vec<Operation> {
    let under = frames_under(&page.nodes, Placement::PAGE, chosen, point);
    roots(&page.nodes, chosen)
        .into_iter()
        .filter_map(|node| {
            let home = home(page, node.id).map(|home| home.id);
            let above = ancestors(&page.nodes, node.id);
            let target = under.iter().find(|frame| {
                let fits = node.bounds.width <= frame.bounds.width
                    && node.bounds.height <= frame.bounds.height;
                Some(frame.id) == home
                    || ((fits || above.contains(&frame.id))
                        && frame.layout.auto.is_none()
                        && can_hold(page, Some(frame.id), chosen))
            });
            let target = target.map(|frame| frame.id);
            (target != home).then_some(Operation::MoveNode {
                page: page.id,
                node: node.id,
                parent: target,
                index: None,
            })
        })
        .collect()
}

/// The same bounds, for layers that already are in their new frames.
pub(crate) fn rehomed(page: &Page, bounds: &[Operation], moves: &[Operation]) -> Vec<Operation> {
    let mut bounds = bounds.to_vec();
    for operation in &mut bounds {
        let Operation::SetBounds { node, bounds, .. } = operation else {
            continue;
        };
        let parent = moves.iter().find_map(|operation| match operation {
            Operation::MoveNode {
                node: id, parent, ..
            } if id == node => Some(*parent),
            _ => None,
        });
        if let Some(parent) = parent
            && let (Some(own), Some(shown)) = (page.node(*node), page.placement(*node))
        {
            let new = parent.and_then(|id| page.placement(id));
            let seen = shown.parent_of(own).inside(*bounds, own.rotation);
            *bounds = new.unwrap_or(Placement::PAGE).relative(seen).0;
        }
    }
    bounds
}

/// A change of place among the sibling layers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Order {
    Front,
    Raise,
    Lower,
    Back,
}

/// The operations that reorder the chosen layers, keeping their own order.
/// Nothing when they are already there.
pub(crate) fn order(page: &Page, chosen: &HashSet<NodeId>, to: Order) -> Vec<Operation> {
    fn walk(
        page: &Page,
        nodes: &[SharedNode],
        moving: &HashSet<NodeId>,
        to: Order,
    ) -> Vec<Operation> {
        let mut ids: Vec<NodeId> = nodes.iter().map(|node| node.id).collect();
        let mut operations = Vec::new();
        let mut step = |ids: &mut Vec<NodeId>, from: usize, index: usize| {
            if from != index {
                let node = ids.remove(from);
                ids.insert(index, node);
                operations.push(Operation::ReorderNode {
                    page: page.id,
                    node,
                    index,
                });
            }
        };
        let upwards = matches!(to, Order::Front | Order::Raise);
        let mut wanted: Vec<NodeId> = ids
            .iter()
            .copied()
            .filter(|id| moving.contains(id))
            .collect();
        if upwards {
            wanted.reverse();
        }
        let last = ids.len().saturating_sub(1);
        for (done, id) in wanted.into_iter().enumerate() {
            let from = ids.iter().position(|other| *other == id).unwrap_or(0);
            // Those already moved rest at the end it moves towards.
            let limit = if upwards { last - done } else { done };
            let index = match to {
                Order::Front | Order::Back => limit,
                Order::Raise => (from + 1).min(limit),
                Order::Lower => from.saturating_sub(1).max(limit),
            };
            // A neighbor that also moves but could not leaves no room.
            let blocked = matches!(to, Order::Raise | Order::Lower) && moving.contains(&ids[index]);
            if !blocked {
                step(&mut ids, from, index);
            }
        }
        for node in nodes {
            operations.extend(walk(page, &node.children, moving, to));
        }
        operations
    }
    let moving = roots(&page.nodes, chosen).iter().map(|n| n.id).collect();
    walk(page, &page.nodes, &moving, to)
}

/// The operations that copy the chosen layers next to them.
pub(crate) fn copies(page: &Page, chosen: &HashSet<NodeId>) -> Vec<Operation> {
    roots(&page.nodes, chosen)
        .into_iter()
        .map(|node| {
            let in_set = inspector::parent_of(page, node.id)
                .is_some_and(|parent| matches!(parent.component, Some(ComponentRole::Set)));
            if in_set {
                Operation::AddVariant {
                    page: page.id,
                    node: node.id,
                }
            } else {
                Operation::DuplicateNode {
                    page: page.id,
                    node: node.id,
                    dx: COPY_OFFSET,
                    dy: COPY_OFFSET,
                }
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use designer_core::{Color, Document, PageId};

    const PAGE: PageId = PageId(1);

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
            fill: Some(Color::rgb(0, 0, 0)),
        }
    }

    /// Frame 1 with 2, 3 and 4 in a row, and 5 beside the frame.
    fn document() -> Document {
        let small = |x| Rect::new(x, 10.0, 20.0, 20.0);
        Document::empty("d")
            .transact(&[
                add(None, true, Rect::new(100.0, 100.0, 200.0, 100.0)),
                add(Some(1), false, small(10.0)),
                add(Some(1), false, small(50.0)),
                add(Some(1), false, small(90.0)),
                add(None, false, Rect::new(400.0, 100.0, 50.0, 50.0)),
            ])
            .expect("valid")
            .0
    }

    fn set(ids: &[u64]) -> HashSet<NodeId> {
        ids.iter().copied().map(NodeId).collect()
    }

    fn numbers(ids: Vec<NodeId>) -> Vec<u64> {
        ids.into_iter().map(|id| id.0).collect()
    }

    fn looking(text: &str) -> Filter {
        let mut filter = Filter::default();
        filter.search(text);
        filter
    }

    #[test]
    fn a_name_is_found_in_any_case_and_with_or_without_accents() {
        let part = |text, name: &'static str| Some(&name[looking(text).found_in(name)?]);
        for (text, name, found) in [
            ("escuch", "Escuchado hace poco", Some("Escuch")),
            ("ESCUCH", "Botón escuchar", Some("escuch")),
            ("boton", "Botón escuchar", Some("Botón")),
            ("BOTÓN", "boton", Some("boton")),
            ("ano", "Año", Some("Año")),
            // The accent as a character of its own goes with its letter.
            ("boto", "Boto\u{301}n", Some("Boto\u{301}")),
            ("vie", "Tiếng Việt", Some("Việ")),
            ("aab", "aaab", Some("aab")),
            ("  poco ", "hace poco", Some("poco")),
            ("한", "한글", Some("한")),
            ("poca", "hace poco", None),
            ("hace poco", "hace", None),
        ] {
            assert_eq!(part(text, name), found, "{text} in {name}");
        }
        assert_eq!(looking("").found_in("a"), None);
        assert!(!looking("  ").is_on());
    }

    #[test]
    fn what_is_found_is_a_flat_list_in_the_order_of_the_tree() {
        let small = Rect::new(0.0, 0.0, 20.0, 20.0);
        let named = |parent, frame, called: &str| {
            let mut operation = add(parent, frame, small);
            if let Operation::AddNode { name, .. } = &mut operation {
                *name = called.into();
            }
            operation
        };
        let document = Document::empty("d")
            .transact(&[
                named(None, true, "Panel"),
                named(Some(1), false, "Botón"),
                named(Some(1), false, "Otro"),
                named(Some(1), false, "El botón"),
                named(None, false, "botones"),
            ])
            .expect("valid")
            .0;
        let nodes = &document.pages[0].nodes;
        let folded = set(&[1]);
        let told = |filter: &Filter| {
            listed(nodes, &folded, filter)
                .iter()
                .map(|row| (row.node.id.0, row.depth))
                .collect::<Vec<_>>()
        };
        // The folds hide nothing of what is found, and stay for later.
        assert_eq!(told(&looking("boton")), [(5, 0), (4, 0), (2, 0)]);
        assert_eq!(told(&Filter::default()), [(5, 0), (1, 0)]);
        assert!(told(&looking("nada")).is_empty());
        let frames = |text| Filter {
            kind: Some(Kind::Frame),
            ..looking(text)
        };
        assert_eq!(told(&frames("")), [(1, 0)]);
        assert_eq!(told(&frames("pan")), [(1, 0)]);
        let mark = Operation::SetMark {
            page: PAGE,
            node: NodeId(3),
            mark: Some(designer_core::Mark::Blue),
        };
        let marked = document.transact(&[mark]).expect("valid").0;
        let only = Filter {
            kind: Some(Kind::Marked),
            ..Filter::default()
        };
        let found = listed(&marked.pages[0].nodes, &folded, &only);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].node.id, NodeId(3));
        assert!(told(&frames("boton")).is_empty());
    }

    fn children(document: &Document) -> Vec<u64> {
        numbers(
            document.pages[0].nodes[0]
                .children
                .iter()
                .map(|n| n.id)
                .collect(),
        )
    }

    #[test]
    fn dragged_layers_go_to_the_frame_under_the_pointer() {
        let mut document = document();
        let bounds = |id: u64, x: f64, y: f64| Operation::SetBounds {
            page: PAGE,
            node: NodeId(id),
            bounds: Rect::new(x, y, 20.0, 20.0),
        };
        // Within its own frame nothing changes.
        let page = &document.pages[0];
        assert!(rehome(page, &set(&[2]), (150.0, 150.0)).is_empty());
        assert!(rehome(page, &set(&[5]), (900.0, 900.0)).is_empty());
        // Out of it, on the page and in the same place.
        let moves = rehome(page, &set(&[2]), (420.0, 250.0));
        let steps = [vec![bounds(2, 310.0, 140.0)], moves.clone()].concat();
        let (moved, _) = document.transact(&steps).expect("valid");
        let node = moved.pages[0].nodes.last().expect("a node");
        assert_eq!(node.id, NodeId(2));
        assert_eq!(node.bounds, Rect::new(410.0, 240.0, 20.0, 20.0));
        // What the drag shows next is what the whole transaction gives.
        let next = [bounds(2, 320.0, 150.0)];
        let (whole, _) = document
            .transact(&[next.to_vec(), moves.clone()].concat())
            .expect("valid");
        let mut shown = moved.clone();
        assert!(shown.shift(&rehomed(page, &next, &moves)));
        assert_eq!(shown.pages[0].nodes, whole.pages[0].nodes);
        // Back into the frame, unless it is too big for it.
        let back = rehome(&moved.pages[0], &set(&[2]), (150.0, 150.0));
        assert!(matches!(
            back[..],
            [Operation::MoveNode {
                parent: Some(NodeId(1)),
                ..
            }]
        ));
        document.pages[0].nodes[1].bounds.width = 900.0;
        assert!(rehome(&document.pages[0], &set(&[5]), (150.0, 150.0)).is_empty());
    }

    #[test]
    fn parts_move_with_their_instance() {
        let (document, _) = document()
            .transact(&[
                Operation::CreateComponent {
                    page: PAGE,
                    node: NodeId(1),
                },
                Operation::AddInstance {
                    page: PAGE,
                    parent: None,
                    main: NodeId(1),
                    x: 0.0,
                    y: 500.0,
                },
            ])
            .expect("valid");
        let page = &document.pages[0];
        let instance = page.nodes.last().expect("the instance");
        let part = instance.children[0].id;
        assert_eq!(instance_of(page, part), Some(instance.id));
        assert_eq!(instance_of(page, instance.id), None);
        assert_eq!(instance_of(page, NodeId(2)), None);
    }

    #[test]
    fn folded_layers_hide_what_is_inside() {
        let document = document();
        let nodes = &document.pages[0].nodes;
        let ids = |folded: &[u64]| {
            let rows = rows(nodes, &set(folded));
            numbers(rows.iter().map(|row| row.node.id).collect())
        };
        assert_eq!(ids(&[]), [5, 1, 4, 3, 2]);
        assert_eq!(ids(&[1]), [5, 1]);
        assert_eq!(numbers(parents(nodes)), [1]);
        assert!(any_open(nodes, &set(&[])));
        assert!(!any_open(nodes, &parents(nodes).into_iter().collect()));
        assert!(!any_open(&nodes[1..], &set(&[])), "nothing to fold");
        assert_eq!(numbers(ancestors(nodes, NodeId(3))), [1]);
        assert!(ancestors(nodes, NodeId(5)).is_empty());
    }

    #[test]
    fn a_range_starts_at_its_anchor() {
        let document = document();
        let rows = rows(&document.pages[0].nodes, &HashSet::new());
        assert_eq!(numbers(range(&rows, NodeId(1), NodeId(3))), [1, 4, 3]);
        assert_eq!(numbers(range(&rows, NodeId(3), NodeId(1))), [3, 4, 1]);
        assert!(range(&rows, NodeId(3), NodeId(99)).is_empty());
    }

    #[test]
    fn a_box_takes_layers_inside_a_frame_or_the_whole_frame() {
        let mut document = document();
        let take = |document: &Document, area: Rect, start| {
            numbers(in_box(&document.pages[0], area, start))
        };
        let part = Rect::new(105.0, 105.0, 60.0, 50.0);
        assert_eq!(take(&document, part, (105.0, 105.0)), [2, 3]);
        let across = Rect::new(180.0, 90.0, 230.0, 200.0);
        assert_eq!(take(&document, across, (410.0, 90.0)), [4, 5]);
        let all = Rect::new(0.0, 0.0, 900.0, 900.0);
        assert_eq!(take(&document, all, (0.0, 0.0)), [1, 5]);
        document.pages[0].nodes[0].children[0].locked = true;
        assert_eq!(take(&document, part, (105.0, 105.0)), [3]);
        assert!(is_backdrop(&document.pages[0], NodeId(1)));
        assert!(!is_backdrop(&document.pages[0], NodeId(5)));
    }

    #[test]
    fn only_whole_unlocked_layers_are_moved_or_deleted() {
        let mut document = document();
        let ids = |document: &Document, chosen: &[u64]| {
            let roots = roots(&document.pages[0].nodes, &set(chosen));
            numbers(roots.iter().map(|node| node.id).collect())
        };
        assert_eq!(ids(&document, &[5, 3, 1]), [1, 5]);
        assert_eq!(ids(&document, &[4, 2]), [2, 4]);
        document.pages[0].nodes[0].locked = true;
        assert_eq!(ids(&document, &[2, 5]), [5]);
    }

    #[test]
    fn several_layers_are_reordered_together() {
        let document = document();
        let after = |chosen: &[u64], to| {
            let operations = order(&document.pages[0], &set(chosen), to);
            if operations.is_empty() {
                return children(&document);
            }
            children(&document.transact(&operations).expect("valid").0)
        };
        assert_eq!(after(&[2, 3], Order::Front), [4, 2, 3]);
        assert_eq!(after(&[3, 4], Order::Back), [3, 4, 2]);
        assert_eq!(after(&[2, 3], Order::Raise), [4, 2, 3]);
        assert_eq!(after(&[3, 4], Order::Raise), [2, 3, 4]);
        assert_eq!(after(&[2, 4], Order::Raise), [3, 2, 4]);
        assert_eq!(after(&[2, 4], Order::Lower), [2, 4, 3]);
        assert!(order(&document.pages[0], &set(&[4]), Order::Raise).is_empty());
    }

    #[test]
    fn dragged_layers_go_where_the_mark_says() {
        let mut document = document();
        let drop = |document: &Document, chosen: &[u64], index, part, depth| {
            let page = &document.pages[0];
            let rows = rows(&page.nodes, &HashSet::new());
            let place = place(page, &rows, &set(chosen), index, part, depth)?;
            let operations = put(page, &set(chosen), &place);
            if operations.is_empty() {
                return Some((place.mark, Vec::new(), Vec::new()));
            }
            let after = document.transact(&operations).expect("valid").0;
            let top = after.pages[0].nodes.iter().map(|n| n.id).collect();
            let frame = after.pages[0].node(NodeId(1)).expect("there");
            let inside = frame.children.iter().map(|n| n.id).collect();
            Some((place.mark, numbers(top), numbers(inside)))
        };
        let line = |after, depth| Mark::Line { after, depth };
        // Rows: 5, 1, 4, 3, 2. Into the frame, over what it holds.
        let expected = (Mark::Inside, vec![1], vec![2, 3, 4, 5]);
        assert_eq!(drop(&document, &[5], 1, 0.5, 0), Some(expected));
        let expected = (line(true, 1), vec![1], vec![2, 3, 4, 5]);
        assert_eq!(drop(&document, &[5], 1, 0.9, 0), Some(expected));
        // Between two layers, and several at once in their own order.
        let expected = (line(false, 1), vec![1, 5], vec![3, 2, 4]);
        assert_eq!(drop(&document, &[2], 3, 0.1, 1), Some(expected));
        let expected = (line(false, 0), vec![1, 5, 2, 4], vec![3]);
        assert_eq!(drop(&document, &[4, 2], 0, 0.1, 0), Some(expected));
        // Under the last layer of the frame: in it, or out of it.
        let expected = (line(true, 1), vec![1], vec![5, 2, 3, 4]);
        assert_eq!(drop(&document, &[5], 4, 0.9, 1), Some(expected));
        let expected = (line(true, 0), vec![5, 1], vec![2, 3, 4]);
        assert_eq!(drop(&document, &[5], 4, 0.9, 0), Some(expected));
        // Where it is already, inside itself, or in a locked frame.
        let expected = (line(true, 1), vec![], vec![]);
        assert_eq!(drop(&document, &[3], 3, 0.9, 1), Some(expected));
        assert_eq!(drop(&document, &[1], 2, 0.5, 1), None);
        document.pages[0].nodes[0].locked = true;
        assert_eq!(drop(&document, &[5], 3, 0.9, 1), None);
    }

    #[test]
    fn a_group_is_picked_whole_until_it_is_entered() {
        let document = document();
        let operation = group(&document.pages[0], &set(&[2, 3])).expect("can group");
        let (grouped, _) = document.transact(&[operation]).expect("valid");
        let page = &grouped.pages[0];
        let press =
            |hit, selected: &[u64], inside| pick(page, NodeId(hit), &set(selected), inside).0;
        assert_eq!(press(2, &[], false), 6);
        assert_eq!(press(2, &[6], false), 6);
        assert_eq!(press(2, &[6], true), 2);
        assert_eq!(press(3, &[2], false), 3);
        assert_eq!(press(4, &[], false), 4);
        assert!(group(page, &set(&[])).is_none());
    }

    #[test]
    fn copies_keep_the_order_and_leave_the_originals() {
        let document = document();
        let operations = copies(&document.pages[0], &set(&[2, 3]));
        let (after, _) = document.transact(&operations).expect("valid");
        assert_eq!(children(&after), [2, 6, 3, 7, 4]);
    }
}
