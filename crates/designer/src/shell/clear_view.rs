//! The clear interface: the canvas takes the whole window and everything else
//! floats over it.

use super::*;
use crate::motion;
use designer_engine::preferences::Interface;

/// Distance from the edge of the window, and between what floats.
const EDGE: f32 = metrics::FLOAT_MARGIN;
/// Height of the cards at the top.
pub(super) const CARD: f32 = 44.0;
/// Where the panels begin.
pub(super) const UNDER: f32 = EDGE + CARD + EDGE;
/// Size of a miniature, and of its tile.
pub(super) const MINI: (f32, f32) = (52.0, 34.0);
const TILE: (f32, f32) = (60.0, 58.0);
/// How far the miniatures go for each line of the wheel.
const WHEEL: f32 = 24.0;
/// How far the pieces travel when the interface changes.
const DISTANCE: f32 = 28.0;

/// What floats, over the canvas.
pub(super) fn card(palette: &Palette) -> Div {
    div()
        .absolute()
        .occlude()
        .overflow_hidden()
        .rounded(px(metrics::RADIUS_L))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.panel))
        .shadow(vec![raised_shadow(palette, 1.5)])
}

/// Height of a list with these rows, up to the room there is.
fn list_height(rows: usize, room: f32) -> f32 {
    let row = metrics::ROW_STEP;
    (rows.max(1) as f32 * row).min(room.max(row))
}

impl Shell {
    /// Whether the clear interface is shown. A narrow window has no room for
    /// anything else than its own.
    pub(super) fn is_clear(&self, mode: LayoutMode) -> bool {
        mode == LayoutMode::Wide && !self.home && self.interface == Interface::Clear
    }

    /// Whether the miniatures of the pages may be on screen.
    pub(super) fn shows_miniatures(&self) -> bool {
        self.interface != Interface::ByHand
    }

    pub(super) fn interface_moving(&mut self) -> bool {
        let enabled = motion::enabled();
        self.interface_since =
            (self.interface_since).filter(|since| enabled && since.elapsed() < motion::OPEN);
        self.interface_since.is_some()
    }

    /// How much is left of the way of the pieces after the interface changed,
    /// and how much they are seen.
    pub(super) fn arrival(&self) -> (f32, f32) {
        let at = self.interface_since.map_or(1.0, |since| {
            motion::brake(since.elapsed().as_secs_f32() / motion::OPEN.as_secs_f32())
        });
        ((1.0 - at) * DISTANCE, at)
    }

    /// Where the choice of interface opens: from the right and from the top.
    pub(super) fn chooser_corner(&self, mode: LayoutMode) -> (f32, f32) {
        let (_, top) = self.bar_room();
        if self.is_clear(mode) {
            let right = EDGE + header::SWITCH.0 + metrics::SPACE_M + EDGE;
            (right, top + EDGE + CARD + 6.0)
        } else {
            (metrics::SPACE_M, top + metrics::HEADER_HEIGHT + 6.0)
        }
    }

    pub(super) fn clear_space(
        &self,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let (left, top, width, height) = self.free_area(window);
        let layers = self.panel_size(panels::Panel::Layers, window);
        let inspector = self.panel_size(panels::Panel::Inspector, window);
        let timeline = if self.screen == Screen::Animate {
            self.panel_size(panels::Panel::Timeline, window)
        } else {
            0.0
        };
        // What is over the timeline, with its margin.
        let bottom = if timeline > 0.0 { timeline + EDGE } else { 0.0 };
        let stage = (
            (EDGE + layers, EDGE + CARD),
            (
                width - layers - inspector - 2.0 * EDGE,
                height - EDGE - CARD - bottom,
            ),
        );
        let (away, seen) = self.arrival();
        let room = height - UNDER - bottom - EDGE;
        let band = palette.on_band();
        let project = card(palette)
            .left(px(EDGE - away))
            .top(px(EDGE))
            .w(px(layers))
            .h(px(CARD))
            .opacity(seen)
            .flex()
            .items_center()
            .gap(px(metrics::SPACE_XS))
            .px(px(metrics::SPACE_XS))
            .bg(rgb(palette.band))
            .border_color(rgb(palette.band))
            .text_color(rgb(band.text))
            .child(self.documents_button(&band, palette, cx))
            .child(self.file_button(&band, palette, cx).flex_1());
        let (interface, settings) = self.window_buttons(palette, cx);
        let switch = header::SWITCH.0 + metrics::SPACE_M;
        let modes = card(palette)
            .right(px(EDGE - away))
            .top(px(EDGE))
            .w(px(switch))
            .h(px(CARD))
            .opacity(seen)
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(palette.band))
            .border_color(rgb(palette.band))
            .child(self.mode_switch(&band, cx));
        let commands = card(palette)
            .right(px(2.0 * EDGE - 4.0 + switch - away))
            .top(px(EDGE))
            .h(px(CARD))
            .opacity(seen)
            .flex()
            .items_center()
            .px(px(metrics::SPACE_S))
            .gap(px(metrics::SPACE_XS))
            .bg(rgb(palette.raised))
            .children(self.history_buttons(palette, cx))
            .child(interface)
            .child(settings);
        let status = self.status.clone().map(|status| {
            div()
                .absolute()
                .left(px(stage.0.0))
                .top(px(UNDER))
                .w(px(stage.1.0))
                .flex()
                .justify_center()
                .child(
                    card(palette)
                        .relative()
                        .max_w(px(420.0))
                        .px(px(metrics::SPACE_M))
                        .py(px(metrics::SPACE_S))
                        .bg(rgb(palette.raised))
                        .text_size(px(metrics::TEXT_S))
                        .child(status),
                )
        });
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(self.staged_canvas((left, top), stage, (width, height), window, palette, cx))
            .children(status)
            .child(project)
            .child(commands)
            .child(modes)
            .child(
                self.floating_layers(window, layers, room, palette, cx)
                    .left(px(EDGE - away))
                    .top(px(UNDER))
                    .opacity(seen),
            )
            .children(
                self.floating_properties(inspector, room, palette, cx)
                    .map(|properties| {
                        properties
                            .right(px(EDGE - away))
                            .top(px(UNDER))
                            .opacity(seen)
                    }),
            )
            .when(timeline > 0.0, |this| {
                this.child(
                    card(palette)
                        .left(px(EDGE))
                        .right(px(EDGE))
                        .bottom(px(EDGE - away))
                        .opacity(seen)
                        .child(
                            self.timeline(LayoutMode::Wide, timeline, palette, cx)
                                .border_color(rgb(palette.panel)),
                        )
                        .child(self.grip(panels::Panel::Timeline, timeline, palette, cx)),
                )
            })
    }

    /// The properties, only while there is something to show in them.
    pub(super) fn floating_properties(
        &self,
        width: f32,
        room: f32,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if self.selection.is_none() && !self.page_card && !self.wants_properties() {
            self.no_properties_area();
            return None;
        }
        Some(
            card(palette)
                .w(px(width))
                .capture_any_mouse_down(cx.listener(|this, _, window, cx| {
                    this.settle_text(window, cx);
                }))
                .child(self.inspector(Some(room), palette, cx))
                .child(self.properties_area())
                .child(self.grip(panels::Panel::Inspector, width, palette, cx)),
        )
    }

    fn floating_layers(
        &self,
        window: &Window,
        width: f32,
        room: f32,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let nodes = self.current_page().map_or(&[][..], |page| &page.nodes);
        // As tall as the tree, also while there is less to show in it.
        let rows = crate::layers::rows(nodes, &self.folded).len();
        // The strip and its line, and the search.
        let above = TILE.1 + 2.0 * metrics::SPACE_S + 1.0 + layer_search::HEAD;
        let list = list_height(rows, room - above - metrics::SPACE_M - 2.0);
        card(palette)
            .w(px(width))
            .flex()
            .flex_col()
            .child(self.miniatures(palette, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .h(px(layer_search::HEAD + list + metrics::SPACE_M / 2.0))
                    .pb(px(metrics::SPACE_M / 2.0))
                    .child(self.layer_tree(window, palette, cx)),
            )
            .child(self.grip(panels::Panel::Layers, width, palette, cx))
    }

    /// The pages, or the states of the prototype, as they look.
    fn miniatures(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let document = self.session.document();
        let aspect = f64::from(MINI.0 / MINI.1);
        let prototype = self.screen == Screen::Preview;
        let tile = |id: (&'static str, u64), chosen: bool, name: SharedString, sample| {
            let accent = palette.accent;
            div()
                .id(id)
                .tab_index(0)
                .flex()
                .flex_none()
                .flex_col()
                .items_center()
                .justify_between()
                .w(px(TILE.0))
                .h(px(TILE.1))
                .p(px(2.0))
                .rounded(px(7.0))
                .border_2()
                .border_color(rgb(if chosen { accent } else { palette.panel }))
                .when(chosen, |this| this.bg(rgb(palette.selected_soft)))
                .cursor_pointer()
                .hover(|style| style.border_color(rgb(accent)))
                .focus(|style| style.border_color(rgb(palette.focus_ring)))
                .child(
                    div()
                        .relative()
                        .w(px(MINI.0))
                        .h(px(MINI.1))
                        .rounded(px(4.0))
                        .overflow_hidden()
                        .bg(rgb(palette.well))
                        .border_1()
                        .border_color(rgb(palette.border))
                        .children(Option::map(sample, thumbnails::view)),
                )
                .child(
                    div()
                        .w_full()
                        .text_center()
                        .truncate()
                        .text_size(px(10.0))
                        .when(chosen, |this| {
                            this.font_weight(designer_ui::FontWeight::SEMIBOLD)
                        })
                        .when(!chosen, |this| this.text_color(rgb(palette.text_muted)))
                        .child(name),
                )
        };
        let tiles: Vec<AnyElement> = if prototype {
            let Some(page) = document.pages.iter().find(|page| page.id == self.page) else {
                return div();
            };
            let current = self.prototype_preview.state();
            (page.prototype.states.iter())
                .map(|state| {
                    let id = state.id;
                    let sample = self.page_sample(page, Some(id), aspect);
                    let name = prototype_view::state_name(&page.prototype, id);
                    tile(("state-tile", id.0), id == current, name.into(), sample)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_prototype_state(id, cx);
                        }))
                        .into_any_element()
                })
                .collect()
        } else {
            (document.pages.iter())
                .map(|page| {
                    let id = page.id;
                    let sample = self.page_sample(page, None, aspect);
                    tile(
                        ("page-tile", id.0),
                        id == self.page,
                        page.name.clone().into(),
                        sample,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.page != id {
                            this.select_page(id, cx);
                        } else {
                            this.selection = None;
                            this.page_card = !this.page_card;
                            this.redraw(cx);
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            if this.page != id {
                                this.select_page(id, cx);
                            }
                            this.page_menu = Some((Some(id), event.position));
                            cx.notify();
                        }),
                    )
                    .into_any_element()
                })
                .collect()
        };
        let more = if prototype {
            command(
                "state-add",
                Icon::Plus,
                strings::create_click_state(),
                self.selection.is_some(),
                palette,
                cx.listener(|this, _, _, cx| {
                    this.create_prototype_state(designer_core::PrototypeTrigger::Click, cx);
                }),
            )
            .into_any_element()
        } else {
            self.all_pages_button("all-pages", palette, cx)
                .flex_col()
                .w(px(40.0))
                .h(px(TILE.1))
                .into_any_element()
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(metrics::SPACE_S))
            .p(px(metrics::SPACE_S))
            .border_b_1()
            .border_color(rgb(palette.border))
            .child(self.strip(tiles, palette, cx))
            .child(more)
    }

    /// The miniatures, that turn with the wheel, with the one shown in view
    /// and a thin mark of where they are when they do not fit.
    fn strip(&self, tiles: Vec<AnyElement>, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let handle = &self.strip_scroll;
        let prototype = self.screen == Screen::Preview;
        if !prototype && self.strip_page.replace(Some(self.page)) != Some(self.page) {
            let mut pages = self.session.document().pages.iter();
            if let Some(index) = pages.position(|page| page.id == self.page) {
                handle.scroll_to_item(index);
            }
        }
        let step = TILE.0 + metrics::SPACE_XS;
        let all = tiles.len() as f32 * step - metrics::SPACE_XS;
        let shown = f32::from(handle.bounds().size.width);
        let more = shown > 0.0 && all > shown + 0.5;
        let gone = -f32::from(handle.offset().x);
        let clear = |alpha: u32| designer_ui::rgba((palette.panel << 8) | alpha);
        let edge = |angle: f32| {
            (div().absolute().top_0().h(px(TILE.1)).w(px(20.0))).bg(designer_ui::linear_gradient(
                angle,
                designer_ui::linear_color_stop(clear(0), 0.0),
                designer_ui::linear_color_stop(clear(255), 1.0),
            ))
        };
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(TILE.1))
            .child(
                div()
                    .id("miniatures")
                    .flex()
                    .size_full()
                    .gap(px(metrics::SPACE_XS))
                    .overflow_x_scroll()
                    .track_scroll(handle)
                    .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, _, cx| {
                        let by = event.delta.pixel_delta(px(WHEEL)).y;
                        let most = this.strip_scroll.max_offset().width;
                        let mut at = this.strip_scroll.offset();
                        at.x = (at.x + by).min(px(0.0)).max(-most);
                        this.strip_scroll.set_offset(at);
                        cx.notify();
                    }))
                    .children(tiles),
            )
            .when(more && gone > 0.5, |this| this.child(edge(270.0).left_0()))
            .when(more && gone < all - shown - 0.5, |this| {
                this.child(edge(90.0).right_0())
            })
            .when(more, |this| {
                this.child(
                    div()
                        .absolute()
                        .left_0()
                        .bottom(px(-6.0))
                        .w(px(shown))
                        .h(px(3.0))
                        .rounded(px(1.5))
                        .bg(rgb(palette.well))
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .left(px(gone / all * shown))
                                .w(px(shown * shown / all))
                                .h(px(3.0))
                                .rounded(px(1.5))
                                .bg(rgb(palette.accent)),
                        ),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layers_are_as_tall_as_their_rows_up_to_the_room() {
        assert_eq!(list_height(4, 600.0), 4.0 * metrics::ROW_STEP);
        assert_eq!(list_height(400, 600.0), 600.0);
        // One always fits, and an empty page keeps the height of one.
        assert_eq!(list_height(0, 600.0), list_height(1, 600.0));
        assert!(list_height(9, -50.0) > 0.0);
    }
}
