//! Where the panels are: one arrangement for each interface and mode.
//!
//! They belong to the person and are stored with the preferences. What cannot
//! be read, is repeated or is missing goes back to its usual place, so a
//! damaged file never loses a panel.

use serde::{Deserialize, Serialize};

use crate::preferences::{Interface, PanelKind, PanelPlace, PanelSizes};

/// What the workspace is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Drawing.
    #[default]
    Design,
    /// The timeline.
    Animate,
    /// States and interactions.
    Prototype,
}

impl Mode {
    /// Every mode, in the order of the header.
    pub const ALL: [Self; 3] = [Self::Design, Self::Animate, Self::Prototype];
}

const INTERFACES: [Interface; 3] = [Interface::ByHand, Interface::Clear, Interface::Focus];

/// A side of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// The left one.
    Left,
    /// The right one.
    Right,
    /// The lower one, whose groups are side by side.
    Bottom,
}

impl Side {
    /// Every side.
    pub const ALL: [Self; 3] = [Self::Left, Self::Right, Self::Bottom];
}

/// Panels that share a place, one of them shown.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Group {
    /// The panels, in the order of their tabs.
    pub tabs: Vec<PanelKind>,
    /// Which tab is shown.
    #[serde(default)]
    pub shown: usize,
    /// How much of its side it takes, in logical pixels, if it was chosen.
    #[serde(default)]
    pub size: Option<f32>,
    /// Whether only its heading shows.
    #[serde(default)]
    pub folded: bool,
}

impl Group {
    /// A group with these panels, the first one shown.
    pub fn new(tabs: &[PanelKind]) -> Self {
        Self {
            tabs: tabs.to_vec(),
            ..Self::default()
        }
    }

    /// The panel that is shown.
    pub fn front(&self) -> Option<PanelKind> {
        self.tabs.get(self.shown).or(self.tabs.first()).copied()
    }

    /// Show a panel of the group.
    pub fn show(&mut self, kind: PanelKind) {
        if let Some(at) = self.tabs.iter().position(|tab| *tab == kind) {
            self.shown = at;
        }
    }

    fn drop_tab(&mut self, at: usize) {
        self.tabs.remove(at);
        if self.shown > at || self.shown >= self.tabs.len() {
            self.shown = self.shown.saturating_sub(1);
        }
    }
}

/// The groups of a side and how much room they take from the canvas.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Edge {
    /// The groups, from the top or from the left.
    pub groups: Vec<Group>,
    /// Width of a lateral side or height of the lower one, if it was chosen.
    pub size: Option<f32>,
}

/// Groups over the canvas, one under the other.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stack {
    /// The groups, from the top.
    pub groups: Vec<Group>,
    /// Its left edge as a fraction of the room it has, from 0 to 1.
    #[serde(default)]
    pub x: f32,
    /// Its top edge, in logical pixels from the top of the canvas.
    #[serde(default)]
    pub y: f32,
    /// Its width, if it was chosen.
    #[serde(default)]
    pub width: Option<f32>,
}

impl Stack {
    /// A stack with a single panel.
    pub fn new(kind: PanelKind, x: f32, y: f32) -> Self {
        Self {
            groups: vec![Group::new(&[kind])],
            x,
            y,
            width: None,
        }
    }

    /// The panel shown in the first group.
    pub fn front(&self) -> Option<PanelKind> {
        self.groups.first().and_then(Group::front)
    }

    /// Every panel in it.
    pub fn kinds(&self) -> Vec<PanelKind> {
        (self.groups.iter())
            .flat_map(|group| group.tabs.iter().copied())
            .collect()
    }
}

/// A panel among the sections of the properties.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Docked {
    /// Which one.
    pub kind: PanelKind,
    /// Under this many of [`PanelKind::SECTIONS`].
    #[serde(default)]
    pub under: u8,
    /// Whether only its title shows.
    #[serde(default)]
    pub folded: bool,
}

/// Where a closed panel comes back to.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// With another panel, as its last tab.
    With(PanelKind),
    /// Alone at a side, after this many groups.
    Side(Side, usize),
    /// Over the canvas, as in [`Stack`].
    Over(f32, f32),
}

/// A panel that is not shown, with what it had.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Closed {
    /// Which one.
    pub kind: PanelKind,
    /// Where it was.
    pub place: Place,
    /// The width of its stack or the size of its side.
    #[serde(default)]
    pub width: Option<f32>,
}

/// Where the panels are in one interface and mode.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Arrangement {
    /// What is at the left.
    pub left: Edge,
    /// What is at the right.
    pub right: Edge,
    /// What is under the canvas.
    pub bottom: Edge,
    /// What floats, the one on top last.
    pub floating: Vec<Stack>,
    /// What is among the sections of the properties.
    pub docked: Vec<Docked>,
    /// What was closed.
    pub closed: Vec<Closed>,
}

impl Arrangement {
    /// The one that comes with the app.
    pub fn usual(interface: Interface, mode: Mode) -> Self {
        use PanelKind as P;
        let list = if mode == Mode::Prototype {
            P::States
        } else {
            P::Pages
        };
        let properties = P::properties(mode);
        let edge = |groups: &[&[P]]| Edge {
            groups: groups.iter().map(|tabs| Group::new(tabs)).collect(),
            size: None,
        };
        let mut own = Self::default();
        let away = |kind, place| Closed {
            kind,
            place,
            width: None,
        };
        if mode == Mode::Animate {
            own.bottom = edge(&[&[P::Timeline]]);
        }
        match interface {
            Interface::ByHand => {
                own.left = edge(&[&[list], &[P::Layers]]);
                own.right = edge(&[&[properties]]);
                match mode {
                    Mode::Design => {}
                    Mode::Animate => {
                        own.left = edge(&[&[P::Layers]]);
                        own.bottom = edge(&[&[P::Timeline, P::Curves]]);
                        own.closed = vec![away(list, Place::Side(Side::Left, 0))];
                    }
                    Mode::Prototype => own.right = edge(&[&[properties, P::Live]]),
                }
            }
            Interface::Clear => {
                let mut tree = Stack::new(P::Layers, 0.0, 0.0);
                tree.groups[0].tabs.push(list);
                own.floating = vec![tree, Stack::new(properties, 1.0, 0.0)];
            }
            Interface::Focus => {
                own.closed = vec![
                    away(P::Layers, Place::Over(0.0, 0.0)),
                    away(list, Place::With(P::Layers)),
                    away(properties, Place::Over(1.0, 0.0)),
                ];
            }
        }
        own
    }

    /// Everything at hand, but at the right.
    pub fn at_right(mode: Mode) -> Self {
        let mut own = Self::usual(Interface::ByHand, mode);
        let mut left = std::mem::take(&mut own.left.groups);
        // The layers first, with the rest in tabs after them.
        left.sort_by_key(|group| !group.tabs.contains(&PanelKind::Layers));
        let tabs: Vec<PanelKind> = left.into_iter().flat_map(|group| group.tabs).collect();
        let mut lists = Group::new(&tabs);
        lists.size = Some(441.0);
        own.right.groups.insert(0, lists);
        for closed in &mut own.closed {
            closed.place = Place::With(PanelKind::Layers);
        }
        own
    }

    /// The same panels in another mode, each with what it has there.
    pub fn for_mode(&self, interface: Interface, from: Mode, to: Mode) -> Self {
        let mut own = self.clone();
        let list = |mode| {
            if mode == Mode::Prototype {
                PanelKind::States
            } else {
                PanelKind::Pages
            }
        };
        let changes = [
            (PanelKind::properties(from), PanelKind::properties(to)),
            (list(from), list(to)),
        ];
        let change = |kind: &mut PanelKind| {
            if let Some((_, other)) = changes.iter().find(|(old, _)| old == kind) {
                *kind = *other;
            }
        };
        own.groups_mut()
            .flat_map(|group| &mut group.tabs)
            .for_each(change);
        for closed in &mut own.closed {
            change(&mut closed.kind);
            if let Place::With(other) = &mut closed.place {
                change(other);
            }
        }
        own.clean(interface, to);
        own
    }

    /// Whether what is seen is in the same places. Which tab is shown and
    /// where something closed was do not count.
    pub fn same(&self, other: &Self) -> bool {
        let seen = |own: &Self| {
            let mut own = own.clone();
            own.closed.clear();
            own.groups_mut().for_each(|group| group.shown = 0);
            own
        };
        seen(self) == seen(other)
    }

    /// A side.
    pub fn edge(&self, side: Side) -> &Edge {
        match side {
            Side::Left => &self.left,
            Side::Right => &self.right,
            Side::Bottom => &self.bottom,
        }
    }

    /// A side, to change it.
    pub fn edge_mut(&mut self, side: Side) -> &mut Edge {
        match side {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
            Side::Bottom => &mut self.bottom,
        }
    }

    /// Every group, at the sides and floating.
    pub fn groups(&self) -> impl Iterator<Item = &Group> {
        (Side::ALL.into_iter())
            .flat_map(|side| &self.edge(side).groups)
            .chain(self.floating.iter().flat_map(|stack| &stack.groups))
    }

    fn groups_mut(&mut self) -> impl Iterator<Item = &mut Group> {
        (self.left.groups.iter_mut())
            .chain(&mut self.right.groups)
            .chain(&mut self.bottom.groups)
            .chain(self.floating.iter_mut().flat_map(|stack| &mut stack.groups))
    }

    /// The group a panel is in.
    pub fn group_mut(&mut self, kind: PanelKind) -> Option<&mut Group> {
        self.groups_mut().find(|group| group.tabs.contains(&kind))
    }

    /// The side a panel is at, and in which group.
    pub fn at(&self, kind: PanelKind) -> Option<(Side, usize)> {
        Side::ALL.into_iter().find_map(|side| {
            let groups = &self.edge(side).groups;
            let at = groups.iter().position(|g| g.tabs.contains(&kind))?;
            Some((side, at))
        })
    }

    /// The stack a panel floats in.
    pub fn stack(&self, kind: PanelKind) -> Option<&Stack> {
        (self.floating.iter()).find(|stack| stack.groups.iter().any(|g| g.tabs.contains(&kind)))
    }

    /// Whether a panel is among the sections of the properties.
    pub fn is_docked(&self, kind: PanelKind) -> bool {
        self.docked.iter().any(|docked| docked.kind == kind)
    }

    /// Whether a panel is open, wherever it is.
    pub fn holds(&self, kind: PanelKind) -> bool {
        self.is_docked(kind) || self.groups().any(|group| group.tabs.contains(&kind))
    }

    /// The size of the side, or the width of the stack, a panel is in or was
    /// in when it was closed.
    pub fn across_mut(&mut self, kind: PanelKind) -> Option<&mut Option<f32>> {
        let has = |groups: &[Group]| groups.iter().any(|group| group.tabs.contains(&kind));
        for edge in [&mut self.left, &mut self.right, &mut self.bottom] {
            if has(&edge.groups) {
                return Some(&mut edge.size);
            }
        }
        if let Some(stack) = self.floating.iter_mut().find(|stack| has(&stack.groups)) {
            return Some(&mut stack.width);
        }
        (self.closed.iter_mut())
            .find(|closed| closed.kind == kind)
            .map(|closed| &mut closed.width)
    }

    /// The size of [`Self::across_mut`].
    pub fn across(&self, kind: PanelKind) -> Option<f32> {
        let has = |groups: &[Group]| groups.iter().any(|group| group.tabs.contains(&kind));
        (Side::ALL.into_iter())
            .map(|side| self.edge(side))
            .find(|edge| has(&edge.groups))
            .map(|edge| edge.size)
            .or_else(|| self.stack(kind).map(|stack| stack.width))
            .or_else(|| {
                let closed = self.closed.iter().find(|closed| closed.kind == kind);
                closed.map(|closed| closed.width)
            })
            .flatten()
    }

    /// Take a panel out of where it is.
    pub fn take(&mut self, kind: PanelKind) {
        for group in self.groups_mut() {
            if let Some(at) = group.tabs.iter().position(|tab| *tab == kind) {
                group.drop_tab(at);
            }
        }
        self.docked.retain(|docked| docked.kind != kind);
        self.closed.retain(|closed| closed.kind != kind);
        self.drop_empty();
    }

    fn drop_empty(&mut self) {
        for side in Side::ALL {
            let groups = &mut self.edge_mut(side).groups;
            groups.retain(|group| !group.tabs.is_empty());
        }
        for stack in &mut self.floating {
            stack.groups.retain(|group| !group.tabs.is_empty());
        }
        self.floating.retain(|stack| !stack.groups.is_empty());
    }

    /// Leave a panel alone over the canvas, on top.
    pub fn float(&mut self, kind: PanelKind, x: f32, y: f32) {
        self.take(kind);
        self.floating.push(Stack::new(kind, x, y));
    }

    /// Put the stack of a panel over the others.
    pub fn raise(&mut self, kind: PanelKind) {
        let has = |stack: &Stack| stack.groups.iter().any(|g| g.tabs.contains(&kind));
        if let Some(at) = self.floating.iter().position(has) {
            let stack = self.floating.remove(at);
            self.floating.push(stack);
        }
    }

    /// Dock a panel right after something in the properties, or first.
    pub fn dock(&mut self, kind: PanelKind, after: Option<PanelKind>) {
        let folded = (self.docked.iter()).any(|docked| docked.kind == kind && docked.folded);
        self.take(kind);
        let at = after.and_then(|after| self.docked.iter().position(|own| own.kind == after));
        let section = after.and_then(|after| PanelKind::SECTIONS.iter().position(|s| *s == after));
        let under = match (at, section) {
            (Some(at), _) => self.docked[at].under,
            (None, Some(section)) => section as u8 + 1,
            (None, None) => 0,
        };
        let docked = Docked {
            kind,
            under,
            folded,
        };
        // After a section it goes before the others that are there.
        self.docked.insert(at.map_or(0, |at| at + 1), docked);
    }

    /// What is carried by the tab of a panel, or by the empty part of its
    /// heading: then its whole group and, if it floats, what is joined to it.
    pub fn lift(&self, kind: PanelKind, whole: bool) -> Stack {
        let has = |group: &&Group| group.tabs.contains(&kind);
        let over = self.stack(kind);
        let mut lifted = match over {
            Some(stack) if whole => stack.clone(),
            _ => {
                let group = self.groups().find(has).filter(|_| whole);
                let mut lifted = Stack::new(kind, 0.0, 0.0);
                if let Some(group) = group {
                    lifted.groups = vec![group.clone()];
                }
                lifted
            }
        };
        lifted.width = match over {
            Some(stack) => stack.width,
            // The height of the lower side is not a width.
            None => (self
                .left
                .groups
                .iter()
                .any(|g| has(&g))
                .then_some(self.left.size))
            .or_else(|| {
                self.right
                    .groups
                    .iter()
                    .any(|g| has(&g))
                    .then_some(self.right.size)
            })
            .flatten(),
        };
        if over.is_none() || !whole {
            for group in &mut lifted.groups {
                group.size = None;
            }
        }
        lifted
    }

    /// Take everything of a stack out of where it is.
    pub fn take_all(&mut self, stack: &Stack) {
        for kind in stack.kinds() {
            self.take(kind);
        }
        // What comes next to an empty side starts with its usual size.
        for side in Side::ALL {
            let edge = self.edge_mut(side);
            if edge.groups.is_empty() {
                edge.size = None;
            }
        }
    }

    /// Add what is carried to the tabs of the group of another panel.
    pub fn join(&mut self, stack: &Stack, with: PanelKind) {
        self.take_all(stack);
        if let Some(group) = self.group_mut(with) {
            group.tabs.extend(stack.kinds());
            if let Some(front) = stack.front() {
                group.show(front);
            }
        }
    }

    /// Put what is carried at a side, before the group in that position once
    /// it has been taken.
    pub fn at_side(&mut self, stack: &Stack, side: Side, at: usize) {
        self.take_all(stack);
        let edge = self.edge_mut(side);
        if edge.groups.is_empty() && side != Side::Bottom {
            edge.size = stack.width;
        }
        let at = at.min(edge.groups.len());
        let groups = stack.groups.iter().map(|group| Group {
            size: None,
            folded: false,
            ..group.clone()
        });
        edge.groups.splice(at..at, groups);
    }

    /// Join what is carried to the stack of another panel, under or over its
    /// group.
    pub fn attach(&mut self, stack: &Stack, to: PanelKind, under: bool) {
        self.take_all(stack);
        let place = self.floating.iter().enumerate().find_map(|(index, own)| {
            let at = own.groups.iter().position(|g| g.tabs.contains(&to))?;
            Some((index, at + usize::from(under)))
        });
        if let Some((index, at)) = place {
            let groups = &mut self.floating[index].groups;
            groups.splice(at..at, stack.groups.iter().cloned());
        }
    }

    /// Leave what is carried over the canvas, on top.
    pub fn land(&mut self, stack: &Stack, x: f32, y: f32) {
        self.take_all(stack);
        let own = Stack {
            x,
            y,
            ..stack.clone()
        };
        self.floating.push(own);
    }

    /// Close a panel, remembering where it was. A section goes back to the
    /// properties.
    pub fn close(&mut self, kind: PanelKind) {
        let closed = (self.place_of(kind)).filter(|_| !kind.is_section());
        let width = self.lift(kind, false).width;
        self.take(kind);
        if let Some(place) = closed {
            self.closed.push(Closed { kind, place, width });
        }
    }

    /// Open a panel where it was when it was closed. Returns whether it was
    /// known.
    pub fn reopen(&mut self, kind: PanelKind) -> bool {
        let Some(at) = self.closed.iter().position(|closed| closed.kind == kind) else {
            return false;
        };
        let closed = self.closed.remove(at);
        if let Place::With(other) = closed.place
            && !self.holds(other)
            && !PanelKind::MAIN.contains(&kind)
        {
            return false;
        }
        self.put(kind, closed.place, closed.width);
        true
    }

    /// Put a panel that is nowhere in a place.
    fn put(&mut self, kind: PanelKind, place: Place, width: Option<f32>) {
        match place {
            Place::With(other) => {
                if let Some(group) = self.group_mut(other) {
                    group.tabs.push(kind);
                    group.show(kind);
                } else if let Some(at) = (self.closed.iter())
                    .find(|closed| closed.kind == other)
                    .map(|closed| closed.place)
                    .filter(|place| !matches!(place, Place::With(_)))
                {
                    // Alone, where the other one would be.
                    self.put(kind, at, width);
                } else {
                    let edge = &mut self.left;
                    edge.groups.push(Group::new(&[kind]));
                }
            }
            Place::Side(side, at) => {
                let edge = self.edge_mut(side);
                if edge.groups.is_empty() {
                    edge.size = width;
                }
                let at = at.min(edge.groups.len());
                edge.groups.insert(at, Group::new(&[kind]));
            }
            Place::Over(x, y) => {
                // It would hide one that is right there.
                let there = |stack: &&mut Stack| (stack.x, stack.y) == (x, y);
                if let Some(group) = (self.floating.iter_mut().find(there))
                    .and_then(|stack| stack.groups.first_mut())
                {
                    group.tabs.push(kind);
                    group.show(kind);
                    return;
                }
                let mut stack = Stack::new(kind, x, y);
                stack.width = width;
                self.floating.push(stack);
            }
        }
    }

    /// Where a panel is, to come back to it.
    fn place_of(&self, kind: PanelKind) -> Option<Place> {
        let shared = |group: &Group| group.tabs.iter().find(|tab| **tab != kind).copied();
        for side in Side::ALL {
            for (at, group) in self.edge(side).groups.iter().enumerate() {
                if group.tabs.contains(&kind) {
                    return Some(shared(group).map_or(Place::Side(side, at), Place::With));
                }
            }
        }
        let stack = self.stack(kind)?;
        let group = stack.groups.iter().find(|group| group.tabs.contains(&kind));
        let with = group.and_then(shared);
        Some(with.map_or(Place::Over(stack.x, stack.y), Place::With))
    }

    /// Make it hold what this mode has, each panel once.
    fn clean(&mut self, interface: Interface, mode: Mode) {
        let finite = |size: &mut Option<f32>| {
            *size = size.filter(|size| size.is_finite() && *size > 0.0);
        };
        for side in Side::ALL {
            finite(&mut self.edge_mut(side).size);
        }
        self.floating
            .retain(|stack| stack.x.is_finite() && stack.y.is_finite());
        for stack in &mut self.floating {
            finite(&mut stack.width);
        }
        let mut seen = std::collections::HashSet::new();
        for group in self.groups_mut() {
            finite(&mut group.size);
            let front = group.front();
            // A section leaves the properties only to float.
            (group.tabs).retain(|kind| kind.belongs(mode) && seen.insert(*kind));
            let shown = group.tabs.iter().position(|kind| Some(*kind) == front);
            group.shown = shown.unwrap_or(0);
        }
        self.docked.retain(|docked| {
            let kind = docked.kind;
            let may = !kind.is_section() && !PanelKind::MAIN.contains(&kind);
            may && kind.belongs(mode) && seen.insert(kind)
        });
        self.closed.retain_mut(|closed| {
            finite(&mut closed.width);
            let place = match closed.place {
                Place::Over(x, y) => x.is_finite() && y.is_finite(),
                Place::With(other) => other != closed.kind,
                Place::Side(..) => true,
            };
            place && closed.kind.belongs(mode) && seen.insert(closed.kind)
        });
        self.drop_empty();
        let usual = Self::usual(interface, mode);
        for kind in PanelKind::MAIN {
            if !kind.belongs(mode) || seen.contains(&kind) {
                continue;
            }
            if let Some(closed) = usual.closed.iter().find(|closed| closed.kind == kind) {
                self.closed.push(*closed);
            } else if let Some(place) = usual.place_of(kind) {
                self.put(kind, place, None);
            }
        }
    }
}

/// How many arrangements a person can keep.
pub const MAX_KEPT: usize = 24;
/// The longest name of one.
const MAX_KEPT_NAME: usize = 40;

/// An arrangement that the person kept with a name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    /// Its name.
    pub name: String,
    /// The interface it is for.
    pub interface: Interface,
    /// The mode it was kept in.
    pub mode: Mode,
    /// Where the panels are.
    pub panels: Arrangement,
}

impl Kept {
    /// A name nobody has: the word and a number.
    pub fn next_name(kept: &[Self], word: &str) -> String {
        (1..)
            .map(|number| format!("{word} {number}"))
            .find(|name| kept.iter().all(|own| own.name != *name))
            .unwrap_or_default()
    }

    /// Change its name. An empty one leaves it as it was.
    pub fn rename(&mut self, name: &str) {
        let name: String = name.trim().chars().take(MAX_KEPT_NAME).collect();
        if !name.is_empty() {
            self.name = name;
        }
    }

    /// Its panels in a mode.
    pub fn panels_for(&self, mode: Mode) -> Arrangement {
        self.panels.for_mode(self.interface, self.mode, mode)
    }
}

/// What the person kept. One that cannot be read is left out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "serde_json::Value")]
pub struct KeptList(pub Vec<Kept>);

impl From<serde_json::Value> for KeptList {
    fn from(value: serde_json::Value) -> Self {
        let serde_json::Value::Array(entries) = value else {
            return Self::default();
        };
        let entries = entries.into_iter().filter_map(|entry| {
            let mut kept: Kept = serde_json::from_value(entry).ok()?;
            kept.panels.clean(kept.interface, kept.mode);
            (!kept.name.trim().is_empty()).then_some(kept)
        });
        Self(entries.take(MAX_KEPT).collect())
    }
}

/// The arrangement of every interface and mode.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "serde_json::Value", into = "Vec<Arranged>")]
pub struct Arrangements([[Arrangement; 3]; 3]);

#[derive(Serialize, Deserialize)]
struct Arranged {
    interface: Interface,
    mode: Mode,
    panels: Arrangement,
}

impl Default for Arrangements {
    fn default() -> Self {
        Self(INTERFACES.map(|interface| Mode::ALL.map(|mode| Arrangement::usual(interface, mode))))
    }
}

/// Read what can be read. What is not there is as usual.
impl From<serde_json::Value> for Arrangements {
    fn from(value: serde_json::Value) -> Self {
        let mut all = Self::default();
        let serde_json::Value::Array(entries) = value else {
            return all;
        };
        for entry in entries {
            if let Ok(entry) = serde_json::from_value::<Arranged>(entry) {
                let mut panels = entry.panels;
                panels.clean(entry.interface, entry.mode);
                *all.of_mut(entry.interface, entry.mode) = panels;
            }
        }
        all
    }
}

impl From<Arrangements> for Vec<Arranged> {
    fn from(all: Arrangements) -> Self {
        (INTERFACES.into_iter().zip(all.0))
            .flat_map(|(interface, modes)| {
                (Mode::ALL.into_iter().zip(modes)).map(move |(mode, panels)| Arranged {
                    interface,
                    mode,
                    panels,
                })
            })
            .collect()
    }
}

impl Arrangements {
    /// What was kept before there were arrangements, one list and one set of
    /// sizes for everything.
    pub fn from_old(open: &[PanelPlace], sizes: PanelSizes) -> Self {
        let mut all = Self::default();
        for interface in INTERFACES {
            for mode in Mode::ALL {
                let own = all.of_mut(interface, mode);
                for (kind, size) in [
                    (PanelKind::Layers, sizes.layers),
                    (PanelKind::properties(mode), sizes.inspector),
                    (PanelKind::Timeline, sizes.timeline),
                ] {
                    if let Some(across) = own.across_mut(kind) {
                        *across = size;
                    }
                }
                if interface == Interface::ByHand && mode != Mode::Animate {
                    own.left.groups[0].size = sizes.pages;
                }
                for (at, place) in open.iter().enumerate() {
                    if open[..at].iter().any(|other| other.kind == place.kind) {
                        continue;
                    }
                    own.take(place.kind);
                    match place.docked {
                        Some(under) => own.docked.push(Docked {
                            kind: place.kind,
                            under,
                            folded: place.folded,
                        }),
                        None => {
                            // It was a part of what the layers and the
                            // properties of the clear canvas left between them.
                            let x = if interface == Interface::Clear {
                                0.22 + 0.55 * place.x
                            } else {
                                place.x
                            };
                            (own.floating).push(Stack::new(place.kind, x, place.y));
                        }
                    }
                }
                own.clean(interface, mode);
            }
        }
        all
    }

    /// The one of an interface and mode.
    pub fn of(&self, interface: Interface, mode: Mode) -> &Arrangement {
        &self.0[interface as usize][mode as usize]
    }

    /// The one of an interface and mode, to change it.
    pub fn of_mut(&mut self, interface: Interface, mode: Mode) -> &mut Arrangement {
        &mut self.0[interface as usize][mode as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PanelKind as P;

    fn place(kind: P, x: f32, y: f32, docked: Option<u8>) -> PanelPlace {
        PanelPlace {
            kind,
            x,
            y,
            docked,
            folded: false,
        }
    }

    fn all() -> impl Iterator<Item = (Interface, Mode)> {
        (INTERFACES.into_iter()).flat_map(|interface| Mode::ALL.map(|mode| (interface, mode)))
    }

    /// How many times each panel is somewhere.
    fn times(own: &Arrangement, kind: P) -> usize {
        own.groups()
            .flat_map(|group| &group.tabs)
            .chain(own.docked.iter().map(|docked| &docked.kind))
            .chain(own.closed.iter().map(|closed| &closed.kind))
            .filter(|own| **own == kind)
            .count()
    }

    #[test]
    fn at_the_right_nothing_is_left_at_the_left() {
        for mode in Mode::ALL {
            let own = Arrangement::at_right(mode);
            assert!(own.left.groups.is_empty());
            assert_eq!(own.right.groups[0].front(), Some(PanelKind::Layers));
            assert!(
                own.right.groups[1]
                    .tabs
                    .contains(&PanelKind::properties(mode))
            );
            let mut clean = own.clone();
            clean.clean(Interface::ByHand, mode);
            assert_eq!(clean, own);
        }
    }

    #[test]
    fn a_kept_one_has_in_each_mode_what_it_needs() {
        let kept = Kept {
            name: "Mía 1".into(),
            interface: Interface::ByHand,
            mode: Mode::Design,
            panels: Arrangement::at_right(Mode::Design),
        };
        assert_eq!(kept.panels_for(Mode::Design), kept.panels);
        let states = kept.panels_for(Mode::Prototype);
        assert!(states.left.groups.is_empty());
        assert_eq!(
            states.right.groups[0].tabs,
            [PanelKind::Layers, PanelKind::States]
        );
        assert_eq!(states.right.groups[1].tabs, [PanelKind::Interactions]);
        let animate = kept.panels_for(Mode::Animate);
        assert!(animate.holds(PanelKind::Timeline));
        assert!(animate.holds(PanelKind::Properties));
    }

    #[test]
    fn a_shown_tab_or_a_closed_place_is_the_same_arrangement() {
        let own = Arrangement::usual(Interface::ByHand, Mode::Animate);
        let mut other = own.clone();
        other.bottom.groups[0].show(PanelKind::Curves);
        other.closed.clear();
        assert!(own.same(&other));
        other.left.size = Some(300.0);
        assert!(!own.same(&other));
    }

    #[test]
    fn names_of_kept_ones_are_not_repeated() {
        let mut kept = Kept {
            name: Kept::next_name(&[], "Mía"),
            interface: Interface::Clear,
            mode: Mode::Design,
            panels: Arrangement::default(),
        };
        assert_eq!(kept.name, "Mía 1");
        assert_eq!(Kept::next_name(std::slice::from_ref(&kept), "Mía"), "Mía 2");
        kept.rename("  ");
        assert_eq!(kept.name, "Mía 1");
        kept.rename(" Dos árboles ");
        assert_eq!(kept.name, "Dos árboles");
        assert_eq!(Kept::next_name(&[kept], "Mía"), "Mía 1");
    }

    #[test]
    fn a_damaged_kept_one_does_not_lose_the_others() {
        let good = Kept {
            name: "Mía 1".into(),
            interface: Interface::ByHand,
            mode: Mode::Design,
            panels: Arrangement::at_right(Mode::Design),
        };
        let list = KeptList(vec![good]);
        let mut value = serde_json::to_value(&list).unwrap();
        value
            .as_array_mut()
            .unwrap()
            .insert(0, serde_json::json!({"name": 3}));
        assert_eq!(serde_json::from_value::<KeptList>(value).unwrap(), list);
        let bad = serde_json::from_value::<KeptList>(serde_json::json!("x")).unwrap();
        assert!(bad.0.is_empty());
    }

    #[test]
    fn every_mode_has_its_panels_once() {
        let usual = Arrangements::default();
        for (interface, mode) in all() {
            for kind in P::MAIN {
                let there = times(usual.of(interface, mode), kind);
                assert_eq!(there, usize::from(kind.belongs(mode)), "{kind:?} {mode:?}");
            }
        }
    }

    #[test]
    fn it_is_read_as_it_was_written() {
        let mut own = Arrangements::default();
        let panels = own.of_mut(Interface::ByHand, Mode::Animate);
        panels.float(P::Curves, 0.5, 30.0);
        panels.left.size = Some(300.0);
        let text = serde_json::to_string(&own).expect("writes");
        let read: Arrangements = serde_json::from_str(&text).expect("reads");
        assert_eq!(read, own);
    }

    #[test]
    fn old_preferences_keep_their_panels_and_sizes() {
        let sizes = PanelSizes {
            pages: Some(90.0),
            layers: Some(300.0),
            inspector: Some(320.0),
            timeline: Some(400.0),
        };
        let open = [
            place(P::Colors, 0.25, 40.0, None),
            place(P::Map, 0.0, 0.0, Some(2)),
            place(P::Curves, 1.0, 12.0, None),
        ];
        let own = Arrangements::from_old(&open, sizes);
        for (interface, mode) in all() {
            let own = own.of(interface, mode);
            assert_eq!(own.across(P::Layers), Some(300.0));
            assert_eq!(own.across(P::properties(mode)), Some(320.0));
            assert_eq!(own.holds(P::Colors), mode == Mode::Design);
            assert_eq!(own.holds(P::Curves), mode == Mode::Animate);
            assert_eq!(own.docked[0].under, 2);
        }
        let animate = own.of(Interface::ByHand, Mode::Animate);
        assert_eq!(animate.bottom.size, Some(400.0));
        assert!(!animate.holds(P::Pages) && animate.stack(P::Curves).is_some());
        let design = own.of(Interface::ByHand, Mode::Design);
        assert_eq!(design.left.groups[0].size, Some(90.0));
        let design = own.of(Interface::Clear, Mode::Design);
        let colors = design.stack(P::Colors).expect("floats");
        // Between the layers and the properties, that now float in the same room.
        assert!((colors.x - 0.3575).abs() < 1e-5 && colors.y == 40.0);
        let focus = own.of(Interface::Focus, Mode::Design);
        assert_eq!(focus.stack(P::Colors).map(|own| own.x), Some(0.25));
    }

    #[test]
    fn a_tab_of_a_closed_panel_opens_where_that_one_would() {
        for interface in [Interface::Clear, Interface::Focus] {
            let mut own = Arrangement::usual(interface, Mode::Prototype);
            for kind in [P::States, P::Layers] {
                if own.holds(kind) {
                    own.close(kind);
                }
            }
            assert!(own.reopen(P::States));
            assert!(own.stack(P::States).is_some(), "{interface:?}");
            assert!(own.left.groups.is_empty());
            // And that one joins it, instead of hiding it.
            assert!(own.reopen(P::Layers));
            let stack = own.stack(P::States).expect("floats");
            assert_eq!(stack.kinds(), [P::States, P::Layers]);
        }
    }

    #[test]
    fn what_is_missing_or_repeated_goes_back_to_its_place() {
        let read: Arrangements = serde_json::from_str(
            r#"[{"interface":"by_hand","mode":"design","panels":{
                "left":{"groups":[{"tabs":["layers","layers","timeline"],"shown":7}],"size":-4},
                "right":{"groups":[{"tabs":["layers"]},{"tabs":[]}]},
                "floating":[{"groups":[{"tabs":["fill"]}],"x":0.5}],
                "docked":[{"kind":"fill"},{"kind":"colors","under":3}]}},
               {"interface":"clear","mode":"design","panels":{"left":{"groups":[{"tabs":["new"]}]}}},
               7]"#,
        )
        .expect("reads");
        let own = read.of(Interface::ByHand, Mode::Design);
        assert_eq!(own.left.size, None);
        let left: Vec<_> = own.left.groups.iter().map(|g| g.tabs.clone()).collect();
        assert_eq!(left, [vec![P::Pages], vec![P::Layers]]);
        assert_eq!(own.left.groups[1].shown, 0);
        assert_eq!(own.right.groups, [Group::new(&[P::Properties])]);
        assert!(own.stack(P::Fill).is_some());
        let docked: Vec<_> = own.docked.iter().map(|docked| docked.kind).collect();
        assert_eq!(docked, [P::Colors]);
        let usual = Arrangements::default();
        for (interface, mode) in all().skip(1) {
            assert_eq!(read.of(interface, mode), usual.of(interface, mode));
        }
        let odd: Arrangements = serde_json::from_str("3").expect("reads");
        assert_eq!(odd, usual);
    }

    #[test]
    fn a_closed_panel_stays_closed() {
        let mut own = Arrangements::default();
        let panels = own.of_mut(Interface::ByHand, Mode::Design);
        panels.take(P::Pages);
        panels.closed.push(Closed {
            kind: P::Pages,
            place: Place::Side(Side::Left, 0),
            width: None,
        });
        let text = serde_json::to_string(&own).expect("writes");
        let read: Arrangements = serde_json::from_str(&text).expect("reads");
        assert!(!read.of(Interface::ByHand, Mode::Design).holds(P::Pages));
    }

    #[test]
    fn docking_goes_right_after_what_is_pointed_at() {
        let mut own = Arrangement::default();
        own.dock(P::Colors, None);
        assert_eq!(own.docked[0].under, 0);
        own.dock(P::Styles, Some(P::Colors));
        own.dock(P::Align, Some(P::Place));
        own.dock(P::Images, Some(P::Place));
        own.docked[0].folded = true;
        let kinds = |own: &Arrangement| -> Vec<_> {
            own.docked.iter().map(|own| (own.kind, own.under)).collect()
        };
        assert_eq!(
            kinds(&own),
            [
                (P::Images, 1),
                (P::Align, 1),
                (P::Colors, 0),
                (P::Styles, 0)
            ]
        );
        own.dock(P::Images, Some(P::Colors));
        assert_eq!(
            kinds(&own),
            [
                (P::Align, 1),
                (P::Colors, 0),
                (P::Images, 0),
                (P::Styles, 0)
            ]
        );
        assert!(own.docked[2].folded);
        own.float(P::Images, 0.0, 0.0);
        assert!(!own.is_docked(P::Images) && own.holds(P::Images));
    }

    fn tabs(edge: &Edge) -> Vec<Vec<P>> {
        edge.groups.iter().map(|group| group.tabs.clone()).collect()
    }

    /// What the page «3 · Animación en A mano» of the drawing does.
    #[test]
    fn panels_move_beside_others_and_join_them() {
        let mut own = Arrangement::usual(Interface::ByHand, Mode::Design);
        own.left.size = Some(300.0);
        let layers = own.lift(P::Layers, false);
        assert_eq!(layers.width, Some(300.0));
        own.at_side(&layers, Side::Right, 0);
        assert_eq!(tabs(&own.right), [[P::Layers], [P::Properties]]);
        assert_eq!(tabs(&own.left), [[P::Pages]]);
        let pages = own.lift(P::Pages, false);
        own.join(&pages, P::Layers);
        assert_eq!(
            tabs(&own.right),
            [vec![P::Layers, P::Pages], vec![P::Properties]]
        );
        assert_eq!(own.right.groups[0].front(), Some(P::Pages));
        assert_eq!(own.left, Edge::default());
        // The heading takes both.
        let both = own.lift(P::Layers, true);
        own.at_side(&both, Side::Left, 3);
        assert_eq!(tabs(&own.left), [[P::Layers, P::Pages]]);
        assert_eq!(own.left.groups[0].front(), Some(P::Pages));
    }

    #[test]
    fn floating_panels_are_joined_and_moved_together() {
        let mut own = Arrangement::usual(Interface::Clear, Mode::Design);
        own.floating[1].groups[0].size = Some(200.0);
        let properties = own.lift(P::Properties, true);
        own.attach(&properties, P::Pages, true);
        assert_eq!(own.floating.len(), 1);
        assert_eq!(own.floating[0].groups[1].size, Some(200.0));
        let both = own.lift(P::Layers, true);
        assert_eq!(both.kinds(), [P::Layers, P::Pages, P::Properties]);
        own.land(&both, 0.5, 90.0);
        assert_eq!((own.floating.len(), own.floating[0].y), (1, 90.0));
        let one = own.lift(P::Properties, false);
        own.land(&one, 0.0, 0.0);
        assert_eq!(own.floating.len(), 2);
    }

    #[test]
    fn a_closed_panel_comes_back_to_where_it_was() {
        for (interface, mode) in all() {
            let usual = Arrangement::usual(interface, mode);
            for kind in usual.groups().flat_map(|group| group.tabs.clone()) {
                let mut own = usual.clone();
                own.close(kind);
                assert!(!own.holds(kind));
                assert!(own.reopen(kind), "{kind:?}");
                assert_eq!(own.place_of(kind), usual.place_of(kind), "{kind:?}");
                assert!(own.closed.iter().all(|closed| closed.kind != kind));
            }
        }
        let mut own = Arrangement::usual(Interface::ByHand, Mode::Design);
        own.float(P::Fill, 0.0, 0.0);
        own.close(P::Fill);
        assert!(!own.reopen(P::Fill));
    }

    #[test]
    fn taking_the_shown_tab_shows_the_one_beside_it() {
        let mut own = Arrangement::usual(Interface::Clear, Mode::Design);
        own.group_mut(P::Pages).expect("there").shown = 1;
        own.take(P::Pages);
        assert_eq!(own.floating[0].front(), Some(P::Layers));
        own.take(P::Layers);
        assert_eq!(own.floating.len(), 1);
    }
}
