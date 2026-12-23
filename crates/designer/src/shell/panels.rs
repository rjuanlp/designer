//! The sizes that a panel has where it is not moved: the list of pages in a
//! narrow window, and the timeline of the clear canvas, whose edge is dragged.
use super::*;
use designer_engine::preferences::PanelKind;

/// Height of the draggable strip over the edge.
const GRIP: f32 = 7.0;
/// Height kept above the timeline for the bars and some canvas.
const ABOVE_TIMELINE: f32 = 320.0;
/// Shortest and tallest of each one.
const PAGES: (f32, f32) = (40.0, 480.0);
const TIMELINE: (f32, f32) = (160.0, 720.0);

/// The edge of the timeline being dragged.
#[derive(Clone, Copy)]
pub(super) struct Resize {
    /// Pointer position when the drag started.
    from: f32,
    /// Size when the drag started.
    size: f32,
}

/// The stored size within its limits, or the usual one.
fn within(size: Option<f32>, usual: f32, (min, max): (f32, f32)) -> f32 {
    (size.filter(|size| size.is_finite()))
        .unwrap_or(usual)
        .clamp(min, max)
}

/// The timeline in a window: one chosen in a large window never hides the
/// canvas in a small one.
fn timeline_shown(size: Option<f32>, window: f32) -> f32 {
    let size = within(size, metrics::TIMELINE_HEIGHT, TIMELINE);
    size.min((window - ABOVE_TIMELINE).max(TIMELINE.0))
}

impl Shell {
    /// The height of the list of pages, as it was left at hand.
    pub(super) fn pages_height(&self) -> f32 {
        let by_hand = self.pieces.all.of(Interface::ByHand, self.screen.mode());
        let list = (by_hand.groups()).find(|group| {
            let list = |kind: &PanelKind| matches!(kind, PanelKind::Pages | PanelKind::States);
            group.tabs.iter().any(list)
        });
        within(
            list.and_then(|group| group.size),
            metrics::PAGES_HEIGHT,
            PAGES,
        )
    }

    pub(super) fn timeline_height(&self, window: &Window) -> f32 {
        let height = self.free_area(window).3;
        timeline_shown(self.panels().across(PanelKind::Timeline), height)
    }

    /// Choose the height of the timeline, or go back to the usual one.
    fn set_timeline_height(&mut self, size: Option<f32>) {
        if let Some(stored) = self.panels_mut().across_mut(PanelKind::Timeline) {
            *stored = size;
        }
    }

    /// The draggable strip over the edge of the timeline, which must be
    /// positioned relative. A double click restores the default size.
    pub(super) fn timeline_grip(
        &self,
        size: f32,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let accent = rgb(palette.focus_ring);
        div()
            .id("resize-timeline")
            .absolute()
            .occlude()
            .top_0()
            .left_0()
            .w_full()
            .h(px(GRIP))
            .cursor_row_resize()
            .when(self.resize.is_some(), |this| this.bg(accent))
            .hover(|this| this.bg(accent))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    // Keep the focus where it was and the canvas out of it.
                    window.prevent_default();
                    cx.stop_propagation();
                    if event.click_count >= 2 {
                        this.resize = None;
                        this.set_timeline_height(None);
                        this.save_preferences(window);
                    } else {
                        this.resize = Some(Resize {
                            from: f32::from(event.position.y),
                            size,
                        });
                    }
                    cx.notify();
                }),
            )
    }

    /// Follow a drag of the edge.
    pub(super) fn resize_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(resize) = self.resize else {
            return;
        };
        if !event.dragging() {
            // The button was released outside the window.
            self.resize_end(window, cx);
            return;
        }
        // It grows upwards.
        let size = resize.size - (f32::from(event.position.y) - resize.from);
        self.set_timeline_height(Some(size.clamp(TIMELINE.0, TIMELINE.1).round()));
        cx.notify();
    }

    pub(super) fn resize_end(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.resize.take().is_some() {
            if self.panels().across(PanelKind::Timeline).is_some() {
                // Remember what is on screen, not a size the window cut short.
                let shown = self.timeline_height(window).round();
                self.set_timeline_height(Some(shown));
                self.save_preferences(window);
            }
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_is_the_usual_one_until_dragged_and_stays_in_its_limits() {
        assert_eq!(timeline_shown(None, 900.0), metrics::TIMELINE_HEIGHT);
        assert_eq!(
            timeline_shown(Some(f32::NAN), 900.0),
            metrics::TIMELINE_HEIGHT
        );
        assert_eq!(timeline_shown(Some(400.0), 900.0), 400.0);
        assert_eq!(within(Some(9000.0), metrics::PAGES_HEIGHT, PAGES), PAGES.1);
        // It leaves some canvas in a small window.
        assert_eq!(timeline_shown(Some(700.0), 700.0), 380.0);
        assert_eq!(timeline_shown(Some(700.0), 300.0), TIMELINE.0);
    }
}
