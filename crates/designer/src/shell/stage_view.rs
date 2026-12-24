//! What the canvas shows and where the edits made on it go: the design, a
//! moment of its animation or a state of its prototype.

use super::*;
use crate::stage;
use crate::timeline::Channel;
use designer_core::{PaintValue, Property};

/// How far from a line the pointer still takes it, in logical pixels.
const REACH: f64 = 6.0;

impl Shell {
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
        let kept = stage::at_moment(
            page,
            &shown,
            operations,
            |id, channel| self.is_animated(id, channel),
            |id, property, value| self.moment_key(id, property, value),
            |id, value| self.moment_paint(id, value),
            |id| stage::facing(page, self.animation.time_ms, id),
        );
        crate::route::splitting(page, kept)
    }

    pub(super) fn owner(&self, id: NodeId, channel: Channel) -> Option<Option<SequenceId>> {
        let page = self.session.document().page(self.page)?;
        let active = self.animation.active_sequence;
        stage::track_owner(&page.animation, active, self.animation.time_ms, id, channel)
    }

    /// The number of a property a layer has at the moment shown, without the
    /// turn its route gives it.
    pub(super) fn moment_value(&self, page: &Page, node: &Node, property: Property) -> f64 {
        let value = crate::timeline::value(node, property);
        if property == Property::Rotation {
            value - stage::facing(page, self.animation.time_ms, node.id)
        } else {
            value
        }
    }

    /// Whether a channel is seen as some track has it.
    pub(super) fn is_animated(&self, id: NodeId, channel: Channel) -> bool {
        self.owner(id, channel).is_some()
    }

    /// The operation that keys a value at this moment in the track seen.
    pub(super) fn moment_key(
        &self,
        id: NodeId,
        property: Property,
        value: f64,
    ) -> Option<Operation> {
        let page = self.session.document().page(self.page)?;
        let place = self.time_in(page, self.owner(id, Channel::Property(property))?);
        self.key_at(place, id, property, value)
    }

    /// The same for a fill, an outline or the effects.
    fn moment_paint(&self, id: NodeId, value: PaintValue) -> Option<Operation> {
        let page = self.session.document().page(self.page)?;
        let channel = Channel::Paint(value.part());
        let place = self.time_in(page, self.owner(id, channel)?);
        Some(self.paint_key_at(place, id, value))
    }

    /// Whether any of these layers has a place that changes with time or that
    /// belongs to a state, so that it cannot change of frame with a drag.
    pub(super) fn is_held(&self, nodes: &std::collections::HashSet<NodeId>) -> bool {
        self.screen == Screen::Preview
            || self.showing_moment()
                && nodes.iter().any(|id| {
                    [Property::X, Property::Y]
                        .into_iter()
                        .any(|property| self.is_animated(*id, Channel::Property(property)))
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
}
