//! All the pages at once: a panel with their miniatures and a search, to
//! choose one where they are not listed.
use super::clear_view::MINI;
use super::*;
use crate::{motion, text_field::view::FieldView};
use designer_engine::preferences::Interface;

/// Room between the tiles and around them.
const GAP: f32 = 12.0;
const PAD: f32 = 16.0;
/// Height of the row with the search.
const HEAD: f32 = 52.0;
/// Height of the name under a miniature.
const NAME: f32 = 28.0;
/// Room around a miniature inside its tile.
const INSET: f32 = 5.0;
/// Most tiles in the first ones that arrive one after another.
const CASCADE: usize = 24;
/// From how many pages there are more columns.
const MANY: usize = 30;
/// Where the panel grows from.
const FROM: (f32, f32) = (232.0, 80.0);

/// The panel while it is open.
pub(super) struct AllPages {
    search: designer_ui::Entity<FieldView>,
    /// The focus of the search, to know it without reading the field.
    focus: FocusHandle,
    since: Instant,
    scroll: designer_ui::ScrollHandle,
}

/// Places of the pages whose name has what was typed.
fn found<'a>(names: impl Iterator<Item = &'a str>, typed: &str) -> Vec<usize> {
    let typed = typed.trim().to_lowercase();
    names
        .enumerate()
        .filter(|(_, name)| typed.is_empty() || name.to_lowercase().contains(&typed))
        .map(|(index, _)| index)
        .collect()
}

/// Columns and width of the panel for some pages in the room there is.
fn shape(pages: usize, room: f32) -> (usize, f32) {
    let (columns, width) = if pages > MANY { (6, 860.0) } else { (4, 640.0) };
    let tile = (width - 2.0 * PAD - (columns - 1) as f32 * GAP) / columns as f32;
    let fit = ((room - 2.0 * PAD + GAP) / (tile + GAP)).floor().max(1.0) as usize;
    let columns = columns.min(fit);
    let width = 2.0 * PAD + columns as f32 * (tile + GAP) - GAP;
    (columns, width)
}

/// Tiles in rows of so many.
fn rows_of(tiles: Vec<Stateful<Div>>, columns: usize) -> Vec<Div> {
    let mut rows = Vec::new();
    let mut tiles = tiles.into_iter().peekable();
    while tiles.peek().is_some() {
        let row = tiles.by_ref().take(columns);
        rows.push(div().flex().flex_none().gap(px(GAP)).children(row));
    }
    rows
}

impl Shell {
    pub(super) fn open_all_pages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_text_edit(Some(window), cx);
        let palette = self.palette();
        let (shell, leaving) = (cx.weak_entity(), cx.weak_entity());
        let search = cx.new(|cx| {
            FieldView::new(
                String::new(),
                palette,
                window,
                cx,
                move |text, window, cx| {
                    shell
                        .update(cx, |this, cx| this.choose_found(&text, window, cx))
                        .ok();
                    text
                },
            )
            .with_leave(move |window, cx| {
                leaving
                    .update(cx, |this, cx| this.close_all_pages(window, cx))
                    .ok();
            })
            .with_inset(34.0)
        });
        cx.observe(&search, |_, _, cx| cx.notify()).detach();
        let focus = search.read(cx).focus.clone();
        window.focus(&focus);
        let scroll = designer_ui::ScrollHandle::new();
        let mut pages = self.session.document().pages.iter();
        if let Some(index) = pages.position(|page| page.id == self.page) {
            let room = self.free_area(window).2 - 2.0 * metrics::FLOAT_MARGIN;
            let (columns, _) = shape(self.session.document().pages.len(), room);
            scroll.scroll_to_item(index / columns);
        }
        self.all_pages = Some(AllPages {
            search,
            focus,
            since: Instant::now(),
            scroll,
        });
        cx.notify();
    }

    /// Open the panel, if it is not, on a page whose name is going to change.
    pub(super) fn show_all_pages(
        &mut self,
        page: PageId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.all_pages.is_none() {
            self.open_all_pages(window, cx);
        }
        let naming = (self.renaming_page.as_ref()).filter(|(of, _)| *of == page);
        if let Some((_, view)) = naming {
            window.focus(&view.read(cx).focus);
        }
    }

    pub(super) fn toggle_all_pages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.all_pages.is_some() {
            self.close_all_pages(window, cx);
        } else {
            self.open_all_pages(window, cx);
        }
    }

    /// The focus of its search, while it is open.
    pub(super) fn all_pages_focus(&self) -> Option<&FocusHandle> {
        self.all_pages.as_ref().map(|open| &open.focus)
    }

    pub(super) fn close_all_pages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.all_pages.take().is_some() {
            // The focus was in something that goes away.
            window.focus(&self.focus);
            cx.notify();
        }
    }

    /// Enter shows the first page found. Leaving the search does not.
    fn choose_found(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let typing = (self.all_pages.as_ref()).is_some_and(|open| open.focus.is_focused(window));
        if !typing {
            return;
        }
        let pages = &self.session.document().pages;
        let first = found(pages.iter().map(|page| page.name.as_str()), text)
            .first()
            .map(|index| pages[*index].id);
        if let Some(id) = first {
            self.show_page(id, window, cx);
        }
    }

    fn show_page(&mut self, id: PageId, window: &mut Window, cx: &mut Context<Self>) {
        self.close_all_pages(window, cx);
        if self.page != id {
            self.select_page(id, cx);
        }
    }

    pub(super) fn all_pages_moving(&self) -> bool {
        motion::enabled()
            && (self.all_pages.as_ref()).is_some_and(|open| open.since.elapsed() < 2 * motion::OPEN)
    }

    /// The button that opens the panel, with how many pages there are.
    pub(super) fn all_pages_button(
        &self,
        id: &'static str,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let open = self.all_pages.is_some();
        let (back, ink) = if open {
            (palette.selected, palette.selected_text)
        } else {
            (palette.raised, palette.text)
        };
        div()
            .id(id)
            .tab_index(0)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(metrics::SPACE_XS))
            .rounded(px(7.0))
            .bg(rgb(back))
            .text_color(rgb(ink))
            .border_1()
            .border_color(transparent_black())
            .cursor_pointer()
            .when(!open, |this| {
                this.hover(|style| style.bg(rgb(palette.hover)))
            })
            .focus(|style| style.border_color(rgb(palette.focus_ring)))
            .tooltip(tooltip(strings::all_pages(), palette))
            .child(icon_image(Icon::Tiles, ink))
            .child(
                div()
                    .text_size(px(metrics::TEXT_S))
                    .font_weight(designer_ui::FontWeight::SEMIBOLD)
                    .child(self.session.document().pages.len().to_string()),
            )
            .on_click(cx.listener(|this, _, window, cx| this.toggle_all_pages(window, cx)))
    }

    /// The panel, over everything else.
    pub(super) fn all_pages_view(
        &self,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let open = self.all_pages.as_ref()?;
        let pages = &self.session.document().pages;
        let typed = open.search.read(cx).text().to_owned();
        let shown = found(pages.iter().map(|page| page.name.as_str()), &typed);
        let (left, top, width, height) = self.free_area(window);
        let edge = metrics::FLOAT_MARGIN;
        let (columns, wide) = shape(pages.len(), width - 2.0 * edge);
        let tile = (wide - 2.0 * PAD - (columns - 1) as f32 * GAP) / columns as f32;
        let picture = (
            tile - 2.0 * INSET - 4.0,
            (tile - 2.0 * INSET - 4.0) * MINI.1 / MINI.0,
        );
        let tall = picture.1 + 2.0 * INSET + NAME;
        // Under what opens it.
        let clear = self.interface == Interface::Clear;
        let at = if clear {
            (left + edge, top + 2.0 * edge + super::clear_view::CARD)
        } else {
            (
                left + (width - wide) / 2.0,
                top + metrics::HEADER_HEIGHT + edge + super::focus_view::PATH + metrics::SPACE_S,
            )
        };
        let rows = shown.len().div_ceil(columns).max(1) as f32;
        let wanted = HEAD + 1.0 + 2.0 * PAD + rows * (tall + GAP) - GAP;
        let whole = wanted.min(top + height - at.1 - edge).max(HEAD + tall);
        let elapsed = open.since.elapsed().as_secs_f32();
        let part = if motion::enabled() {
            motion::brake((elapsed / motion::OPEN.as_secs_f32()).min(1.0))
        } else {
            1.0
        };
        let grown = |from: f32, to: f32| from + (to - from) * part;
        let size = if clear {
            (grown(FROM.0, wide), grown(FROM.1, whole))
        } else {
            (wide, grown(FROM.1, whole))
        };
        let tiles = shown.iter().enumerate().map(|(place, index)| {
            let seen = if motion::enabled() {
                let after = 0.012 * place.min(CASCADE) as f32;
                motion::brake(((elapsed - after) / motion::OPEN.as_secs_f32()).clamp(0.0, 1.0))
            } else {
                1.0
            };
            self.page_tile(*index, (tile, tall), picture, palette, cx)
                .opacity(seen)
        });
        let tiles: Vec<_> = tiles.collect();
        let count = if typed.trim().is_empty() {
            strings::pages_count(pages.len())
        } else {
            strings::count_of(shown.len(), pages.len())
        };
        let close =
            |this: &mut Self, _: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>| {
                cx.stop_propagation();
                this.close_all_pages(window, cx);
            };
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(metrics::SPACE_S))
            .h(px(HEAD))
            .px(px(PAD))
            .border_b_1()
            .border_color(rgb(palette.border))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .child(open.search.clone())
                    .child(
                        div()
                            .absolute()
                            .left(px(metrics::SPACE_S))
                            .top(px(6.0))
                            .child(icon_image(Icon::Search, palette.text_muted)),
                    )
                    .when(typed.is_empty(), |this| {
                        this.child(
                            muted(strings::search_page(), palette)
                                .absolute()
                                .left(px(38.0))
                                .top(px(5.0)),
                        )
                    }),
            )
            .child(
                muted(count, palette)
                    .flex_none()
                    .text_size(px(metrics::TEXT_S)),
            )
            .child(command(
                "all-pages-add",
                Icon::Plus,
                strings::add_page(),
                true,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.close_all_pages(window, cx);
                    this.add_page(cx);
                }),
            ))
            .child(command(
                "all-pages-close",
                Icon::Close,
                strings::close_window(),
                true,
                palette,
                cx.listener(|this, _, window, cx| this.close_all_pages(window, cx)),
            ));
        let grid = div()
            .id("all-pages-grid")
            .flex()
            .flex_col()
            // Whole from the first moment, so that what is shown is in view.
            .flex_none()
            .h(px(whole - HEAD - 2.0))
            .w(px(wide - 2.0))
            .gap(px(GAP))
            .p(px(PAD - 1.0))
            .overflow_y_scroll()
            .track_scroll(&open.scroll)
            .children(rows_of(tiles, columns))
            .when(shown.is_empty(), |this| {
                this.child(muted(strings::no_page_found(), palette))
            });
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .bg(designer_ui::rgba((0x55 as f32 * part) as u32))
                .on_mouse_down(MouseButton::Left, cx.listener(close))
                .on_mouse_down(MouseButton::Right, cx.listener(close))
                .child(
                    super::clear_view::card(palette)
                        .left(px(at.0))
                        .top(px(at.1))
                        .w(px(size.0))
                        .h(px(size.1))
                        .flex()
                        .flex_col()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                        .child(head)
                        .child(grid),
                )
                .into_any_element(),
        )
    }

    fn page_tile(
        &self,
        index: usize,
        (width, height): (f32, f32),
        picture: (f32, f32),
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let page = &self.session.document().pages[index];
        let id = page.id;
        let chosen = id == self.page;
        let sample = self.page_sample(page, None, f64::from(MINI.0 / MINI.1));
        let accent = palette.accent;
        let naming = (self.renaming_page.as_ref())
            .filter(|(renaming, _)| *renaming == id)
            .map(|(_, view)| view.clone());
        let name = match naming {
            Some(view) => div().flex_1().min_w_0().child(view),
            None => div()
                .flex_1()
                .min_w_0()
                .truncate()
                .when(chosen, |this| {
                    this.font_weight(designer_ui::FontWeight::SEMIBOLD)
                })
                .child(page.name.clone()),
        };
        div()
            .id(("all-pages-tile", id.0))
            .tab_index(0)
            .flex()
            .flex_none()
            .flex_col()
            .w(px(width))
            .h(px(height))
            .p(px(INSET))
            .rounded(px(9.0))
            .border_2()
            .border_color(rgb(if chosen { accent } else { palette.border }))
            .when(chosen, |this| this.bg(rgb(palette.selected_soft)))
            .cursor_pointer()
            .hover(|style| style.border_color(rgb(accent)))
            .focus(|style| style.border_color(rgb(palette.focus_ring)))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .w(px(picture.0))
                    .h(px(picture.1))
                    .rounded(px(metrics::RADIUS_FIELD))
                    .overflow_hidden()
                    .bg(rgb(palette.well))
                    .children(sample.map(thumbnails::view)),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .items_center()
                    .gap(px(metrics::SPACE_XS))
                    .px(px(metrics::SPACE_XS))
                    .text_size(px(metrics::TEXT_S))
                    .child(name)
                    .child(muted((index + 1).to_string(), palette).flex_none()),
            )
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
            .on_click(cx.listener(move |this, _, window, cx| {
                if this.renaming_page.as_ref().is_none_or(|(of, _)| *of != id) {
                    this.show_page(id, window, cx);
                }
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_of_the_name_finds_pages_in_any_case() {
        let names = ["Inicio", "La CARTA", "Carta para llevar", "Pago"];
        let find = |typed| found(names.into_iter(), typed);
        assert_eq!(find(" carta "), [1, 2]);
        assert_eq!(find(""), [0, 1, 2, 3]);
        assert!(find("mapa").is_empty());
    }

    #[test]
    fn many_pages_take_more_columns_and_narrow_windows_fewer() {
        assert_eq!(shape(12, 1300.0), (4, 640.0));
        assert_eq!(shape(60, 1300.0), (6, 860.0));
        let (columns, width) = shape(60, 500.0);
        assert!(columns == 3 && width <= 500.0);
        assert_eq!(shape(12, 50.0).0, 1);
    }
}
