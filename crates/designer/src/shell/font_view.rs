//! Choosing a font family: installed families and the online catalogs.
//!
//! The catalogs are loaded, each on its own, the first time the picker opens. Choosing a
//! catalog family downloads its files in the background (or reads them from
//! the per-user cache) and then commits one transaction that embeds the
//! files and sets the family.
//!
//! Every name is written with its own letters. Those of the catalogs come in a
//! small font each, only for the rows in view.
use super::*;
use crate::text_field::view::FieldView;
use designer_engine::font_catalog::{self, CatalogFamily, FontCache, UreqHttp};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// Rows shown per group in the picker.
const LOCAL_ROWS: usize = 8;
const CATALOG_ROWS: usize = 10;
/// Fonts asked for at the same time to show names.
const PREVIEWS_AT_ONCE: usize = 6;
/// Room and size of a name written with its letters.
const NAME_ROW: f32 = 32.0;
const NAME_SIZE: f32 = 16.0;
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

/// A small font to show a name with.
enum Preview {
    Loading,
    Ready(Instant),
    /// Not asked for again until the picker opens.
    Failed,
}

/// What the names in the picker are written with.
#[derive(Default)]
pub(super) struct Previews {
    /// By the name the font has in the interface.
    catalog: HashMap<String, Preview>,
    /// Installed families made of pictures, and since when they are known.
    symbols: Option<(HashSet<String>, Instant)>,
    symbols_asked: bool,
}

/// The name in the interface of the font that shows a catalog family. It is
/// not the plain one, which could be that of an installed font.
fn preview_name(family: &CatalogFamily) -> String {
    match &family.source {
        font_catalog::Source::Google => format!("google/{}", family.family),
        font_catalog::Source::Fontsource { id } => format!("fontsource/{id}"),
    }
}

/// The families of a document that are neither installed nor inside it.
pub(super) fn missing_families(document: &Document, installed: &[String]) -> Vec<String> {
    let mut used = document.font_families();
    used.retain(|name, _| !name.is_empty());
    let inside = document.fonts.values().map(|font| font.family.trim());
    for known in installed.iter().map(String::as_str).chain(inside) {
        used.remove(&known.to_lowercase());
    }
    used.into_values().collect()
}

/// A family name, with its own font since some moment or with the usual one.
fn written(name: String, own: Option<(String, Instant)>, palette: &Palette) -> Div {
    let place = div().flex_1().min_w_0();
    let Some((font, since)) = own else {
        let quiet = rgb(palette.text_muted);
        return place.child(div().truncate().text_color(quiet).child(name));
    };
    let shown = if motion::enabled() {
        motion::brake(since.elapsed().as_secs_f32() / motion::OPEN.as_secs_f32())
    } else {
        1.0
    };
    place.child(
        div()
            .relative()
            .left(px(metrics::SPACE_S * (shown - 1.0)))
            .opacity(shown)
            .truncate()
            .font_family(font)
            .text_size(px(NAME_SIZE))
            .child(name),
    )
}

impl Shell {
    /// Whether a name is changing to its own letters.
    pub(super) fn font_names_moving(&self) -> bool {
        let recent = |since: &Instant| since.elapsed() < motion::OPEN;
        let previews = &self.font_previews;
        self.font_picker.is_some()
            && motion::enabled()
            && (previews.symbols.iter().any(|(_, since)| recent(since))
                || (previews.catalog.values())
                    .any(|preview| matches!(preview, Preview::Ready(since) if recent(since))))
    }

    /// Learn which installed families are made of pictures.
    fn find_symbols(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.font_previews.symbols_asked, true) {
            return;
        }
        let families = self.font_families.clone();
        cx.spawn(async move |this, cx| {
            let symbols = cx
                .background_spawn(async move {
                    // The list may still be on its way.
                    designer_render::text::symbol_families(families.wait())
                })
                .await;
            this.update(cx, |this, cx| {
                this.font_previews.symbols = Some((symbols, Instant::now()));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Ask for the fonts of the catalog names in view, a few at a time.
    fn load_previews(&mut self, cx: &mut Context<Self>) {
        let Some(picker) = &self.font_picker else {
            return;
        };
        if !crate::engine::FONTS_AT_RUN_TIME {
            return;
        }
        let query = picker.search.read(cx).text().trim().to_lowercase();
        let known = &self.font_previews.catalog;
        let loading = |preview: &&Preview| matches!(preview, Preview::Loading);
        let room = PREVIEWS_AT_ONCE.saturating_sub(known.values().filter(loading).count());
        let wanted: Vec<CatalogFamily> = (self.catalogs.iter())
            .filter_map(|catalog| match catalog {
                Catalog::Ready(families) => Some(families),
                _ => None,
            })
            .flat_map(|families| font_catalog::search(families, &query, CATALOG_ROWS))
            .filter(|family| !known.contains_key(&preview_name(family)))
            .take(room)
            .cloned()
            .collect();
        for family in wanted {
            let name = preview_name(&family);
            (self.font_previews.catalog).insert(name.clone(), Preview::Loading);
            let cache = FontCache::new(&designer_engine::identity::data_dir());
            cx.spawn(async move |this, cx| {
                let font = cx
                    .background_spawn(async move { cache.preview(&UreqHttp, &family) })
                    .await;
                this.update(cx, |this, cx| {
                    let state = match font {
                        Ok(data) => {
                            crate::engine::register_font(&name, data.into());
                            Preview::Ready(Instant::now())
                        }
                        Err(_) => Preview::Failed,
                    };
                    this.font_previews.catalog.insert(name, state);
                    this.load_previews(cx);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    /// Open or close the font picker for the selected text.
    pub(super) fn toggle_font_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.font_picker.take().is_some() {
            cx.notify();
            return;
        }
        let palette = self.palette();
        let search = cx.new(|cx| FieldView::new(String::new(), palette, window, cx, |v, _, _| v));
        // Typing in the search field filters the lists.
        cx.observe(&search, |this, _, cx| {
            this.load_previews(cx);
            cx.notify();
        })
        .detach();
        window.focus(&search.read(cx).focus);
        self.font_picker = Some(FontPicker { search });
        for index in 0..CATALOGS.len() {
            if matches!(self.catalogs[index], Catalog::Idle | Catalog::Failed(_)) {
                self.load_catalog(index, cx);
            }
        }
        (self.font_previews.catalog).retain(|_, preview| !matches!(preview, Preview::Failed));
        self.find_symbols(cx);
        self.load_previews(cx);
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
                this.load_previews(cx);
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

    /// Look in the catalogs for the fonts that the document shown needs and
    /// this computer does not have, and embed those found. The rest are drawn
    /// with another font. It is not an undo step: nobody asked for it.
    pub(super) fn add_missing_fonts(&mut self, cx: &mut Context<Self>) {
        let project = self.projects.current();
        let document = self.session.document().clone();
        let installed = self.font_families.clone();
        cx.spawn(async move |this, cx| {
            let missing = cx
                .background_spawn(async move { missing_families(&document, installed.wait()) })
                .await;
            if missing.is_empty() {
                return;
            }
            this.update(cx, |this, cx| {
                this.status = Some(strings::fonts_searching(&missing).into());
                cx.notify();
            })
            .ok();
            let cache = FontCache::new(&designer_engine::identity::data_dir());
            let search = cx
                .background_spawn(async move { cache.find(&UreqHttp, &missing) })
                .await;
            this.update(cx, |this, cx| {
                // Its project may be closed by now.
                let left_out = this.on_project(project, |this| {
                    let left_out = this.session.add_fonts(&search.found);
                    this.register_document_fonts();
                    left_out
                });
                let Some(left_out) = left_out else {
                    return;
                };
                let added: Vec<String> = (search.found.into_iter())
                    .map(|(name, _)| name)
                    .filter(|name| !left_out.contains(name))
                    .collect();
                let failed = [search.failed, left_out].concat();
                this.status =
                    Some(strings::fonts_searched(&added, &search.unknown, &failed).into());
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
        let row = |key: (&'static str, usize), name: String, own, detail: String| {
            div()
                .id(key)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(metrics::SPACE_S))
                .px(px(metrics::SPACE_S))
                .h(px(NAME_ROW))
                .rounded(px(metrics::SPACE_XS))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(palette.hover)))
                .tooltip(tooltip(name.clone(), palette))
                .child(written(name, own, palette))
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
            let own = (self.font_previews.symbols.as_ref())
                .filter(|(symbols, _)| !symbols.contains(&family))
                .map(|(_, since)| (family.clone(), *since));
            list = list.child(
                row(("font-local", index), family, own, String::new()).on_click(cx.listener(
                    move |this, _, _, cx| this.choose_local_font(id, chosen.clone(), cx),
                )),
            );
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
                        let font = preview_name(family);
                        let own = match self.font_previews.catalog.get(&font) {
                            Some(Preview::Ready(since)) => Some((font, *since)),
                            _ => None,
                        };
                        let (name, kind) = (family.family.clone(), family.category.clone());
                        list = list.child(row((key, index), name, own, kind).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.choose_catalog_font(id, chosen.clone(), cx)
                            }),
                        ));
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
