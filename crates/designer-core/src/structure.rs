//! Moving layers between containers, grouping them and copying pages.
//!
//! A layer keeps its place on the page when its container changes, so its
//! bounds, position keyframes and prototype overrides are all rewritten for
//! the new origin.

use std::collections::HashSet;

use crate::{
    CommandError, ComponentRole, Document, MAX_PAGES, Node, NodeId, NodeKind, Page, PageId,
    Placement, Rect, Turn, components,
    model::{SharedNode, SharedPage},
};

/// The containers of a node, outermost first; `None` when it is missing.
fn containers(nodes: &[SharedNode], id: NodeId) -> Option<Vec<&Node>> {
    fn walk<'a>(nodes: &'a [SharedNode], id: NodeId, path: &mut Vec<&'a Node>) -> bool {
        nodes.iter().any(|node| {
            if node.id == id {
                return true;
            }
            path.push(node);
            let found = walk(&node.children, id, path);
            if !found {
                path.pop();
            }
            found
        })
    }
    let mut path = Vec::new();
    walk(nodes, id, &mut path).then_some(path)
}

/// Where on the page the innermost of these containers is.
fn origin(containers: &[&Node]) -> Placement {
    (containers.iter()).fold(Placement::PAGE, |place, node| place.child(node))
}

/// The smallest rectangle around some others.
fn union(rects: impl IntoIterator<Item = Rect>) -> Option<Rect> {
    rects.into_iter().reduce(|a, b| {
        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
        Rect::new(
            x,
            y,
            (a.x + a.width).max(b.x + b.width) - x,
            (a.y + a.height).max(b.y + b.height) - y,
        )
    })
}

fn siblings(page: &mut Page, parent: Option<NodeId>) -> Result<&mut Vec<SharedNode>, CommandError> {
    Ok(match parent {
        Some(id) => {
            &mut page
                .node_mut(id)
                .ok_or(CommandError::UnknownNode(id))?
                .children
        }
        None => &mut page.nodes,
    })
}

/// Move a node by a distance with everything that states its position.
fn shift(page: &mut Page, id: NodeId, dx: f64, dy: f64) {
    if dx == 0.0 && dy == 0.0 {
        return;
    }
    if let Some(node) = page.node_mut(id) {
        node.bounds = node.bounds.translated(dx, dy);
    }
    page.animation.shift_node(id, dx, dy);
    page.prototype.shift_node(id, dx, dy);
}

/// Turn a node with everything that states how turned it is.
fn turn(page: &mut Page, id: NodeId, degrees: f64) {
    if let Some(node) = page.node_mut(id) {
        node.rotation += degrees;
    }
    page.animation.turn_node(id, degrees);
    page.prototype.turn_node(id, degrees);
}

/// The straight rectangle around a node, turned or not, in its container.
fn around(node: &Node) -> Rect {
    Turn::about(node.rotation, node.bounds.center()).around(node.bounds)
}

/// The main components that the instances in a tree follow.
fn followed(node: &Node, mains: &mut HashSet<NodeId>) {
    if let Some(ComponentRole::Instance { main, .. }) = &node.component {
        mains.insert(*main);
    }
    node.children
        .iter()
        .for_each(|child| followed(child, mains));
}

/// Put a node inside `parent`, or on the page, without moving it on screen.
pub(crate) fn move_node(
    page: &mut Page,
    id: NodeId,
    parent: Option<NodeId>,
    index: Option<usize>,
) -> Result<(), CommandError> {
    let from = containers(&page.nodes, id).ok_or(CommandError::UnknownNode(id))?;
    let old_parent = from.last().map(|node| node.id);
    let old = origin(&from);
    let mut new = Placement::PAGE;
    if let Some(parent) = parent {
        let mut path = containers(&page.nodes, parent).ok_or(CommandError::UnknownNode(parent))?;
        path.extend(page.node(parent));
        let target = path.last().expect("the parent itself");
        if !matches!(target.kind, NodeKind::Frame { .. } | NodeKind::Group) {
            return Err(CommandError::WrongNodeKind(parent));
        }
        if matches!(
            target.component,
            Some(ComponentRole::Instance { .. } | ComponentRole::Copy { .. })
        ) {
            return Err(CommandError::InsideInstance(parent));
        }
        // Neither inside itself, nor an instance inside its own main.
        let node = page.node(id).ok_or(CommandError::UnknownNode(id))?;
        let mut mains = HashSet::new();
        followed(node, &mut mains);
        if path
            .iter()
            .any(|above| above.id == id || mains.contains(&above.id))
        {
            return Err(CommandError::UnsupportedShape(format!(
                "node {} cannot go inside node {}",
                id.0, parent.0
            )));
        }
        new = origin(&path);
    }
    let list = siblings(page, old_parent)?;
    let at = list
        .iter()
        .position(|node| node.id == id)
        .ok_or(CommandError::UnknownNode(id))?;
    let node = list.remove(at);
    let list = siblings(page, parent)?;
    list.insert(index.unwrap_or(usize::MAX).min(list.len()), node);
    if old_parent != parent {
        let node = page.node(id).ok_or(CommandError::UnknownNode(id))?;
        let (was, rotation) = (node.bounds, node.rotation);
        let (bounds, turned) = new.relative(old.child(node));
        shift(page, id, bounds.x - was.x, bounds.y - was.y);
        if old.angle != new.angle {
            turn(page, id, turned - rotation);
        }
    }
    Ok(())
}

/// The chosen nodes in paint order, without those inside another one.
fn outermost(nodes: &[SharedNode], chosen: &HashSet<NodeId>, found: &mut Vec<NodeId>) {
    for node in nodes {
        if chosen.contains(&node.id) {
            found.push(node.id);
        } else {
            outermost(&node.children, chosen, found);
        }
    }
}

/// Wrap nodes in a new group, right where the topmost one was.
pub(crate) fn group(
    page: &mut Page,
    nodes: &[NodeId],
    name: &str,
    id: NodeId,
) -> Result<(), CommandError> {
    for node in nodes {
        let node = page.node(*node).ok_or(CommandError::UnknownNode(*node))?;
        if matches!(node.component, Some(ComponentRole::Copy { .. })) {
            return Err(CommandError::InsideInstance(node.id));
        }
    }
    let mut members = Vec::new();
    outermost(&page.nodes, &nodes.iter().copied().collect(), &mut members);
    let Some(top) = members.last().copied() else {
        return Err(CommandError::UnsupportedShape("nothing to group".into()));
    };
    let place = containers(&page.nodes, top).ok_or(CommandError::UnknownNode(top))?;
    if let Some(set) = place
        .last()
        .filter(|node| matches!(node.component, Some(ComponentRole::Set)))
    {
        // The children of a set are its variants.
        return Err(CommandError::WrongNodeKind(set.id));
    }
    let parent = place.last().map(|node| node.id);
    let to = origin(&place);
    let area = union(members.iter().filter_map(|id| {
        let from = origin(&containers(&page.nodes, *id)?);
        let (bounds, rotation) = to.relative(from.child(page.node(*id)?));
        Some(Turn::about(rotation, bounds.center()).around(bounds))
    }))
    .ok_or(CommandError::UnknownNode(top))?;
    let list = siblings(page, parent)?;
    let at = list
        .iter()
        .position(|node| node.id == top)
        .ok_or(CommandError::UnknownNode(top))?;
    list.insert(
        at + 1,
        SharedNode::from(Node {
            id,
            name: name.to_owned(),
            kind: NodeKind::Group,
            bounds: area,
            fill: None,
            stroke: None,
            gradient: None,
            effects: Vec::new(),
            opacity: 1.0,
            visible: true,
            locked: false,
            rotation: 0.0,
            mark: None,
            styles: Default::default(),
            layout: Default::default(),
            component: None,
            children: Vec::new(),
        }),
    );
    for member in members {
        move_node(page, member, Some(id), None)?;
    }
    Ok(())
}

/// Replace a group or a plain frame with what it holds. Returns the nodes
/// that were inside.
pub(crate) fn ungroup(page: &mut Page, id: NodeId) -> Result<Vec<NodeId>, CommandError> {
    let node = page.node(id).ok_or(CommandError::UnknownNode(id))?;
    if !matches!(node.kind, NodeKind::Frame { .. } | NodeKind::Group) || node.component.is_some() {
        return Err(CommandError::WrongNodeKind(id));
    }
    let (visible, opacity) = (node.visible, node.opacity);
    let members: Vec<NodeId> = node.children.iter().map(|child| child.id).collect();
    let parent = containers(&page.nodes, id)
        .unwrap_or_default()
        .last()
        .map(|node| node.id);
    let at = siblings(page, parent)?
        .iter()
        .position(|node| node.id == id)
        .ok_or(CommandError::UnknownNode(id))?;
    for (offset, member) in members.iter().enumerate() {
        move_node(page, *member, parent, Some(at + offset))?;
        if let Some(node) = page.node_mut(*member) {
            // They keep looking as they did inside.
            node.visible &= visible;
            node.opacity *= opacity;
        }
    }
    siblings(page, parent)?.retain(|node| node.id != id);
    page.animation.remove_nodes(&[id]);
    page.prototype.remove_nodes(&[id]);
    Ok(members)
}

/// Fit the groups whose direct children changed since `base` around them, so
/// a group always covers what it holds. Returns whether any changed.
pub(crate) fn fit_groups(page: &mut Page, base: Option<&Page>) -> bool {
    /// The groups to fit, innermost first.
    fn stale(nodes: &[SharedNode], old: &[SharedNode], base: &Page, found: &mut Vec<NodeId>) {
        for (index, node) in nodes.iter().enumerate() {
            if node.children.is_empty() || old.get(index).is_some_and(|old| old.is_same(node)) {
                continue;
            }
            // Unmoved nodes are found at once; the rest are looked up.
            let before = old
                .get(index)
                .filter(|old| old.id == node.id)
                .map(|old| &**old)
                .or_else(|| base.node(node.id));
            let Some(before) = before else {
                stale(&node.children, &[], base, found);
                continue;
            };
            let first = found.len();
            stale(&node.children, &before.children, base, found);
            let fitted = found[first..]
                .iter()
                .any(|id| node.children.iter().any(|child| child.id == *id));
            if matches!(node.kind, NodeKind::Group)
                && node.bounds.width == before.bounds.width
                && node.bounds.height == before.bounds.height
                && (fitted
                    || node.children.len() != before.children.len()
                    || node.children.iter().zip(&before.children).any(|(a, b)| {
                        a.id != b.id || a.bounds != b.bounds || a.rotation != b.rotation
                    }))
            {
                found.push(node.id);
            }
        }
    }
    let Some(base) = base else {
        return false;
    };
    let mut groups = Vec::new();
    stale(&page.nodes, &base.nodes, base, &mut groups);
    let mut changed = false;
    for id in groups {
        let Some(group) = page.node(id) else {
            continue;
        };
        let Some(area) = union(group.children.iter().map(|child| around(child))) else {
            continue;
        };
        let bounds = group.bounds;
        // What it holds stays where it is, although the center it turns
        // around is another one.
        let fitted =
            crate::turn::resized(bounds, area.translated(bounds.x, bounds.y), group.rotation);
        if (area.x, area.y) == (0.0, 0.0)
            && (area.width, area.height) == (bounds.width, bounds.height)
        {
            continue;
        }
        let children: Vec<NodeId> = group.children.iter().map(|child| child.id).collect();
        for child in children {
            shift(page, child, -area.x, -area.y);
        }
        shift(page, id, fitted.x - bounds.x, fitted.y - bounds.y);
        if let Some(group) = page.node_mut(id) {
            group.bounds.width = area.width;
            group.bounds.height = area.height;
        }
        changed = true;
    }
    changed
}

/// Copy a page right after itself, with new identifiers.
pub(crate) fn duplicate_page(
    document: &mut Document,
    page: PageId,
    name: &str,
) -> Result<(), CommandError> {
    let at = document
        .pages
        .iter()
        .position(|own| own.id == page)
        .ok_or(CommandError::UnknownPage(page))?;
    if document.pages.len() >= MAX_PAGES {
        return Err(CommandError::TooManyPages);
    }
    let last = document.pages.iter().map(|page| page.id.0).max();
    let mut copy = (*document.pages[at]).clone();
    copy.id = PageId(
        last.unwrap_or(0)
            .checked_add(1)
            .ok_or(CommandError::OutOfIdentifiers)?,
    );
    copy.name = name.to_owned();
    let mut next = document.next_node_id;
    let mut pairs = Vec::new();
    let nodes = copy
        .nodes
        .iter()
        .map(|original| {
            let mut node = components::duplicate(original, &mut next);
            crate::command::pair_ids(original, &node, &mut pairs);
            crate::command::strip_mains(&mut node);
            SharedNode::from(node)
        })
        .collect();
    copy.nodes = nodes;
    let ids = pairs.into_iter().collect();
    copy.animation.rename_nodes(&ids);
    copy.prototype.rename_nodes(&ids);
    document.next_node_id = next;
    document.pages.insert(at + 1, SharedPage::from(copy));
    Ok(())
}
