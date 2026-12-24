//! The canvas of the prototypes: it answers to the pointer as the design
//! would, while its layers are chosen and moved as in the other modes.
//!
//! What is edited is always the state chosen in the panels. What the pointer
//! brings is only shown, over the initial one: another state holds still, to
//! be changed.

use super::*;

/// How far the pointer goes before a press is a drag, in logical pixels.
const DRAG: f32 = 3.0;

#[derive(Default)]
pub(super) struct LiveCanvas {
    /// What the pointer has brought, and in which page.
    preview: Option<(PageId, PrototypePreview)>,
    /// Where a press that may still be a click began.
    press: Option<Point<Pixels>>,
}

impl Shell {
    /// Whether the canvas answers to the pointer now.
    fn live_on(&self) -> bool {
        self.screen == Screen::Preview
            && self.tool == Tool::Move
            && !self.prototype_preview.has_transition()
            && (self.session.document().page(self.page)).is_some_and(|page| {
                !page.prototype.transitions.is_empty()
                    && self.prototype_preview.state() == page.prototype.initial
            })
    }

    /// What is shown instead of the state chosen, if the pointer brought
    /// something.
    fn live_shown(&self) -> Option<&PrototypePreview> {
        let page = self.session.document().page(self.page)?;
        let (of, live) = self.live.preview.as_ref()?;
        let away = live.has_transition() || live.state() != page.prototype.initial;
        (self.live_on() && *of == page.id && page.prototype.state(live.state()).is_some() && away)
            .then_some(live)
    }

    pub(super) fn live_away(&self) -> bool {
        self.live_shown().is_some()
    }

    /// The page as the canvas shows it.
    pub(super) fn page_on_canvas(&self) -> Option<SharedPage> {
        let moving = &self.prototype_preview;
        let own = (self.screen == Screen::Preview && moving.has_transition()).then_some(moving);
        if let Some(preview) = own.or_else(|| self.live_shown()) {
            let page = self.session.document().page(self.page)?;
            return preview.page_at(page, Instant::now()).map(SharedPage::from);
        }
        self.staged_now()
    }

    fn live_hit(&self, position: Point<Pixels>) -> Option<NodeId> {
        let (x, y) = self.pointer(position)?;
        hit_test(&*self.page_on_canvas()?, x, y)
    }

    /// Tell the prototype something of the pointer. Returns whether it
    /// changed.
    fn live_tell(
        &mut self,
        tell: impl FnOnce(&mut PrototypePreview, &Page) -> bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(page) = self.session.document().page(self.page) else {
            return false;
        };
        let known = (self.live.preview.take())
            .filter(|(of, live)| *of == page.id && page.prototype.state(live.state()).is_some());
        let (_, mut live) = known.unwrap_or_else(|| (page.id, PrototypePreview::new(page)));
        let changed = tell(&mut live, page);
        self.live.preview = Some((page.id, live));
        if changed {
            self.redraw(cx);
        }
        changed
    }

    /// Show the state chosen again. Returns whether another one was seen.
    pub(super) fn live_back(&mut self, cx: &mut Context<Self>) -> bool {
        let away = self.live_away();
        self.live = LiveCanvas::default();
        if away {
            self.redraw(cx);
        }
        away
    }

    /// The pointer moved, over the canvas or out of it.
    pub(super) fn live_follow(
        &mut self,
        event: &MouseMoveEvent,
        over: bool,
        cx: &mut Context<Self>,
    ) {
        if self.live.preview.is_none() && !over {
            return;
        }
        if !self.live_on() {
            self.live = LiveCanvas::default();
            return;
        }
        if event.pressed_button.is_some() {
            return;
        }
        // The handles of what is selected are where the state chosen has them.
        let hit = (over && self.grip_under(event.position).is_none())
            .then(|| self.live_hit(event.position))
            .flatten();
        self.live_tell(
            |live, page| live.pointer_moved(page, hit, Instant::now()),
            cx,
        );
    }

    pub(super) fn live_down(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        self.live.press = None;
        if !self.live_on() {
            return;
        }
        self.live.press = Some(event.position);
        let plain = !event.modifiers.shift && !event.modifiers.control;
        let hit = (plain && self.grip_under(event.position).is_none())
            .then(|| self.live_hit(event.position))
            .flatten();
        self.live_tell(
            |live, page| {
                live.pointer_down(page, hit);
                false
            },
            cx,
        );
    }

    /// Whether a press has not gone far enough to move anything. When it
    /// does, what is moved is what is edited, so that is what is seen.
    pub(super) fn live_holds(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        let Some(start) = self.live.press.filter(|_| event.dragging()) else {
            return false;
        };
        let far = event.position - start;
        if f32::from(far.x).hypot(f32::from(far.y)) < DRAG {
            return true;
        }
        self.live_back(cx);
        false
    }

    /// The end of a press that moved nothing is a click.
    pub(super) fn live_up(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        if self.live.press.take().is_none() || !self.live_on() {
            return;
        }
        let hit = self.live_hit(event.position);
        let fired = self.live_tell(|live, page| live.pointer_up(page, hit, Instant::now()), cx);
        // Out of everything it starts over.
        if !fired && hit.is_none() {
            self.live_back(cx);
        }
    }

    /// Whether the next frame has something new of it.
    pub(super) fn live_canvas_moving(&mut self, now: Instant) -> bool {
        let Some((_, live)) = &mut self.live.preview else {
            return false;
        };
        let moving = live.has_transition();
        if moving && !live.is_animating(now) {
            live.finish_transition(now);
        }
        moving
    }
}
