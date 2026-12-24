//! What the canvas shows and where the edits made on it go: the design, a
//! moment of its animation or a state of its prototype.

use super::*;
use crate::stage;
use designer_core::Property;

/// How far from a line the pointer still takes it, in logical pixels.
const REACH: f64 = 6.0;

impl Shell {
    /// Whether the layers of the canvas can be chosen and moved now: always,
    /// except while the prototype is being tried.
    pub(super) fn handles_layers(&self) -> bool {
        !self.testing
    }

    fn seen(&self, document: &Document) -> Option<SharedPage> {
        let page = document.pages.iter().find(|page| page.id == self.page)?;
        if self.showing_moment() && stage::moves(&page.animation) {
            return Some(page.at_time(self.animation.time_ms).into());
        }
        if self.screen == Screen::Preview && page.prototype.states.len() > 1 {
            let state = self.prototype_preview.state();
            return page.in_prototype_state(state).map(SharedPage::from);
        }
        Some(page.clone())
    }

    /// The page as it is seen, without the gesture in progress.
    pub(super) fn staged(&self) -> Option<SharedPage> {
        self.seen(self.session.document())
    }

    /// The page as it is seen, with the gesture in progress.
    pub(super) fn staged_now(&self) -> Option<SharedPage> {
        self.seen(self.document())
    }

    /// The operations of a gesture made on [`Self::staged`], as they are kept.
    pub(super) fn kept(&self, operations: Vec<Operation>) -> Vec<Operation> {
        let Some(page) = self.session.document().page(self.page) else {
            return operations;
        };
        if let Some(state) = self.edit_state() {
            return stage::in_state(page, state, operations);
        }
        if !self.showing_moment() || !stage::moves(&page.animation) {
            return operations;
        }
        let shown = page.at_time(self.animation.time_ms);
        stage::at_moment(
            page,
            &shown,
            operations,
            |id, property| self.is_animated(id, property),
            |id, property, value| self.moment_key(id, property, value),
        )
    }

    fn owner(&self, id: NodeId, property: Property) -> Option<Option<SequenceId>> {
        let page = self.session.document().page(self.page)?;
        let active = self.animation.active_sequence;
        stage::track_owner(
            &page.animation,
            active,
            self.animation.time_ms,
            id,
            property,
        )
    }

    /// Whether a property is seen as some track has it.
    pub(super) fn is_animated(&self, id: NodeId, property: Property) -> bool {
        self.owner(id, property).is_some()
    }

    /// The operation that keys a value at this moment in the track seen.
    pub(super) fn moment_key(
        &self,
        id: NodeId,
        property: Property,
        value: f64,
    ) -> Option<Operation> {
        let page = self.session.document().page(self.page)?;
        let place = self.time_in(page, self.owner(id, property)?);
        self.key_at(place, id, property, value)
    }

    /// Whether any of these layers has a place that changes with time or that
    /// belongs to a state, so that it cannot change of frame with a drag.
    pub(super) fn is_held(&self, nodes: &std::collections::HashSet<NodeId>) -> bool {
        self.screen == Screen::Preview
            || self.showing_moment()
                && nodes.iter().any(|id| {
                    [Property::X, Property::Y]
                        .into_iter()
                        .any(|property| self.is_animated(*id, property))
                })
    }

    /// The layer to take at a point, with some room around thin lines.
    pub(super) fn hit(&self, page: &Page, (x, y): (f64, f64)) -> Option<NodeId> {
        let zoom = self.canvas.borrow().zoom().unwrap_or(1.0);
        designer_render::document::hit_near(page, x, y, REACH / zoom)
    }

    /// Whether the shape of a layer changes with time and has no key now.
    pub(super) fn shape_between_keys(&self, id: NodeId) -> bool {
        self.showing_moment()
            && self.current_page().is_some_and(|page| {
                crate::path_edit::has_morph(page, id)
                    && crate::path_edit::morph_key(page, id, self.animation.time_ms).is_none()
            })
    }

    /// Start or stop trying the prototype.
    pub(super) fn set_testing(&mut self, testing: bool, cx: &mut Context<Self>) {
        self.testing = testing && self.screen == Screen::Preview;
        self.drag = None;
        self.preview = None;
        self.reset_prototype_preview();
        self.status = self
            .testing
            .then(|| Notice::lasting(strings::testing_prototype()));
        self.redraw(cx);
    }
}
