//! Panels the user can resize by dragging their edges.
use super::*;
use designer_engine::{
    arrangement::Mode,
    preferences::{PanelKind, PanelSizes},
};

/// Width or height of the draggable strip over a panel edge.
const GRIP: f32 = 7.0;
/// Narrowest canvas left between the side panels: the tool bar must fit.
const MIN_CANVAS: f32 = 362.0;
/// Height kept above the timeline for the bars and some canvas.
const ABOVE_TIMELINE: f32 = 320.0;

/// A panel with a draggable edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Panel {
    Pages,
    Layers,
    Inspector,
    Timeline,
}

impl Panel {
    fn id(self) -> &'static str {
        match self {
            Self::Pages => "resize-pages",
            Self::Layers => "resize-layers",
            Self::Inspector => "resize-inspector",
            Self::Timeline => "resize-timeline",
        }
    }

    /// Whether dragging changes a height instead of a width.
    fn vertical(self) -> bool {
        matches!(self, Self::Pages | Self::Timeline)
    }

    /// Smallest and largest size, before considering the window.
    fn limits(self) -> (f32, f32) {
        match self {
            Self::Pages => (40.0, 480.0),
            Self::Layers => (180.0, 560.0),
            Self::Inspector => (232.0, 560.0),
            Self::Timeline => (160.0, 720.0),
        }
    }

    fn default_size(self) -> f32 {
        match self {
            Self::Pages => metrics::PAGES_HEIGHT,
            Self::Layers => metrics::LAYERS_WIDTH,
            Self::Inspector => metrics::INSPECTOR_WIDTH,
            Self::Timeline => metrics::TIMELINE_HEIGHT,
        }
    }

    fn stored(self, sizes: &mut PanelSizes) -> &mut Option<f32> {
        match self {
            Self::Pages => &mut sizes.pages,
            Self::Layers => &mut sizes.layers,
            Self::Inspector => &mut sizes.inspector,
            Self::Timeline => &mut sizes.timeline,
        }
    }
}

/// A panel edge being dragged.
#[derive(Clone, Copy)]
pub(super) struct Resize {
    panel: Panel,
    /// Pointer position when the drag started, along the resized axis.
    from: f32,
    /// Size when the drag started.
    size: f32,
}

/// The size to show: the stored one within its limits and the window, so a
/// size chosen in a large window never hides the canvas in a small one.
fn shown_size(mut sizes: PanelSizes, panel: Panel, window: (f32, f32)) -> f32 {
    let mut wanted = |panel: Panel| {
        let (min, max) = panel.limits();
        panel
            .stored(&mut sizes)
            .filter(|size| size.is_finite())
            .unwrap_or(panel.default_size())
            .clamp(min, max)
    };
    let size = wanted(panel);
    match panel {
        Panel::Pages => size,
        Panel::Timeline => size.min((window.1 - ABOVE_TIMELINE).max(panel.limits().0)),
        Panel::Layers | Panel::Inspector => {
            let (layers, inspector) = (wanted(Panel::Layers), wanted(Panel::Inspector));
            let excess = (layers + inspector + MIN_CANVAS - window.0).max(0.0);
            // Both sides give way in proportion to what they can lose.
            let slack = |p: Panel, size: f32| size - p.limits().0;
            let total = slack(Panel::Layers, layers) + slack(Panel::Inspector, inspector);
            if excess <= 0.0 || total <= 0.0 {
                size
            } else {
                size - slack(panel, size) * (excess / total).min(1.0)
            }
        }
    }
}

impl Shell {
    /// The sizes chosen in the arrangement shown.
    fn sizes(&self) -> PanelSizes {
        let own = self.panels();
        // Only the panels at hand have a list of pages with its own height.
        let by_hand = self.pieces.all.of(Interface::ByHand, self.screen.mode());
        let list = (by_hand.groups()).find(|group| {
            let list = |kind: &PanelKind| matches!(kind, PanelKind::Pages | PanelKind::States);
            group.tabs.iter().any(list)
        });
        PanelSizes {
            pages: list.and_then(|group| group.size),
            layers: own.across(PanelKind::Layers),
            inspector: own.across(PanelKind::properties(self.screen.mode())),
            timeline: own.across(PanelKind::Timeline),
        }
    }

    /// Choose a size, or go back to the usual one.
    fn set_size(&mut self, panel: Panel, size: Option<f32>) {
        let mode = self.screen.mode();
        let stored = match panel {
            Panel::Pages => {
                let by_hand = self.pieces.all.of_mut(Interface::ByHand, mode);
                let list = if mode == Mode::Prototype {
                    PanelKind::States
                } else {
                    PanelKind::Pages
                };
                by_hand.group_mut(list).map(|group| &mut group.size)
            }
            Panel::Layers => self.panels_mut().across_mut(PanelKind::Layers),
            Panel::Inspector => (self.panels_mut()).across_mut(PanelKind::properties(mode)),
            Panel::Timeline => self.panels_mut().across_mut(PanelKind::Timeline),
        };
        if let Some(stored) = stored {
            *stored = size;
        }
    }

    pub(super) fn panel_size(&self, panel: Panel, window: &Window) -> f32 {
        let (_, _, width, height) = self.free_area(window);
        shown_size(self.sizes(), panel, (width, height))
    }

    /// The draggable strip over one edge of a panel, which must be
    /// positioned relative. A double click restores the default size.
    pub(super) fn grip(
        &self,
        panel: Panel,
        size: f32,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let accent = rgb(palette.focus_ring);
        let active = self.resize.is_some_and(|resize| resize.panel == panel);
        let strip = div().id(panel.id()).absolute().occlude();
        let strip = match panel {
            Panel::Pages => strip.bottom_0().left_0().w_full().h(px(GRIP)),
            Panel::Timeline => strip.top_0().left_0().w_full().h(px(GRIP)),
            Panel::Layers => strip.right_0().top_0().h_full().w(px(GRIP)),
            Panel::Inspector => strip.left_0().top_0().h_full().w(px(GRIP)),
        };
        let strip = if panel.vertical() {
            strip.cursor_row_resize()
        } else {
            strip.cursor_col_resize()
        };
        strip
            .when(active, |this| this.bg(accent))
            .hover(|this| this.bg(accent))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    // Keep the focus where it was and the canvas out of it.
                    window.prevent_default();
                    cx.stop_propagation();
                    if event.click_count >= 2 {
                        this.resize = None;
                        this.set_size(panel, None);
                        this.save_preferences(window);
                    } else {
                        let at = event.position;
                        this.resize = Some(Resize {
                            panel,
                            from: f32::from(if panel.vertical() { at.y } else { at.x }),
                            size,
                        });
                    }
                    cx.notify();
                }),
            )
    }

    /// Follow a panel edge drag.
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
        let at = event.position;
        let moved = f32::from(if resize.panel.vertical() { at.y } else { at.x }) - resize.from;
        // Panels at the right and at the bottom grow towards the start.
        let size = match resize.panel {
            Panel::Pages | Panel::Layers => resize.size + moved,
            Panel::Inspector | Panel::Timeline => resize.size - moved,
        };
        let (min, max) = resize.panel.limits();
        self.set_size(resize.panel, Some(size.clamp(min, max).round()));
        cx.notify();
    }

    pub(super) fn resize_end(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(resize) = self.resize.take() {
            // Remember what is on screen, not a size the window cut short.
            let shown = self.panel_size(resize.panel, window).round();
            if resize.panel.stored(&mut self.sizes()).is_some() {
                self.set_size(resize.panel, Some(shown));
                self.save_preferences(window);
            }
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: (f32, f32) = (1440.0, 900.0);

    #[test]
    fn panels_use_their_default_size_until_dragged() {
        let sizes = PanelSizes::default();
        assert_eq!(
            shown_size(sizes, Panel::Layers, WINDOW),
            metrics::LAYERS_WIDTH
        );
        let sizes = PanelSizes {
            layers: Some(400.0),
            timeline: Some(f32::NAN),
            ..sizes
        };
        assert_eq!(shown_size(sizes, Panel::Layers, WINDOW), 400.0);
        assert_eq!(
            shown_size(sizes, Panel::Timeline, WINDOW),
            metrics::TIMELINE_HEIGHT
        );
    }

    #[test]
    fn large_panels_give_way_to_the_canvas_in_a_small_window() {
        let sizes = PanelSizes {
            layers: Some(9000.0),
            inspector: Some(560.0),
            timeline: Some(700.0),
            ..PanelSizes::default()
        };
        for width in [metrics::NARROW_BREAKPOINT, 1000.0, 1440.0] {
            let window = (width, 700.0);
            let layers = shown_size(sizes, Panel::Layers, window);
            let inspector = shown_size(sizes, Panel::Inspector, window);
            assert!(width - layers - inspector >= MIN_CANVAS - 0.01, "{width}");
            assert!(layers >= Panel::Layers.limits().0);
            assert!(inspector >= Panel::Inspector.limits().0);
        }
        assert_eq!(shown_size(sizes, Panel::Timeline, (1000.0, 700.0)), 380.0);
    }
}
