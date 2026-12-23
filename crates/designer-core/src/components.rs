//! Components, variants and instances.
//!
//! Components are ordinary frames with a [`ComponentRole`]. A main
//! component ([`ComponentRole::Main`]) is the source; a component set
//! ([`ComponentRole::Set`]) is a frame grouping the variants of one
//! component; an instance ([`ComponentRole::Instance`]) is a frame whose
//! children are copies ([`ComponentRole::Copy`]) of its main component's
//! children. Every transaction rebuilds instances from their mains, keeping
//! each copy's identifier and the properties it overrides, so all existing
//! operations, the renderer and the exporter work on instances unchanged.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

use crate::{Document, Node, NodeId, NodeKind, SharedNode};

/// Most variant properties on one component.
pub const MAX_VARIANT_PROPERTIES: usize = 16;
/// Longest variant property name or value.
pub const MAX_VARIANT_CHARS: usize = 60;
/// Deepest chain of instances inside main components that is resolved.
pub const MAX_INSTANCE_DEPTH: usize = 8;

/// A property an instance or a copy keeps when its main component changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Overridable {
    /// Fill color.
    Fill,
    /// Stroke.
    Stroke,
    /// Shadows and blurs.
    Effects,
    /// Opacity.
    Opacity,
    /// Visibility.
    Visible,
    /// Text content.
    Text,
    /// Text style.
    TextStyle,
    /// Image scale mode.
    Image,
    /// Position, size and rotation. Recorded by the importer.
    Bounds,
    /// Auto layout and place in the parent's layout. Recorded by the importer.
    Layout,
    /// Corners, clipping, path or image: what kind of layer it is. Recorded
    /// by the importer.
    Shape,
    /// The layers it holds, such as those of a swapped nested instance.
    /// Recorded by the importer.
    Children,
}

/// The part a node plays in the component system.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "snake_case")]
pub enum ComponentRole {
    /// A main component.
    Main {
        /// Variant property values, such as `Estado` = `Hover`.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        properties: BTreeMap<String, String>,
    },
    /// A frame grouping the variants (main components) of one component.
    Set,
    /// An instance of a main component.
    Instance {
        /// The main component, possibly on another page. A missing main is
        /// allowed: the instance keeps its last content.
        main: NodeId,
        /// Properties of the instance frame itself that it overrides.
        #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
        overridden: BTreeSet<Overridable>,
    },
    /// A node inside an instance, copied from the main component.
    Copy {
        /// The main component's node it copies.
        source: NodeId,
        /// Properties it overrides.
        #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
        overridden: BTreeSet<Overridable>,
    },
}

impl ComponentRole {
    /// The overridden properties of an instance or copy.
    pub fn overridden(&self) -> Option<&BTreeSet<Overridable>> {
        match self {
            Self::Instance { overridden, .. } | Self::Copy { overridden, .. } => Some(overridden),
            _ => None,
        }
    }

    fn overridden_mut(&mut self) -> Option<&mut BTreeSet<Overridable>> {
        match self {
            Self::Instance { overridden, .. } | Self::Copy { overridden, .. } => Some(overridden),
            _ => None,
        }
    }
}

/// Whether variant properties are acceptable.
pub fn valid_properties(properties: &BTreeMap<String, String>) -> bool {
    properties.len() <= MAX_VARIANT_PROPERTIES
        && properties.iter().all(|(k, v)| {
            !k.trim().is_empty()
                && !v.trim().is_empty()
                && k.chars().count() <= MAX_VARIANT_CHARS
                && v.chars().count() <= MAX_VARIANT_CHARS
        })
}

/// Remember that an instance or copy overrides a property.
pub(crate) fn mark_override(node: &mut Node, property: Overridable) {
    if let Some(set) = node
        .component
        .as_mut()
        .and_then(ComponentRole::overridden_mut)
    {
        set.insert(property);
    }
}

/// Forget every override in a subtree.
pub(crate) fn reset_overrides(node: &mut Node) {
    if let Some(set) = node
        .component
        .as_mut()
        .and_then(ComponentRole::overridden_mut)
    {
        set.clear();
    }
    for child in &mut node.children {
        reset_overrides(child);
    }
}

/// Forget the overrides that only make sense for the current main.
pub(crate) fn forget_shape(node: &mut Node) {
    if let Some(set) = node
        .component
        .as_mut()
        .and_then(ComponentRole::overridden_mut)
    {
        set.retain(|property| {
            !matches!(
                property,
                Overridable::Bounds
                    | Overridable::Layout
                    | Overridable::Shape
                    | Overridable::Children
            )
        });
    }
    for child in &mut node.children {
        forget_shape(child);
    }
}

/// Turn an instance into plain nodes that no longer follow a main.
pub(crate) fn detach(node: &mut Node) {
    if matches!(
        node.component,
        Some(ComponentRole::Instance { .. } | ComponentRole::Copy { .. })
    ) {
        node.component = None;
    }
    for child in &mut node.children {
        detach(child);
    }
}

fn copy_property(from: &Node, to: &mut Node, property: Overridable) {
    match property {
        // A style link travels with the value it sets.
        Overridable::Fill => {
            to.fill = from.fill;
            to.gradient.clone_from(&from.gradient);
            to.styles.fill = from.styles.fill;
        }
        Overridable::Stroke => {
            to.stroke = from.stroke;
            to.styles.stroke = from.styles.stroke;
        }
        Overridable::Effects => to.effects.clone_from(&from.effects),
        Overridable::Opacity => to.opacity = from.opacity,
        Overridable::Visible => to.visible = from.visible,
        Overridable::Text => {
            if let (NodeKind::Text { content: f, .. }, NodeKind::Text { content: t, .. }) =
                (&from.kind, &mut to.kind)
            {
                t.clone_from(f);
            }
        }
        Overridable::TextStyle => {
            to.styles.text = from.styles.text;
            if let (NodeKind::Text { style: f, .. }, NodeKind::Text { style: t, .. }) =
                (&from.kind, &mut to.kind)
            {
                t.clone_from(f);
            }
        }
        Overridable::Bounds => {
            to.bounds = from.bounds;
            to.rotation = from.rotation;
        }
        Overridable::Layout => to.layout = from.layout,
        Overridable::Shape => to.kind.clone_from(&from.kind),
        Overridable::Children => to.children.clone_from(&from.children),
        Overridable::Image => {
            if let (NodeKind::Image { scale_mode: f, .. }, NodeKind::Image { scale_mode: t, .. }) =
                (&from.kind, &mut to.kind)
            {
                *t = *f;
            }
        }
    }
}

fn collect_mains(nodes: &[SharedNode], mains: &mut HashMap<NodeId, SharedNode>) {
    for node in nodes {
        if matches!(node.component, Some(ComponentRole::Main { .. })) {
            mains.insert(node.id, node.clone());
        }
        collect_mains(&node.children, mains);
    }
}

fn keeps_children(node: &Node) -> bool {
    node.component
        .as_ref()
        .and_then(ComponentRole::overridden)
        .is_some_and(|set| set.contains(&Overridable::Children))
}

/// Take every copy out of an instance's subtree, keyed by source.
fn take_copies(
    nodes: Vec<SharedNode>,
    copies: &mut HashMap<NodeId, Node>,
    by_name: &mut Vec<Node>,
) {
    for node in nodes {
        let mut node = node.into_node();
        if !keeps_children(&node) {
            let children = std::mem::take(&mut node.children);
            take_copies(children, copies, by_name);
        }
        match node.component {
            Some(ComponentRole::Copy { source, .. }) => {
                copies.insert(source, node);
            }
            _ => by_name.push(node),
        }
    }
}

struct Builder<'a> {
    copies: HashMap<NodeId, Node>,
    /// Copies whose source no longer exists, matched by name (after a
    /// variant swap, the new main's nodes have other identifiers).
    leftovers: Vec<Node>,
    next_id: &'a mut u64,
}

impl Builder<'_> {
    fn build(&mut self, main_child: &Node) -> Node {
        let previous = self.copies.remove(&main_child.id).or_else(|| {
            let index = self.leftovers.iter().position(|n| {
                n.name == main_child.name
                    && std::mem::discriminant(&n.kind) == std::mem::discriminant(&main_child.kind)
            })?;
            Some(self.leftovers.remove(index))
        });
        let mut node = main_child.clone();
        node.children = if previous.as_ref().is_some_and(keeps_children) {
            // Its own layers are copied below.
            Vec::new()
        } else {
            (main_child.children.iter())
                .map(|c| self.build(c).into())
                .collect()
        };
        let overridden = previous
            .as_ref()
            .and_then(|p| p.component.as_ref()?.overridden().cloned())
            .unwrap_or_default();
        node.id = match &previous {
            Some(p) => p.id,
            None => {
                let id = NodeId(*self.next_id);
                *self.next_id += 1;
                id
            }
        };
        // A mark is of each layer: it is not taken from the main component.
        node.mark = previous.as_ref().and_then(|previous| previous.mark);
        if let Some(previous) = &previous {
            for property in &overridden {
                copy_property(previous, &mut node, *property);
            }
        }
        node.component = Some(ComponentRole::Copy {
            source: main_child.id,
            overridden,
        });
        node
    }
}

/// Rebuild one instance from its main. Returns the identifiers of copies
/// that disappeared.
fn sync_instance(
    instance: &mut Node,
    mains: &HashMap<NodeId, SharedNode>,
    next_id: &mut u64,
) -> Vec<NodeId> {
    let Some(ComponentRole::Instance { main, overridden }) = instance.component.clone() else {
        return Vec::new();
    };
    let Some(main) = mains.get(&main) else {
        // Missing dependency: keep the last content.
        return Vec::new();
    };
    // The instance frame takes the main's appearance unless overridden; its
    // own size, position, name and place in its parent stay.
    let own = instance.clone();
    instance.kind = main.kind.clone();
    instance.fill = main.fill;
    instance.gradient.clone_from(&main.gradient);
    instance.stroke = main.stroke;
    instance.effects.clone_from(&main.effects);
    instance.opacity = main.opacity;
    instance.visible = main.visible;
    instance.layout.auto = main.layout.auto;
    for property in &overridden {
        copy_property(&own, instance, *property);
    }
    if overridden.contains(&Overridable::Children) {
        return Vec::new();
    }
    fn ids(nodes: &[SharedNode], out: &mut BTreeSet<NodeId>) {
        for n in nodes {
            out.insert(n.id);
            ids(&n.children, out);
        }
    }
    // Copies whose source still exists in the main are matched by source;
    // the others (after a variant swap) can still match by name.
    let mut copies = HashMap::new();
    let mut leftovers = Vec::new();
    take_copies(
        std::mem::take(&mut instance.children),
        &mut copies,
        &mut leftovers,
    );
    let mut present = BTreeSet::new();
    ids(&main.children, &mut present);
    let stale: Vec<NodeId> = copies
        .keys()
        .filter(|s| !present.contains(s))
        .copied()
        .collect();
    for source in stale {
        leftovers.extend(copies.remove(&source));
    }
    let mut builder = Builder {
        copies,
        leftovers,
        next_id,
    };
    instance.children = (main.children.iter())
        .map(|c| builder.build(c).into())
        .collect();
    let mut kept = BTreeSet::new();
    ids(&instance.children, &mut kept);
    let mut removed: Vec<NodeId> = builder
        .copies
        .into_values()
        .chain(builder.leftovers)
        .map(|n| n.id)
        .filter(|id| !kept.contains(id))
        .collect();
    removed.sort();
    removed
}

fn sync_nodes(
    nodes: &mut [SharedNode],
    mains: &HashMap<NodeId, SharedNode>,
    next_id: &mut u64,
    removed: &mut Vec<NodeId>,
) {
    for node in nodes {
        if matches!(node.component, Some(ComponentRole::Instance { .. })) {
            let before = [node.clone()];
            removed.extend(sync_instance(node, mains, next_id));
            // Keep sharing what came out the same.
            crate::model::share_equal(std::slice::from_mut(node), &before);
        } else if any_role(&node.children, |role| {
            matches!(role, ComponentRole::Instance { .. })
        }) {
            sync_nodes(&mut node.children, mains, next_id, removed);
        }
    }
}

fn any_role(nodes: &[SharedNode], wanted: fn(&ComponentRole) -> bool) -> bool {
    nodes
        .iter()
        .any(|node| node.component.as_ref().is_some_and(wanted) || any_role(&node.children, wanted))
}

/// Rebuild the instances of a document edited from `base` from their main
/// components. Nested instances (inside main components) settle over a few
/// passes. Removed copies are dropped from animation and prototype data.
///
/// Instances on untouched pages can only differ when a touched page holds
/// main components.
pub(crate) fn sync(document: &mut Document, base: &Document) {
    let is_main = |role: &ComponentRole| matches!(role, ComponentRole::Main { .. });
    let is_instance = |role: &ComponentRole| matches!(role, ComponentRole::Instance { .. });
    for _ in 0..MAX_INSTANCE_DEPTH {
        let mains_touched = document
            .pages
            .iter()
            .any(|page| !base.shares(page) && any_role(&page.nodes, is_main));
        let stale: Vec<usize> = (0..document.pages.len())
            .filter(|index| {
                let page = &document.pages[*index];
                (mains_touched || !base.shares(page)) && any_role(&page.nodes, is_instance)
            })
            .collect();
        if stale.is_empty() {
            return;
        }
        let mut mains = HashMap::new();
        for page in &document.pages {
            collect_mains(&page.nodes, &mut mains);
        }
        if mains.is_empty() {
            return;
        }
        let mut next_id = document.next_node_id;
        let mut changed = false;
        for index in stale {
            let before = document.pages[index].clone();
            let page = &mut *document.pages[index];
            let mut removed = Vec::new();
            sync_nodes(&mut page.nodes, &mains, &mut next_id, &mut removed);
            if !removed.is_empty() {
                page.animation.remove_nodes(&removed);
                page.prototype.remove_nodes(&removed);
            }
            if document.pages[index] == before {
                // Keep sharing what came out the same.
                document.pages[index] = before;
            } else {
                changed = true;
            }
        }
        document.next_node_id = next_id;
        if !changed {
            return;
        }
    }
}

/// Whether `main` (a main component's id) occurs as `id` or contains it,
/// so placing an instance of `main` at `id` would nest it in itself.
pub(crate) fn contains(node: &Node, id: NodeId) -> bool {
    node.id == id || node.children.iter().any(|c| contains(c, id))
}

/// A deep copy of a subtree with fresh identifiers; instance copies keep
/// their sources so they stay linked.
pub(crate) fn duplicate(node: &Node, next_id: &mut u64) -> Node {
    let mut copy = node.clone();
    copy.id = NodeId(*next_id);
    *next_id += 1;
    copy.children = node
        .children
        .iter()
        .map(|c| duplicate(c, next_id).into())
        .collect();
    copy
}

/// Check roles in a tree: mains, sets and instances are frames, a main is
/// never inside another main or an instance, and copies only live inside
/// instances. Returns the first offending node.
pub(crate) fn validate_roles(
    nodes: &[SharedNode],
    inside_instance: bool,
    inside_main: bool,
) -> Result<(), NodeId> {
    for node in nodes {
        let frame = matches!(node.kind, NodeKind::Frame { .. });
        let (instance, main) = match &node.component {
            None => (inside_instance, inside_main),
            Some(ComponentRole::Copy { .. }) if inside_instance => (true, inside_main),
            Some(ComponentRole::Copy { .. }) => return Err(node.id),
            Some(ComponentRole::Main { properties })
                if frame && !inside_main && !inside_instance && valid_properties(properties) =>
            {
                (false, true)
            }
            Some(ComponentRole::Set) if frame && !inside_instance => (false, inside_main),
            Some(ComponentRole::Instance { .. }) if frame => (true, inside_main),
            Some(_) => return Err(node.id),
        };
        validate_roles(&node.children, instance, main)?;
    }
    Ok(())
}
