//! The search and the filters over the tree of layers.

use super::*;
use crate::{
    layers::{Filter, Kind},
    text_field::view::FieldView,
};

/// Height of the search field.
const FIELD: f32 = 32.0;
/// A filter: its width, and from one to the next.
const BUTTON: (f32, f32) = (30.0, 34.0);
/// Its width when the panel has no room for that.
const NARROWEST: f32 = 24.0;
/// Height of the search and the filters, with the space around them.
pub(super) const HEAD: f32 =
    metrics::SPACE_S + FIELD + 6.0 + metrics::ROW_HEIGHT + metrics::SPACE_S;
/// Height and corners of the mark behind the part of a name that was found.
const MARK: (f32, f32) = (17.0, 3.0);

/// The search of the tree: what was typed and the filter that is on.
pub(super) struct LayerSearch {
    field: designer_ui::Entity<FieldView>,
    focus: FocusHandle,
    /// What was typed, also for who cannot read the field.
    pub(super) text: String,
    pub(super) filter: Filter,
    /// How far the list of what was found moved. The tree keeps its own, so
    /// that it is where it was when the search ends.
    scroll: designer_ui::UniformListScrollHandle,
    /// What was found in a page as it is, since the list asks several times
    /// in each frame.
    found: RefCell<Option<Found>>,
}

struct Found {
    page: SharedPage,
    filter: Filter,
    places: Vec<usize>,
}

impl LayerSearch {
    pub(super) fn new(palette: Palette, window: &mut Window, cx: &mut Context<Shell>) -> Self {
        let (shell, leaving) = (cx.weak_entity(), cx.weak_entity());
        let field = cx.new(|cx| {
            FieldView::new(
                String::new(),
                palette,
                window,
                cx,
                move |text, window, cx| {
                    shell
                        .update(cx, |this, cx| this.choose_first_found(window, cx))
                        .ok();
                    text
                },
            )
            .with_leave(move |window, cx| {
                // The field is busy with the key until it returns.
                let shell = leaving.clone();
                window.defer(cx, move |window, cx| {
                    shell
                        .update(cx, |this, cx| {
                            if this.layer_search.text.is_empty() {
                                window.focus(&this.focus);
                            }
                            this.search_layers("", cx);
                        })
                        .ok();
                });
            })
            .with_inset(32.0)
            .bare()
        });
        cx.observe(&field, |this, field, cx| {
            let text = field.read(cx).text().to_owned();
            this.look_for(text, cx);
        })
        .detach();
        let focus = field.read(cx).focus.clone();
        Self {
            field,
            focus,
            text: String::new(),
            filter: Filter::default(),
            scroll: designer_ui::UniformListScrollHandle::new(),
            found: RefCell::new(None),
        }
    }
}

impl Shell {
    pub(super) fn layer_search_accessibility(
        &mut self,
        request: &ActionRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(accesskit::ActionData::Value(value)) = &request.data {
            self.search_layers(value, cx);
        } else if request.action == A11yAction::Focus {
            window.focus(&self.layer_search.focus);
            cx.notify();
        }
    }

    /// The rows of the tree, or those found.
    pub(super) fn layer_rows(&self) -> Vec<crate::layers::Row<'_>> {
        let mut pages = self.document().pages.iter();
        let Some(page) = pages.find(|page| page.id == self.page) else {
            return Vec::new();
        };
        let filter = &self.layer_search.filter;
        if !filter.is_on() {
            self.layer_search.found.take();
            return crate::layers::rows(&page.nodes, &self.folded);
        }
        let mut found = self.layer_search.found.borrow_mut();
        let known = (found.take())
            .filter(|known| known.page.is_same(page) && known.filter == *filter)
            .unwrap_or_else(|| Found {
                page: page.clone(),
                filter: filter.clone(),
                places: crate::layers::places(&page.nodes, filter),
            });
        crate::layers::rows_at(&page.nodes, &found.insert(known).places)
    }

    /// The list on screen, the tree or what was found.
    pub(super) fn rows_scroll(&self) -> &designer_ui::UniformListScrollHandle {
        if self.layer_search.filter.is_on() {
            &self.layer_search.scroll
        } else {
            &self.layers_scroll
        }
    }

    /// Put this in the search field, as if it was typed.
    pub(super) fn search_layers(&mut self, text: &str, cx: &mut Context<Self>) {
        let field = self.layer_search.field.clone();
        field.update(cx, |field, cx| field.put(text, cx));
        self.look_for(text.to_owned(), cx);
    }

    fn look_for(&mut self, text: String, cx: &mut Context<Self>) {
        let mut filter = self.layer_search.filter.clone();
        filter.search(&text);
        self.layer_search.text = text;
        self.filter_layers(filter, cx);
    }

    /// Show only the layers of a kind, or no longer.
    pub(super) fn toggle_layer_kind(&mut self, kind: Kind, cx: &mut Context<Self>) {
        let mut filter = self.layer_search.filter.clone();
        filter.kind = (filter.kind != Some(kind)).then_some(kind);
        self.filter_layers(filter, cx);
    }

    /// Show the whole tree again.
    pub(super) fn end_layer_search(&mut self, cx: &mut Context<Self>) {
        self.layer_search.filter.kind = None;
        self.search_layers("", cx);
    }

    fn filter_layers(&mut self, filter: Filter, cx: &mut Context<Self>) {
        let before = std::mem::replace(&mut self.layer_search.filter, filter);
        if before == self.layer_search.filter {
            return cx.notify();
        }
        self.row_drag = None;
        if self.layer_search.filter.is_on() {
            self.layer_search
                .scroll
                .scroll_to_item(0, designer_ui::ScrollStrategy::Top);
        }
        // In what was found, or back in the tree with the same folds.
        if let Some(id) = self.selection {
            self.reveal_layer(id);
        }
        cx.notify();
    }

    /// Enter chooses the first layer found. Leaving the field does not.
    fn choose_first_found(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.layer_search.focus.is_focused(window) || !self.layer_search.filter.is_on() {
            return;
        }
        let first = self.layer_rows().first().map(|row| row.node.id);
        if let Some(id) = first {
            self.select_layer(id, cx);
            self.reveal_layer(id);
        }
    }

    /// The search, the filters and the rows.
    pub(super) fn layer_tree(
        &self,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(self.layer_search_field(window, palette, cx))
            .child(self.layer_filters(palette, cx))
            .child(self.layer_list(palette, cx))
    }

    fn layer_search_field(
        &self,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let search = &self.layer_search;
        let empty = search.text.is_empty();
        (search.field).update(cx, |field, _| field.recolor(*palette));
        let focused = search.focus.is_focused(window);
        div()
            .relative()
            .flex_none()
            .mx(px(metrics::SPACE_S))
            .mt(px(metrics::SPACE_S))
            .h(px(FIELD))
            .rounded(px(metrics::SPACE_S))
            .bg(rgb(palette.well))
            .border_2()
            .border_color(if focused {
                rgb(palette.accent)
            } else {
                rgb(palette.well)
            })
            .flex()
            .items_center()
            .pr(px(if empty { 0.0 } else { metrics::ROW_HEIGHT }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key != "down" {
                    return;
                }
                cx.stop_propagation();
                let rows = this.layer_rows();
                let items: Vec<_> = (rows.iter())
                    .map(|row| FocusItem::Layer(row.node.id))
                    .collect();
                this.move_focus(&items, ListMove::First, false, window, cx);
            }))
            .child(search.field.clone())
            .child(
                div()
                    .absolute()
                    .left(px(metrics::SPACE_S))
                    .top(px((FIELD - 4.0 - metrics::ICON) / 2.0))
                    .child(icon_image(Icon::Search, palette.text_muted)),
            )
            .when(empty, |this| {
                this.child(
                    muted(strings::search_layers(), palette)
                        .absolute()
                        .left(px(33.0))
                        .top(px(4.0)),
                )
            })
            .when(!empty, |this| {
                this.child(
                    div()
                        .id("layer-search-clear")
                        .tab_index(0)
                        .absolute()
                        .right(px(3.0))
                        .top(px(3.0))
                        .size(px(FIELD - 9.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(metrics::RADIUS_FIELD))
                        .border_1()
                        .border_color(transparent_black())
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(palette.hover)))
                        .focus(|style| style.border_color(rgb(palette.focus_ring)))
                        .tooltip(tooltip(strings::clear_search(), palette))
                        .child(icon_image(Icon::Close, palette.text_muted))
                        .on_click(cx.listener(|this, _, window, cx| {
                            // This button goes away with the text.
                            window.focus(&this.layer_search.focus);
                            this.search_layers("", cx);
                        })),
                )
            })
    }

    /// The filter of the marked layers. Its dots keep their colors, so it is
    /// lit in a quieter way than the others.
    fn marked_filter(
        &self,
        active: bool,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let dots = [(5.0, 7.0), (11.0, 12.0), (17.0, 7.0)];
        let dots = dots.into_iter().zip(designer_core::Mark::ALL);
        control(("layer-filter", Kind::Marked as u64), palette, false)
            .ml(px(metrics::SPACE_XS))
            .w(px(BUTTON.0))
            .min_w(px(NARROWEST))
            .flex_shrink()
            .px(px(0.0))
            .when(active, |this| {
                this.bg(rgb(palette.selected_soft))
                    .border_color(rgb(palette.accent))
            })
            .children(dots.map(|((left, top), mark)| {
                div()
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .size(px(8.0))
                    .rounded_full()
                    .bg(rgb(marks::ink(mark)))
            }))
            .tooltip(tooltip(strings::only_kind(Kind::Marked), palette))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_layer_kind(Kind::Marked, cx)))
    }

    fn layer_filters(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let on = self.layer_search.filter.kind;
        let kinds = Kind::ALL.map(|kind| {
            let active = on == Some(kind);
            if kind == Kind::Marked {
                return self.marked_filter(active, palette, cx);
            }
            let icon = match kind {
                Kind::Frame => Icon::Frame,
                Kind::Text => Icon::Text,
                Kind::Picture => Icon::ImageFill,
                Kind::Component | Kind::Marked => Icon::Component,
            };
            let ink = if active {
                palette.selected_text
            } else {
                palette.text_muted
            };
            control(("layer-filter", kind as u64), palette, active)
                .justify_center()
                .w(px(BUTTON.0))
                .min_w(px(NARROWEST))
                .flex_shrink()
                .px(px(0.0))
                .child(icon_image(icon, ink))
                .tooltip(tooltip(strings::only_kind(kind), palette))
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_layer_kind(kind, cx)))
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .mt(px(6.0))
            .mb(px(metrics::SPACE_S))
            .px(px(metrics::SPACE_S))
            .gap(px(BUTTON.1 - BUTTON.0))
            .children(kinds)
            .child(div().flex_1())
            .child(self.fold_all_button(palette, cx))
    }

    /// What stands in the place of the rows when nothing was found.
    pub(super) fn nothing_found(&self, palette: &Palette) -> Div {
        muted(strings::no_layer_found(), palette)
            .px(px(metrics::SPACE_M))
            .py(px(metrics::SPACE_XS))
            .text_size(px(metrics::TEXT_S))
    }

    /// The name of a layer in its row, with the part that was found marked.
    pub(super) fn layer_name(&self, node: &Node, palette: &Palette) -> Div {
        let name = div()
            .min_w_0()
            .truncate()
            .child(SharedString::from(node.name.clone()));
        let Some(found) = self.layer_search.filter.found_in(&node.name) else {
            return name;
        };
        let (text, accent) = (node.name.clone(), palette.accent);
        let mark = canvas(
            move |_, window, _| {
                let font = window.text_style().font();
                let run = designer_ui::TextRun {
                    len: text.len(),
                    font,
                    color: transparent_black(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let line =
                    window
                        .text_system()
                        .shape_line(text.into(), px(metrics::TEXT_M), &[run], None);
                (line.x_for_index(found.start), line.x_for_index(found.end))
            },
            move |bounds, (start, end), window, _| {
                // The end of a long name is not seen, nor is its mark.
                let from = (bounds.left() + start).min(bounds.right());
                let to = (bounds.left() + end).min(bounds.right());
                if to <= from {
                    return;
                }
                let top = bounds.top() + (bounds.size.height - px(MARK.0)) / 2.0;
                let area = Bounds::new(
                    designer_ui::point(from - px(1.0), top),
                    designer_ui::size(to - from + px(2.0), px(MARK.0)),
                );
                let mut color: designer_ui::Hsla = rgb(accent).into();
                color.a = 0.32;
                window.paint_quad(designer_ui::fill(area, color).corner_radii(px(MARK.1)));
            },
        );
        div()
            .relative()
            .min_w_0()
            .child(mark.absolute().inset_0())
            .child(name)
    }
}
