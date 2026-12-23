//! Where the keyboard goes.

use super::*;

pub(super) type FocusListener =
    Box<dyn FnMut(Option<u64>, Option<u64>, &mut Window, &mut App) -> bool>;

/// A place for the keyboard focus.
#[derive(Clone, Debug)]
pub struct FocusHandle {
    id: u64,
    index: isize,
    stop: bool,
}

impl PartialEq for FocusHandle {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}
impl Eq for FocusHandle {}

impl FocusHandle {
    pub(crate) fn new(id: u64) -> Self {
        Self {
            id,
            index: 0,
            stop: false,
        }
    }
    pub(crate) fn id(&self) -> u64 {
        self.id
    }
    /// Its turn with the Tab key. It also makes the key stop here.
    pub fn tab_index(mut self, index: isize) -> Self {
        (self.index, self.stop) = (index, true);
        self
    }
    /// Whether the Tab key stops here.
    pub fn tab_stop(mut self, stop: bool) -> Self {
        self.stop = stop;
        self
    }
    /// Take the focus.
    pub fn focus(&self, window: &mut Window) {
        window.focus(self);
    }
    /// Whether it has the focus.
    pub fn is_focused(&self, window: &Window) -> bool {
        window.focus == Some(self.id)
    }
    /// Whether it or something inside has the focus.
    pub fn contains_focused(&self, window: &Window, _cx: &App) -> bool {
        let nodes = &window.shown.keys;
        path(nodes, window.focus)
            .iter()
            .any(|at| nodes[*at].focus == Some(self.id))
            || self.is_focused(window)
    }
}

impl Window {
    /// Tell who asked that the focus moved. It leaves with the window too.
    pub(super) fn report_focus(&mut self, cx: &mut App) {
        let focus = self.focus.filter(|_| self.active);
        let before = std::mem::replace(&mut self.reported_focus, focus);
        if before == focus {
            return;
        }
        let mut listeners = std::mem::take(&mut self.focus_listeners);
        listeners.retain_mut(|(alive, listener)| alive.get() && listener(before, focus, self, cx));
        listeners.append(&mut self.focus_listeners);
        self.focus_listeners = listeners;
    }

    pub(crate) fn on_focus_change(&mut self, listener: FocusListener) -> Subscription {
        let subscription = Subscription::new();
        self.focus_listeners
            .push((subscription.alive.clone(), listener));
        subscription
    }

    /// Give the keyboard focus to something.
    pub fn focus(&mut self, handle: &FocusHandle) {
        if self.focus != Some(handle.id) {
            self.focus = Some(handle.id);
            self.refresh();
        }
    }
    /// Move the focus to the next place where the Tab key stops.
    pub fn focus_next(&mut self) {
        self.move_focus(true);
    }
    /// Move the focus to the previous place where the Tab key stops.
    pub fn focus_prev(&mut self) {
        self.move_focus(false);
    }
    pub(super) fn move_focus(&mut self, forward: bool) {
        let mut stops: Vec<_> = self
            .shown
            .tab_stops
            .iter()
            .filter(|stop| stop.stop)
            .collect();
        stops.sort_by_key(|stop| stop.index);
        let count = stops.len();
        if count == 0 {
            return;
        }
        let at = stops.iter().position(|stop| Some(stop.id) == self.focus);
        let to = match (at, forward) {
            (Some(at), true) => (at + 1) % count,
            (Some(at), false) => (at + count - 1) % count,
            (None, true) => 0,
            (None, false) => count - 1,
        };
        let handle = stops[to].clone();
        self.focus(&handle);
    }
    /// What has the focus.
    pub fn focused(&self, _cx: &App) -> Option<FocusHandle> {
        self.focus.map(FocusHandle::new)
    }
    pub(crate) fn add_tab_stop(&mut self, handle: &FocusHandle) {
        self.next.tab_stops.push(handle.clone());
    }
}
