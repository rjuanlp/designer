//! Who hears the pointer and the keys.

use super::*;

pub(super) type MouseListener = Box<dyn FnMut(&dyn Any, DispatchPhase, &mut Window, &mut App)>;
pub(super) type KeyListener = Box<dyn Fn(&KeyDownEvent, &mut Window, &mut App)>;
pub(super) type KeyUpListener = Box<dyn Fn(&KeyUpEvent, &mut Window, &mut App)>;
pub(super) type ActionListener = Box<dyn Fn(&dyn Any, &mut Window, &mut App)>;

/// Whether an area keeps the mouse from what is behind it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HitboxBehavior {
    /// It does not.
    #[default]
    Normal,
    /// It does.
    BlockMouse,
}

/// An area that knows whether the pointer is over it.
#[derive(Clone, Debug)]
pub struct Hitbox {
    id: usize,
    /// Its place, without what is cut.
    pub bounds: Bounds<Pixels>,
    behavior: HitboxBehavior,
}

impl Hitbox {
    pub(crate) fn index(&self) -> usize {
        self.id
    }
    /// Whether the pointer is over it, with nothing in front.
    pub fn is_hovered(&self, window: &Window) -> bool {
        window.hovered.contains(&self.id)
    }
}

/// What an element does with the keyboard.
#[derive(Default)]
pub(crate) struct Keys {
    pub contexts: Vec<SharedString>,
    pub down: Vec<KeyListener>,
    pub up: Vec<KeyUpListener>,
    pub actions: Vec<(TypeId, ActionListener)>,
}

impl Keys {
    pub(super) fn is_empty(&self) -> bool {
        self.contexts.is_empty()
            && self.down.is_empty()
            && self.up.is_empty()
            && self.actions.is_empty()
    }
}

pub(super) struct KeyNode {
    parent: Option<usize>,
    pub(super) focus: Option<u64>,
    keys: Keys,
}

/// The places that hear a key, from the focus out. Without focus it is the
/// outermost.
pub(super) fn path(nodes: &[KeyNode], focus: Option<u64>) -> Vec<usize> {
    let focused = focus.and_then(|focus| nodes.iter().rposition(|n| n.focus == Some(focus)));
    let first = focused.or((!nodes.is_empty()).then_some(0));
    std::iter::successors(first, |at| nodes[*at].parent).collect()
}

/// The areas under a point, from the front to the first that blocks.
pub(super) fn hit(hitboxes: &[Hitbox], at: Point<Pixels>) -> Vec<usize> {
    let mut found = Vec::new();
    for hitbox in hitboxes.iter().rev() {
        if hitbox.bounds.contains(&at) {
            found.push(hitbox.id);
            if hitbox.behavior == HitboxBehavior::BlockMouse {
                break;
            }
        }
    }
    found
}

impl Window {
    /// An area that knows whether the pointer is over it.
    pub fn insert_hitbox(&mut self, bounds: Bounds<Pixels>, behavior: HitboxBehavior) -> Hitbox {
        let hitbox = Hitbox {
            id: self.next.hitboxes.len(),
            bounds: bounds.intersect(&self.mask),
            behavior,
        };
        self.next.hitboxes.push(hitbox.clone());
        hitbox
    }
    /// Draw again when the pointer enters or leaves an area.
    pub(crate) fn watch_hover(&mut self, hitbox: &Hitbox) {
        self.next.watched.push(hitbox.id);
    }
    /// The area of the closest group with a name.
    pub(crate) fn group(&self, name: &SharedString) -> Option<Hitbox> {
        let found = self.groups.iter().rev().find(|(group, _)| group == name);
        found.map(|(_, id)| self.next.hitboxes[*id].clone())
    }
    pub(crate) fn add_tip(&mut self, hitbox: &Hitbox, id: GlobalElementId, tip: TipBuilder) {
        self.next.tips.push((hitbox.id, id, tip));
    }
    /// What tells about the element under the pointer.
    pub(crate) fn tip_under(&self) -> Option<GlobalElementId> {
        let mut tips = self.shown.tips.iter().rev();
        tips.find(|(hitbox, ..)| self.hovered.contains(hitbox))
            .map(|(_, id, _)| *id)
    }
    pub(crate) fn tip_of(&self, id: GlobalElementId) -> Option<TipBuilder> {
        let mut tips = self.next.tips.iter();
        tips.find(|(_, of, _)| *of == id)
            .map(|(.., tip)| tip.clone())
    }
    /// The pointer over an area.
    pub fn set_cursor_style(&mut self, style: CursorStyle, hitbox: &Hitbox) {
        self.next.cursors.push((hitbox.id, style));
    }
    pub(crate) fn cursor(&self) -> CursorStyle {
        let cursors = &self.shown.cursors;
        // Those further in were added later.
        (cursors.iter().rev())
            .find(|(id, _)| self.hovered.contains(id))
            .map_or(CursorStyle::Arrow, |(_, style)| *style)
    }

    /// Hear a kind of mouse event until the next frame.
    pub fn on_mouse_event<E: 'static>(
        &mut self,
        mut listener: impl FnMut(&E, DispatchPhase, &mut Window, &mut App) + 'static,
    ) {
        self.next.mouse.push((
            TypeId::of::<E>(),
            Box::new(move |event, phase, window, cx| {
                if let Some(event) = event.downcast_ref() {
                    listener(event, phase, window, cx);
                }
            }),
        ));
    }
    pub(crate) fn dispatch_mouse<E: 'static>(&mut self, event: &E, cx: &mut App) {
        let kind = TypeId::of::<E>();
        let mut listeners = std::mem::take(&mut self.shown.mouse);
        (cx.propagate, self.default_prevented) = (true, false);
        for (of, listener) in &mut listeners {
            if *of == kind && cx.propagate {
                listener(event, DispatchPhase::Capture, self, cx);
            }
        }
        for (of, listener) in listeners.iter_mut().rev() {
            if *of == kind && cx.propagate {
                listener(event, DispatchPhase::Bubble, self, cx);
            }
        }
        self.shown.mouse = listeners;
    }
    /// The pointer moved to a place.
    pub(crate) fn move_mouse(&mut self, to: Point<Pixels>) {
        self.mouse = to;
        let hovered = hit(&self.shown.hitboxes, to);
        let before = std::mem::replace(&mut self.hovered, hovered);
        let changed = |id: &usize| before.contains(id) != self.hovered.contains(id);
        if self.shown.watched.iter().any(changed) {
            self.dirty = true;
        }
    }

    pub(crate) fn enter_key_node(
        &mut self,
        focus: Option<&FocusHandle>,
        keys: Keys,
    ) -> Option<usize> {
        let outer = self.key_node;
        if focus.is_some() || !keys.is_empty() {
            self.next.keys.push(KeyNode {
                parent: outer,
                focus: focus.map(FocusHandle::id),
                keys,
            });
            self.key_node = Some(self.next.keys.len() - 1);
        }
        outer
    }
    pub(crate) fn leave_key_node(&mut self, outer: Option<usize>) {
        self.key_node = outer;
    }
    pub(crate) fn on_focused_key(&mut self, listener: KeyListener) {
        if let Some(node) = self.key_node {
            self.next.keys[node].keys.down.push(listener);
        }
    }
    /// Take who hears the keys while they do. Where each one is stays, so that
    /// they can ask what has the focus.
    fn lend_keys(&mut self) -> Vec<KeyNode> {
        let places = self.shown.keys.iter().map(|node| KeyNode {
            parent: node.parent,
            focus: node.focus,
            keys: Keys::default(),
        });
        let places = places.collect();
        std::mem::replace(&mut self.shown.keys, places)
    }
    /// Send a key from the focus out. Whatever nobody takes is written.
    pub(crate) fn dispatch_key(&mut self, event: &KeyDownEvent, cx: &mut App) {
        if self.prompt.is_some() {
            return self.prompt_key(&event.keystroke.key, event.keystroke.modifiers.shift);
        }
        let nodes = self.lend_keys();
        let path = path(&nodes, self.focus);
        let handled = self.dispatch_actions(event, &nodes, &path, cx);
        if !handled {
            (cx.propagate, self.default_prevented) = (true, false);
            for listener in path.iter().flat_map(|at| &nodes[*at].keys.down) {
                if cx.propagate {
                    listener(event, self, cx);
                }
            }
        }
        self.shown.keys = nodes;
        if !handled {
            self.write(event, cx);
        }
        cx.key_pressed(&event.keystroke, self);
    }
    /// Give the commands of a key until one of them is taken.
    pub(super) fn dispatch_actions(
        &mut self,
        event: &KeyDownEvent,
        nodes: &[KeyNode],
        path: &[usize],
        cx: &mut App,
    ) -> bool {
        let contexts: Vec<_> = path
            .iter()
            .map(|at| nodes[*at].keys.contexts.clone())
            .collect();
        for action in cx.keymap.commands(&event.keystroke, &contexts) {
            let action = action.as_any();
            for (kind, listener) in path.iter().flat_map(|at| &nodes[*at].keys.actions) {
                if *kind == action.type_id() {
                    // Who answers keeps it, unless they say otherwise.
                    cx.propagate = false;
                    listener(action, self, cx);
                    if !cx.propagate {
                        return true;
                    }
                }
            }
        }
        false
    }
    pub(crate) fn dispatch_key_up(&mut self, event: &KeyUpEvent, cx: &mut App) {
        let nodes = self.lend_keys();
        cx.propagate = true;
        for at in path(&nodes, self.focus) {
            for listener in &nodes[at].keys.up {
                if cx.propagate {
                    listener(event, self, cx);
                }
            }
        }
        self.shown.keys = nodes;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(id: usize, x: f32, behavior: HitboxBehavior) -> Hitbox {
        let bounds = Bounds::new(point(px(x), px(0.0)), size(px(10.0), px(10.0)));
        Hitbox {
            id,
            bounds,
            behavior,
        }
    }

    #[test]
    fn an_area_that_blocks_hides_those_behind() {
        let boxes = [
            area(0, 0.0, HitboxBehavior::Normal),
            area(1, 0.0, HitboxBehavior::BlockMouse),
            area(2, 0.0, HitboxBehavior::Normal),
        ];
        assert_eq!(hit(&boxes, point(px(5.0), px(5.0))), [2, 1]);
        assert!(hit(&boxes, point(px(50.0), px(5.0))).is_empty());
    }
}
