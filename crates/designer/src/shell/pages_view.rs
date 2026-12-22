//! The list of pages: choose, add, rename and delete.
use super::*;
use crate::text_field::view::FieldView;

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

    fn add_page(&mut self, cx: &mut Context<Self>) {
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
                }
            }
            Err(error) => self.status = Some(strings::change_failed(&error).into()),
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
                self.status = Some(strings::PAGE_DELETED.into());
            }
            Err(error) => self.status = Some(strings::change_failed(&error).into()),
        }
        self.redraw(cx);
    }

    /// Replace a page's row with a name field.
    fn rename_page(&mut self, id: PageId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.session.document().page(id).map(|p| p.name.clone()) else {
            return;
        };
        let shell = cx.weak_entity();
        let palette = self.palette();
        let view = cx.new(|cx| {
            FieldView::new(name, palette, window, cx, move |text, _, cx| {
                shell
                    .update(cx, |this, cx| this.commit_page_name(id, &text, cx))
                    .unwrap_or(text)
            })
        });
        window.focus(&view.read(cx).focus);
        self.renaming_page = Some((id, view));
        cx.notify();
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
                .map(|error| strings::change_failed(&error).into());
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

    pub(super) fn pages_section(
        &self,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let pages = &self.document().pages;
        let several = pages.len() > 1;
        let rows: Vec<AnyElement> = pages
            .iter()
            .map(|page| {
                let id = page.id;
                if let Some((renaming, view)) = &self.renaming_page
                    && *renaming == id
                {
                    return div()
                        .flex_none()
                        .mx(px(metrics::SPACE_S))
                        .child(view.clone())
                        .into_any_element();
                }
                list_row(("page", id.0), palette, self.page == id)
                    .flex_none()
                    .mx(px(metrics::SPACE_S))
                    .when(self.page == id, |this| {
                        this.font_weight(gpui::FontWeight::SEMIBOLD)
                    })
                    .child(div().flex_1().min_w_0().truncate().child(page.name.clone()))
                    .tooltip(tooltip(strings::RENAME_PAGE_HINT, palette))
                    .on_click(
                        cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                            if event.click_count() >= 2 {
                                this.rename_page(id, window, cx);
                            } else {
                                this.select_page(id, cx);
                            }
                        }),
                    )
                    .into_any_element()
            })
            .collect();
        let height = self.panel_size(panels::Panel::Pages, window);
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
                    .child(section_title(strings::PAGES, palette))
                    .child(
                        div()
                            .flex()
                            .child(command(
                                "page-add",
                                Icon::Plus,
                                strings::ADD_PAGE,
                                true,
                                palette,
                                cx.listener(|this, _, _, cx| this.add_page(cx)),
                            ))
                            .child(command(
                                "page-delete",
                                Icon::Trash,
                                strings::DELETE_PAGE,
                                several,
                                palette,
                                cx.listener(|this, _, _, cx| this.delete_page(cx)),
                            )),
                    ),
            )
            .child(
                div()
                    .id("page-rows")
                    .flex()
                    .flex_col()
                    .h(px(height))
                    .overflow_y_scroll()
                    .children(rows),
            )
            .child(self.grip(panels::Panel::Pages, height, palette, cx))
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
                ..page.clone()
            })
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
