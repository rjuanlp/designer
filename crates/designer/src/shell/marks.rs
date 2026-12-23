//! The colors that mark layers in the tree, and the menu that gives them.

use super::*;
use designer_core::Mark;

/// Height of the colors in the menu.
const COLORS: f32 = 58.0;
/// A color in the menu: its size, and from one to the next.
const DOT: (f32, f32) = (18.0, 25.0);
/// Width of the line at the left of a marked row.
const LINE: f32 = 3.0;

/// The color of a mark.
pub(super) fn ink(mark: Mark) -> u32 {
    let color = mark.color();
    u32::from(color.r) << 16 | u32::from(color.g) << 8 | u32::from(color.b)
}

/// The line at the left of a marked row, inside its round corners.
pub(super) fn line(mark: Mark) -> Div {
    div()
        .absolute()
        .left(px(-1.0))
        .top(px(-1.0))
        .right(px(-1.0))
        .bottom(px(-1.0))
        .rounded(px(metrics::RADIUS))
        .overflow_hidden()
        .child(div().w(px(LINE)).h_full().bg(rgb(ink(mark))))
}

impl Shell {
    /// The mark that all the selected layers have.
    fn shared_mark(&self) -> Option<Mark> {
        let page = self.current_page()?;
        let nodes = self.selected_nodes();
        let mut marks = nodes.iter().filter_map(|id| Some(page.node(*id)?.mark));
        let first = marks.next()??;
        marks.all(|mark| mark == Some(first)).then_some(first)
    }

    /// Mark the selected layers, or take their marks out, in one step.
    fn mark_selected(&mut self, mark: Option<Mark>, cx: &mut Context<Self>) {
        let Some(page) = self.current_page() else {
            return;
        };
        let operations: Vec<_> = (self.selected_nodes().into_iter())
            .filter(|id| page.node(*id).is_some_and(|node| node.mark != mark))
            .map(|node| Operation::SetMark {
                page: page.id,
                node,
                mark,
            })
            .collect();
        self.apply_to_selection(&operations, cx);
    }

    /// The colors over the commands of the menu of a layer, and their height.
    pub(super) fn marks_card(
        &self,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<(Div, f32)> {
        self.selection?;
        let page = self.current_page()?;
        let own = self.shared_mark();
        let marked = (self.selected_nodes().iter())
            .any(|id| page.node(*id).is_some_and(|node| node.mark.is_some()));
        let ring = palette.focus_ring;
        let dots = Mark::ALL.into_iter().enumerate().map(|(index, mark)| {
            div()
                .id(("layer-mark", index as u64))
                .tab_index(0)
                .absolute()
                .cursor_pointer()
                .left(px(10.0 + DOT.1 * index as f32))
                .top(px(32.0))
                .size(px(DOT.0))
                .rounded_full()
                .bg(rgb(ink(mark)))
                .border_2()
                .border_color(if own == Some(mark) {
                    rgb(palette.text)
                } else {
                    transparent_black().into()
                })
                .hover(|style| style.border_color(rgb(palette.text_muted)))
                .focus(move |style| style.border_color(rgb(ring)))
                .tooltip(tooltip(strings::mark_name(mark), palette))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.layer_menu = None;
                    this.focus_selected_row(window, cx);
                    this.mark_selected(Some(mark), cx);
                    cx.notify();
                }))
        });
        let dots: Vec<_> = dots.collect();
        let remove = marked.then(|| {
            control("layer-mark-none", palette, false)
                .gap(px(metrics::SPACE_S))
                .child(icon_image(Icon::FillNone, palette.text))
                .child(strings::remove_mark())
                .on_click(cx.listener(|this, _, window, cx| {
                    this.layer_menu = None;
                    this.focus_selected_row(window, cx);
                    this.mark_selected(None, cx);
                    cx.notify();
                }))
        });
        let height = if marked {
            COLORS + metrics::ROW_HEIGHT
        } else {
            COLORS
        };
        let colors = div()
            .relative()
            .flex_none()
            .h(px(COLORS))
            .child(
                div()
                    .absolute()
                    .left(px(8.0))
                    .top(px(6.0))
                    .text_size(px(metrics::TEXT_S))
                    .font_weight(designer_ui::FontWeight::SEMIBOLD)
                    .text_color(rgb(palette.text_muted))
                    .child(strings::layer_color()),
            )
            .children(dots);
        Some((
            div()
                .flex()
                .flex_none()
                .flex_col()
                .child(colors)
                .children(remove),
            height,
        ))
    }

    /// Put the focus on the row of the selected layer.
    pub(super) fn focus_selected_row(&self, window: &mut Window, cx: &mut Context<Self>) {
        match self.selection {
            Some(id) => window.focus(&self.item_handle(FocusItem::Layer(id), cx)),
            None => window.focus(&self.focus),
        }
    }

    /// The menu of the selected layer, with the keyboard.
    pub(super) fn open_layer_menu(
        &mut self,
        _: &OpenLayerMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rows = self.layer_rows();
        let selected = rows
            .iter()
            .position(|row| Some(row.node.id) == self.selection);
        let Some(index) = selected else {
            return;
        };
        let list = self.rows_scroll().0.borrow().base_handle.clone();
        let bounds = list.bounds();
        let under = bounds.top() + list.offset().y + px((index + 1) as f32 * metrics::ROW_STEP);
        self.layer_menu = Some(designer_ui::point(
            bounds.left() + px(metrics::SPACE_XL),
            under.clamp(bounds.top(), bounds.bottom()),
        ));
        window.focus(&self.menu_focus);
        cx.notify();
    }
}
