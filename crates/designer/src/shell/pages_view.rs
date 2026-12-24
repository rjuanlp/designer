//! The list of pages: choose, add, rename and delete.
use super::selection_view::{MenuItem, far};
use super::*;
use crate::text_field::view::FieldView;

/// A press on a page row that may move it to another place in the list.
pub(super) struct PageDrag {
    page: PageId,
    start: Point<Pixels>,
    pointer: Point<Pixels>,
    moved: bool,
    /// The gap between rows it would go to, counted from the top.
    gap: Option<usize>,
    last: Instant,
}

/// Name for a new page: the first free "Página N".
fn new_page_name(document: &Document) -> String {
    (document.pages.len() + 1..)
        .map(strings::page_name)
        .find(|name| document.pages.iter().all(|page| page.name != *name))
        .unwrap_or_default()
}

/// The page to show after deleting `page`: the next one, or the previous.
fn page_after_delete(document: &Document, page: PageId) -> Option<PageId> {
    let index = document.pages.iter().position(|p| p.id == page)?;
    document
        .pages
        .get(index + 1)
        .or_else(|| document.pages.get(index.checked_sub(1)?))
        .map(|page| page.id)
}

impl Shell {
    pub(super) fn select_page(&mut self, id: PageId, cx: &mut Context<Self>) {
        self.finish_text_edit(None, cx);
        self.discard_paths();
        self.page = id;
        self.animation = crate::timeline::Timeline::default();
        self.selection = None;
        self.drag = None;
        self.preview = None;
        self.reset_prototype_preview();
        self.redraw(cx);
    }

    pub(super) fn add_page(&mut self, cx: &mut Context<Self>) {
        self.finish_text_edit(None, cx);
        let name = new_page_name(self.session.document());
        let background = self.current_page().map(|page| page.background);
        match self
            .session
            .apply(&[Operation::AddPage { name, background }])
        {
            Ok(_) => {
                self.status = None;
                if let Some(id) = self.session.document().pages.last().map(|page| page.id) {
                    self.select_page(id, cx);
                    let last = self.session.document().pages.len() - 1;
                    self.pages_scroll.scroll_to_item(last);
                }
            }
            Err(error) => self.status = Some(Notice::lasting(strings::change_failed(&error))),
        }
        self.redraw(cx);
    }

    fn delete_page(&mut self, cx: &mut Context<Self>) {
        self.finish_text_edit(None, cx);
        let page = self.page;
        let Some(next) = page_after_delete(self.session.document(), page) else {
            return;
        };
        match self.session.apply(&[Operation::DeletePage { page }]) {
            Ok(_) => {
                self.select_page(next, cx);
                self.status = Some(strings::page_deleted().into());
            }
            Err(error) => self.status = Some(Notice::lasting(strings::change_failed(&error))),
        }
        self.redraw(cx);
    }

    /// Replace a page's row with a name field.
    fn rename_page(&mut self, id: PageId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.session.document().page(id).map(|p| p.name.clone()) else {
            return;
        };
        let (shell, leaving) = (cx.weak_entity(), cx.weak_entity());
        let palette = self.palette();
        let view = cx.new(|cx| {
            FieldView::new(name, palette, window, cx, move |text, window, cx| {
                shell
                    .update(cx, |this, cx| {
                        this.leave_page_name(window, cx);
                        this.commit_page_name(id, &text, cx)
                    })
                    .unwrap_or(text)
            })
            .with_leave(move |window, cx| {
                leaving
                    .update(cx, |this, cx| {
                        this.leave_page_name(window, cx);
                        this.renaming_page = None;
                        cx.notify();
                    })
                    .ok();
            })
        });
        let focus = view.read(cx).focus.clone();
        window.focus(&focus);
        self.page_name_focus = Some(focus);
        self.renaming_page = Some((id, view));
        // Where the pages are not listed, the panel with all has the name.
        let mode = layout_mode(self.free_area(window).2);
        if self.is_clear(mode)
            || self.is_focus(mode)
            || self.at_hand() && !self.piece_seen(PanelKind::Pages)
        {
            self.show_all_pages(id, window, cx);
        }
        cx.notify();
    }

    /// The field of the name goes away: the focus it had goes to what is
    /// under it. The field itself is being used, and cannot be read here.
    fn leave_page_name(&self, window: &mut Window, cx: &App) {
        let elsewhere = window.focused(cx).is_none();
        if elsewhere
            || self
                .page_name_focus
                .as_ref()
                .is_some_and(|f| f.is_focused(window))
        {
            window.focus(self.all_pages_focus().unwrap_or(&self.focus));
        }
    }

    fn commit_page_name(&mut self, id: PageId, text: &str, cx: &mut Context<Self>) -> String {
        self.renaming_page = None;
        let name = text.trim();
        if !name.is_empty() {
            self.status = self
                .session
                .apply(&[Operation::RenamePage {
                    page: id,
                    name: name.to_owned(),
                }])
                .err()
                .map(|error| Notice::lasting(strings::change_failed(&error)));
        }
        self.redraw(cx);
        text.to_owned()
    }

    /// Put the row back once its field lost the focus with nothing to commit.
    pub(super) fn sync_page_field(&mut self, window: &Window, cx: &mut Context<Self>) {
        if let Some((_, view)) = &self.renaming_page {
            let view = view.read(cx);
            if !view.focus.is_focused(window) && !view.is_pending() {
                self.renaming_page = None;
            }
        }
    }

    pub(super) fn page_add(&self, palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        command(
            "page-add",
            Icon::Plus,
            strings::add_page(),
            true,
            palette,
            cx.listener(|this, _, _, cx| this.add_page(cx)),
        )
    }

    /// The pages over the layers, in a narrow window.
    pub(super) fn pages_section(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let height = self.pages_height();
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .pr(px(metrics::SPACE_XS))
                    .child(section_title(strings::pages(), palette))
                    .child(self.page_add(palette, cx)),
            )
            .child(self.page_rows(palette, cx).h(px(height)))
    }

    /// The list of pages, to be given a height.
    pub(super) fn page_rows(&self, palette: &Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let pages = &self.document().pages;
        let last = pages.len() - 1;
        let gap = self.page_drag.as_ref().and_then(|drag| drag.gap);
        let rows: Vec<AnyElement> = pages
            .iter()
            .enumerate()
            .map(|(index, page)| {
                let id = page.id;
                if let Some((renaming, view)) = &self.renaming_page
                    && *renaming == id
                {
                    return div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .h(px(metrics::ROW_STEP))
                        .px(px(metrics::SPACE_S))
                        .child(div().flex_1().min_w_0().child(view.clone()))
                        .into_any_element();
                }
                let row = full_row(("page", id.0), palette, self.page == id)
                    .px(px(metrics::SPACE_M))
                    .child(div().flex_1().min_w_0().truncate().child(page.name.clone()))
                    .when(gap == Some(index), |this| {
                        this.child(drop_line(0.0, false, palette))
                    })
                    .when(index == last && gap == Some(last + 1), |this| {
                        this.child(drop_line(0.0, true, palette))
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, _| {
                            this.page_drag = Some(PageDrag {
                                page: id,
                                start: event.position,
                                pointer: event.position,
                                moved: false,
                                gap: None,
                                last: Instant::now(),
                            });
                        }),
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
                    .on_click(cx.listener(
                        move |this, event: &designer_ui::ClickEvent, window, cx| {
                            if this.page_drag.as_ref().is_some_and(|drag| drag.moved) {
                                this.end_page_drag(cx);
                            } else if event.click_count() >= 2 {
                                this.rename_page(id, window, cx);
                            } else if this.page != id {
                                this.select_page(id, cx);
                            } else if this.selection.is_some() {
                                // Its own properties are shown with nothing
                                // selected.
                                this.selection = None;
                                this.redraw(cx);
                            }
                        },
                    ));
                // Measured with the room around it, to know where one goes.
                div()
                    .flex()
                    .flex_none()
                    .flex_col()
                    .child(row)
                    .into_any_element()
            })
            .collect();
        div()
            .id("page-rows")
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .track_scroll(&self.pages_scroll)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.page_menu = Some((None, event.position));
                    cx.notify();
                }),
            )
            .children(rows)
    }

    fn page_index(&self, page: PageId) -> Option<usize> {
        let pages = &self.session.document().pages;
        pages.iter().position(|own| own.id == page)
    }

    /// Apply a change to the list of pages.
    fn change_pages(&mut self, operation: Operation, cx: &mut Context<Self>) -> bool {
        let result = self.session.apply(&[operation]);
        let done = result.is_ok();
        self.status = result
            .err()
            .map(|error| Notice::lasting(strings::change_failed(&error)));
        self.redraw(cx);
        done
    }

    fn move_page(&mut self, page: PageId, index: usize, cx: &mut Context<Self>) {
        if self.page_index(page).is_some_and(|at| at != index)
            && self.change_pages(Operation::ReorderPage { page, index }, cx)
        {
            self.pages_scroll.scroll_to_item(index);
        }
    }

    fn duplicate_page(&mut self, page: PageId, cx: &mut Context<Self>) {
        self.finish_text_edit(None, cx);
        let Some(name) = self.session.document().page(page).map(|p| p.name.clone()) else {
            return;
        };
        let name = strings::page_copy_name(&name);
        if self.change_pages(Operation::DuplicatePage { page, name }, cx)
            && let Some(index) = self.page_index(page)
            && let Some(id) = self.session.document().pages.get(index + 1).map(|p| p.id)
        {
            self.select_page(id, cx);
            self.pages_scroll.scroll_to_item(index + 1);
        }
    }

    // Dragging a page to another place in the list.

    pub(super) fn page_drag_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(drag) = &mut self.page_drag else {
            return;
        };
        if !event.dragging() {
            // Released outside the window.
            self.page_drag = None;
        } else {
            drag.pointer = event.position;
            drag.moved |= far(drag.start, drag.pointer);
        }
        cx.notify();
    }

    /// Scroll near the edges and find the place under the pointer, once per
    /// frame.
    pub(super) fn follow_page_drag(&mut self, window: &mut Window) {
        let Some(drag) = self.page_drag.as_mut().filter(|drag| drag.moved) else {
            return;
        };
        let bounds = self.pages_scroll.bounds();
        let y = drag.pointer.y;
        let inside = (bounds.left()..bounds.right()).contains(&drag.pointer.x);
        let by = edge_scroll(y, bounds, drag.last.elapsed());
        drag.last = Instant::now();
        if inside && by != 0.0 && scroll_by(&self.pages_scroll, by) {
            window.request_animation_frame();
        }
        let first = self.pages_scroll.bounds_for_item(0);
        drag.gap = first.filter(|_| inside).map(|first| {
            let top = first.top() + self.pages_scroll.offset().y;
            let rows = f32::from(y - top) / f32::from(first.size.height);
            (rows.round().max(0.0) as usize).min(self.session.document().pages.len())
        });
    }

    pub(super) fn end_page_drag(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.page_drag.take() else {
            return;
        };
        if let Some(gap) = drag.gap
            && let Some(from) = self.page_index(drag.page)
        {
            // Its own row leaves one place free above the gap.
            self.move_page(drag.page, if gap > from { gap - 1 } else { gap }, cx);
        }
        cx.notify();
    }

    // The menu.

    pub(super) fn page_menu_view(
        &self,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (page, at) = self.page_menu?;
        let new = MenuItem::new(Icon::Plus, strings::add_page(), "", |this, window, cx| {
            this.close_all_pages(window, cx);
            this.add_page(cx);
        });
        let index = page.and_then(|page| self.page_index(page));
        let (Some(id), Some(index)) = (page, index) else {
            return Some(self.popup_menu(at, vec![vec![new]], window, palette, cx));
        };
        let count = self.session.document().pages.len();
        let mut order = Vec::new();
        if index > 0 {
            order.push(MenuItem::new(
                Icon::ArrowUp,
                strings::move_page_up(),
                "",
                move |this, _, cx| this.move_page(id, index - 1, cx),
            ));
        }
        if index + 1 < count {
            order.push(MenuItem::new(
                Icon::ArrowDown,
                strings::move_page_down(),
                "",
                move |this, _, cx| this.move_page(id, index + 1, cx),
            ));
        }
        let mut delete = Vec::new();
        if count > 1 {
            delete.push(MenuItem::new(
                Icon::Trash,
                strings::delete(),
                "",
                |this, _, cx| this.delete_page(cx),
            ));
        }
        let groups = vec![
            vec![
                MenuItem::new(
                    Icon::Pencil,
                    strings::rename(),
                    "",
                    move |this, window, cx| {
                        this.rename_page(id, window, cx);
                    },
                ),
                MenuItem::new(
                    Icon::Duplicate,
                    strings::duplicate(),
                    "",
                    move |this, _, cx| this.duplicate_page(id, cx),
                ),
                new,
            ],
            order,
            vec![MenuItem::new(
                Icon::FillAdd,
                strings::canvas_color(),
                "",
                |this, window, cx| this.edit_canvas_color(window, cx),
            )],
            delete,
        ];
        Some(self.popup_menu(at, groups, window, palette, cx))
    }

    /// Show the canvas color and put the caret in it.
    pub(super) fn edit_canvas_color(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.all_pages = None;
        self.selection = None;
        self.page_card = true;
        if self.interface == Interface::Focus {
            // Nothing opens it by itself there.
            self.open_piece(PanelKind::Properties, None, cx);
        }
        if !self.screen.edits() {
            self.select_screen(Screen::Design, cx);
        }
        self.sync_canvas_field(window, cx);
        if let Some((_, view)) = &self.canvas_field {
            window.focus(&view.read(cx).focus);
            view.clone().update(cx, |view, cx| view.select_all(cx));
        }
        self.redraw(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(names: &[&str]) -> Document {
        let mut document = Document::empty("x");
        let page = document.pages[0].clone();
        document.pages = (1..)
            .zip(names)
            .map(|(id, name)| Page {
                id: PageId(id),
                name: (*name).to_owned(),
                ..(*page).clone()
            })
            .map(Into::into)
            .collect();
        document
    }

    #[test]
    fn new_pages_get_a_free_name() {
        assert_eq!(new_page_name(&document(&["1"])), "Página 2");
        assert_eq!(
            new_page_name(&document(&["Página 1", "Página 3"])),
            "Página 4"
        );
    }

    #[test]
    fn deleting_a_page_shows_a_neighbour() {
        let pages = document(&["a", "b", "c"]);
        assert_eq!(page_after_delete(&pages, PageId(1)), Some(PageId(2)));
        assert_eq!(page_after_delete(&pages, PageId(3)), Some(PageId(2)));
        assert_eq!(page_after_delete(&document(&["a"]), PageId(1)), None);
    }
}
