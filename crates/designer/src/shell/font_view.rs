//! Choosing a font family: installed families and the online catalogs.
//!
//! The catalogs are loaded, each on its own, the first time the picker opens. Choosing a
//! catalog family downloads its files in the background (or reads them from
//! the per-user cache) and then commits one transaction that embeds the
//! files and sets the family.
use super::*;
use crate::text_field::view::FieldView;
use designer_engine::font_catalog::{self, CatalogFamily, FontCache, UreqHttp};
use std::sync::Arc;

/// Rows shown per group in the picker.
const LOCAL_ROWS: usize = 8;
const CATALOG_ROWS: usize = 10;
/// The online catalogs, in the order they are listed.
const CATALOGS: [(font_catalog::Catalog, &str); 2] = [
    (font_catalog::Catalog::Google, strings::GOOGLE_FONTS),
    (font_catalog::Catalog::Fontsource, strings::FONTSOURCE),
];

/// State of an online catalog.
#[derive(Clone, Default)]
pub(super) enum Catalog {
    #[default]
    Idle,
    Loading,
    Ready(Arc<Vec<CatalogFamily>>),
    Failed(String),
}

/// The open font picker.
pub(super) struct FontPicker {
    search: gpui::Entity<FieldView>,
}

impl Shell {
    /// Open or close the font picker for the selected text.
    pub(super) fn toggle_font_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.font_picker.take().is_some() {
            cx.notify();
            return;
        }
        let palette = self.palette();
        let search = cx.new(|cx| FieldView::new(String::new(), palette, window, cx, |v, _, _| v));
        // Typing in the search field filters the lists.
        cx.observe(&search, |_, _, cx| cx.notify()).detach();
        window.focus(&search.read(cx).focus);
        self.font_picker = Some(FontPicker { search });
        for index in 0..CATALOGS.len() {
            if matches!(self.catalogs[index], Catalog::Idle | Catalog::Failed(_)) {
                self.load_catalog(index, cx);
            }
        }
        cx.notify();
    }

    fn load_catalog(&mut self, index: usize, cx: &mut Context<Self>) {
        self.catalogs[index] = Catalog::Loading;
        let cache = FontCache::new(&designer_engine::identity::data_dir());
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { cache.catalog(&UreqHttp, CATALOGS[index].0) })
                .await;
            this.update(cx, |this, cx| {
                this.catalogs[index] = match result {
                    Ok(families) => Catalog::Ready(Arc::new(families)),
                    Err(error) => Catalog::Failed(error),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn choose_local_font(&mut self, id: NodeId, family: String, cx: &mut Context<Self>) {
        self.font_picker = None;
        self.commit_field(id, crate::inspector::Field::FontFamily, &family, false, cx);
    }

    fn choose_catalog_font(&mut self, id: NodeId, family: CatalogFamily, cx: &mut Context<Self>) {
        self.font_picker = None;
        let (project, page) = (self.projects.current(), self.page);
        let name = family.family.clone();
        self.status = Some(strings::font_downloading(&name).into());
        self.font_download = Some(name.clone());
        let cache = FontCache::new(&designer_engine::identity::data_dir());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let files = cx
                .background_spawn(async move { cache.family_files(&UreqHttp, &family) })
                .await;
            this.update(cx, |this, cx| {
                this.font_download = None;
                let result = files.and_then(|files| {
                    this.on_project(project, |this| this.use_font(page, id, &name, files, cx))
                        .unwrap_or_else(|| Err(strings::font_layer_gone().to_owned()))
                });
                this.status = Some(
                    match result {
                        Ok(_) => strings::font_embedded(&name),
                        Err(error) => strings::font_failed(&name, &error),
                    }
                    .into(),
                );
                this.redraw(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Embed the files of a family and give it to a text in one step.
    fn use_font(
        &mut self,
        page: PageId,
        id: NodeId,
        name: &str,
        files: Vec<Vec<u8>>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        use crate::inspector::{Field, operation};
        let mut operations: Vec<Operation> = files
            .into_iter()
            .map(|data| Operation::AddFontAsset {
                family: name.to_owned(),
                data,
            })
            .collect();
        let family = |page: &Page, id| operation(page, id, Field::FontFamily, name);
        // A new text still being typed takes the font when it is created.
        let draft = self.typing_new_text() && self.selection == Some(id) && self.page == page;
        if !draft {
            let page = self.session.document().page(page);
            let page = page
                .filter(|page| page.node(id).is_some())
                .ok_or_else(|| strings::font_layer_gone().to_owned())?;
            operations.push(family(page, id).map_err(|()| strings::invalid_property().to_owned())?);
        }
        // Before the change, which measures the text with its new font.
        for operation in &operations {
            if let Operation::AddFontAsset { data, .. } = operation
                && let Ok((id, font)) = designer_core::fonts::inspect_font(name, data)
            {
                designer_render::text::register_font(&id.to_string(), name, font.data);
            }
        }
        self.session
            .apply(&operations)
            .map_err(|error| strings::change_failed(&error))?;
        if draft {
            self.edit_draft(family, cx);
        } else if let Some(edit) = &mut self.text_edit
            && edit.node == Some(id)
        {
            // Its text is being edited: show the new font at once.
            edit.style.family = name.to_owned();
            self.refresh_text(cx);
        }
        Ok(())
    }

    /// Make the fonts embedded in the document available to text layout.
    pub(super) fn register_document_fonts(&self) {
        for (id, font) in &self.session.document().fonts {
            designer_render::text::register_font(&id.to_string(), &font.family, font.data.clone());
        }
    }

    /// The picker panel shown under the font field.
    pub(super) fn font_picker_panel(
        &self,
        id: NodeId,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let picker = self.font_picker.as_ref()?;
        let query = picker.search.read(cx).text().trim().to_lowercase();
        let mut list = div()
            .flex()
            .flex_col()
            .gap(px(metrics::SPACE_XS))
            .child(picker.search.clone());
        let row = |key: (&'static str, usize), name: String, detail: String| {
            div()
                .id(key)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(metrics::SPACE_S))
                .px(px(metrics::SPACE_S))
                .h(px(metrics::ROW_HEIGHT))
                .rounded(px(metrics::SPACE_XS))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(palette.hover)))
                .child(div().min_w_0().overflow_hidden().child(name))
                .child(
                    div()
                        .flex_none()
                        .text_color(rgb(palette.text_muted))
                        .text_size(px(metrics::TEXT_S))
                        .child(detail),
                )
        };
        let local: Vec<String> = self
            .font_families
            .get()
            .map(|families| {
                families
                    .iter()
                    .filter(|f| query.is_empty() || f.to_lowercase().contains(&query))
                    .take(LOCAL_ROWS)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        list = list.child(muted(strings::fonts_local(), palette));
        for (index, family) in local.into_iter().enumerate() {
            let chosen = family.clone();
            list = list.child(row(("font-local", index), family, String::new()).on_click(
                cx.listener(move |this, _, _, cx| this.choose_local_font(id, chosen.clone(), cx)),
            ));
        }
        let keys = ["font-google", "font-fontsource"];
        for (((_, name), catalog), key) in CATALOGS.iter().zip(&self.catalogs).zip(keys) {
            list = list.child(muted(*name, palette));
            match catalog {
                Catalog::Idle | Catalog::Loading => {
                    list = list.child(muted(strings::catalog_loading(), palette));
                }
                Catalog::Failed(error) => {
                    list = list.child(muted(strings::catalog_failed(error), palette));
                }
                Catalog::Ready(families) => {
                    let found = font_catalog::search(families, &query, CATALOG_ROWS);
                    if found.is_empty() {
                        list = list.child(muted(strings::no_fonts_found(), palette));
                    }
                    for (index, family) in found.into_iter().enumerate() {
                        let chosen = family.clone();
                        list = list.child(
                            row((key, index), family.family.clone(), family.category.clone())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.choose_catalog_font(id, chosen.clone(), cx)
                                })),
                        );
                    }
                }
            }
        }
        Some(
            div()
                .px(px(metrics::SPACE_M))
                .py(px(metrics::SPACE_XS))
                .child(list)
                .into_any_element(),
        )
    }
}
