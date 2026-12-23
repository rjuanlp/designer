//! The fonts of an imported document: each one is looked for apart, first for
//! the window that shows the file and then for the project it becomes. A short
//! notice over the canvas tells what came of it.
use super::projects::ProjectId;
use super::*;
use crate::{motion, text_field::view::FieldView};
use designer_core::FamilyUses;
use designer_engine::font_catalog::{FontCache, Found, UreqHttp};
use std::sync::Arc;

/// Size of the notice.
const NOTICE: (f32, f32) = (404.0, 50.0);
/// How long a notice with nothing to do stays.
const STAY: Duration = Duration::from_secs(7);
/// Letters found in the catalogs offered in place of one that was not.
const OFFERED: usize = 4;
/// Installed families listed at most.
const LISTED: usize = 7;
/// Width of the list of families.
const LIST: f32 = 208.0;
/// Height of a font.
pub(super) const FONT_ROW: f32 = 38.0;
/// Size of a name with its own letters.
const NAME_SIZE: f32 = 17.0;

/// What is known of a font.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FontState {
    /// This computer has it, or the file does.
    Here,
    Waiting,
    Found,
    /// No catalog has it.
    Unknown,
    /// It could not be downloaded or kept.
    Failed,
}

impl FontState {
    fn is_missing(self) -> bool {
        matches!(self, Self::Unknown | Self::Failed)
    }
}

/// A font of the document.
pub(super) struct FontRow {
    pub name: String,
    pub state: FontState,
    /// When that was known.
    pub since: Instant,
    /// Its files, until a project keeps them.
    files: Vec<Vec<u8>>,
    /// The font of the interface that has its letters.
    letters: Option<String>,
    uses: Arc<FamilyUses>,
    /// The family its texts were given instead.
    instead: Option<String>,
}

/// The fonts of a document.
pub(super) struct FontSearch {
    pub id: u64,
    pub rows: Vec<FontRow>,
    /// Whether the rows are known.
    pub listed: bool,
    /// The project the document is in, once it is open.
    project: Option<ProjectId>,
    /// Since when its notice shows this.
    since: Instant,
    leaving: Option<Instant>,
    /// Whether the notice shows the fonts that are missing.
    open: bool,
}

/// The list of families to put in place of one.
pub(super) struct FontMenu {
    search: u64,
    row: usize,
    /// Looks among all the installed families.
    all: Option<gpui::Entity<FieldView>>,
}

/// What came of a family, ready to be used.
struct Arrived {
    name: String,
    state: FontState,
    files: Vec<Vec<u8>>,
    letters: Option<(String, Arc<[u8]>)>,
}

/// Get a family ready, not on the interface thread.
fn arrive(name: &str, found: Found) -> Arrived {
    let name = name.to_owned();
    let empty = |state| Arrived {
        name: name.clone(),
        state,
        files: Vec::new(),
        letters: None,
    };
    let files = match found {
        Found::Files(files) => files,
        Found::Unknown => return empty(FontState::Unknown),
        Found::Failed => return empty(FontState::Failed),
    };
    let fonts: Result<Vec<_>, _> = (files.iter())
        .map(|data| designer_core::fonts::inspect_font(&name, data))
        .collect();
    let Ok(fonts) = fonts else {
        return empty(FontState::Failed);
    };
    let plainest = designer_render::text::plainest(&files, &name);
    let letters = plainest.map(|index| (format!("import/{name}"), fonts[index].1.data.clone()));
    for (id, font) in fonts {
        designer_render::text::register_font(&id.to_string(), &font.family, font.data);
    }
    Arrived {
        state: FontState::Found,
        files,
        letters,
        name,
    }
}

/// A round of dots that turns while something is on its way.
pub(super) fn waiting(size: f32, color: u32, since: Instant) -> Div {
    const DOTS: usize = 8;
    let dot = size / 6.0;
    let turn = if motion::enabled() {
        (since.elapsed().as_secs_f32() / 0.9).fract()
    } else {
        0.0
    };
    let radius = (size - dot) / 2.0;
    div()
        .relative()
        .flex_none()
        .size(px(size))
        .children((0..DOTS).map(|index| {
            let part = index as f32 / DOTS as f32;
            let (sin, cos) = (part * std::f32::consts::TAU).sin_cos();
            div()
                .absolute()
                .left(px(radius + radius * sin))
                .top(px(radius - radius * cos))
                .size(px(dot))
                .rounded_full()
                .bg(rgb(color))
                .opacity(0.2 + 0.8 * (1.0 + part - turn).fract())
        }))
}

/// How much of something that began is shown.
pub(super) fn appeared(since: Instant, length: Duration) -> f32 {
    if motion::enabled() {
        motion::brake(since.elapsed().as_secs_f32() / length.as_secs_f32())
    } else {
        1.0
    }
}

impl FontSearch {
    /// Fonts that the document has or will have.
    pub fn ready(&self) -> usize {
        (self.rows.iter())
            .filter(|row| matches!(row.state, FontState::Here | FontState::Found))
            .count()
    }

    pub fn busy(&self) -> bool {
        !self.listed || self.rows.iter().any(|row| row.state == FontState::Waiting)
    }

    fn missing(&self) -> impl Iterator<Item = (usize, &FontRow)> {
        (self.rows.iter().enumerate()).filter(|(_, row)| row.state.is_missing())
    }

    /// Whether something about it moves.
    fn moving(&self) -> bool {
        motion::enabled()
            && (self.busy()
                || self.since.elapsed() < motion::OPEN
                || self.leaving.is_some()
                || (self.rows.iter()).any(|row| row.since.elapsed() < motion::LETTERS))
    }

    /// The fonts and what there is of each, for an assistive program.
    pub fn told(&self) -> String {
        let rows = self.rows.iter();
        let told: Vec<String> = rows
            .map(|row| format!("{}: {}", row.name, strings::font_state(row.state)))
            .collect();
        told.join(", ")
    }
}

impl Shell {
    pub(super) fn font_search(&self, id: u64) -> Option<&FontSearch> {
        self.font_searches.iter().find(|search| search.id == id)
    }

    /// The document of a file is not wanted any more.
    pub(super) fn forget_fonts(&mut self, id: u64) {
        self.font_searches
            .retain(|search| search.id != id || search.project.is_some());
        if self
            .font_menu
            .as_ref()
            .is_some_and(|menu| menu.search == id)
        {
            self.font_menu = None;
        }
    }

    /// Look in the catalogs for the fonts that a document needs and this
    /// computer does not have. They go to the project, if it is open; if not,
    /// they wait for it. The rest are drawn with another font. It is not an
    /// undo step: nobody asked for it.
    pub(super) fn look_for_fonts(
        &mut self,
        document: &Document,
        project: Option<ProjectId>,
        cx: &mut Context<Self>,
    ) -> u64 {
        self.font_search_id += 1;
        let id = self.font_search_id;
        if let Some(project) = project {
            // It has another document now.
            (self.font_searches).retain(|search| search.project != Some(project));
        }
        self.font_searches.push(FontSearch {
            id,
            rows: Vec::new(),
            listed: false,
            project,
            since: Instant::now(),
            leaving: None,
            open: false,
        });
        let document = document.clone();
        let installed = self.font_families.clone();
        cx.spawn(async move |this, cx| {
            let work = cx.background_spawn(async move {
                let missing = font_view::missing_families(&document, installed.wait());
                let mut names: Vec<String> = document.font_families().into_values().collect();
                names.retain(|name| !name.is_empty());
                // First those that are looked for.
                names.sort_by_key(|name| !missing.contains(name));
                let rows: Vec<FontRow> = (names.into_iter())
                    .map(|name| {
                        let here = !missing.contains(&name);
                        FontRow {
                            state: if here {
                                FontState::Here
                            } else {
                                FontState::Waiting
                            },
                            since: Instant::now(),
                            files: Vec::new(),
                            letters: here.then(|| name.clone()),
                            uses: Arc::new(document.family_uses(&name)),
                            instead: None,
                            name,
                        }
                    })
                    .collect();
                (rows, missing, designer_render::text::fallback_family())
            });
            let (rows, missing, fallback) = work.await;
            let kept = this.update(cx, |this, cx| {
                this.fallback_font = fallback;
                let search = this.font_searches.iter_mut().find(|search| search.id == id);
                if let Some(search) = search {
                    search.rows = rows;
                    search.listed = true;
                    this.fonts_settled(id, cx);
                    cx.notify();
                    return true;
                }
                false
            });
            if missing.is_empty() || !kept.unwrap_or(false) {
                return;
            }
            let (tell, mut told) = tokio::sync::mpsc::unbounded_channel();
            let cache = FontCache::new(&designer_engine::identity::data_dir());
            cx.background_spawn(async move {
                cache.find_each(&UreqHttp, &missing, &|name, found| {
                    // Whoever asked may have left.
                    let _ = tell.send(arrive(name, found));
                });
            })
            .detach();
            while let Some(arrived) = told.recv().await {
                if this
                    .update(cx, |this, cx| this.font_arrived(id, arrived, cx))
                    .is_err()
                {
                    return;
                }
            }
        })
        .detach();
        id
    }

    fn font_arrived(&mut self, id: u64, arrived: Arrived, cx: &mut Context<Self>) {
        let Some(search) = self.font_searches.iter_mut().find(|search| search.id == id) else {
            return;
        };
        let project = search.project;
        let Some(row) = (search.rows.iter_mut()).find(|row| row.name == arrived.name) else {
            return;
        };
        row.state = arrived.state;
        row.since = Instant::now();
        if let Some((letters, data)) = arrived.letters
            && crate::engine::FONTS_AT_RUN_TIME
        {
            crate::engine::register_font(&letters, data);
            row.letters = Some(letters);
        }
        row.files = arrived.files;
        match project {
            Some(_) => self.keep_fonts(id),
            None => self.import_font_arrived(id, &arrived.name, cx),
        }
        self.fonts_settled(id, cx);
        self.redraw(cx);
    }

    /// Put the files that came in the project they are for.
    fn keep_fonts(&mut self, id: u64) {
        let Some(search) = self.font_searches.iter_mut().find(|search| search.id == id) else {
            return;
        };
        let Some(project) = search.project else {
            return;
        };
        let found: Vec<(String, Vec<Vec<u8>>)> = (search.rows.iter_mut())
            .filter(|row| !row.files.is_empty())
            .map(|row| (row.name.clone(), std::mem::take(&mut row.files)))
            .collect();
        if found.is_empty() {
            return;
        }
        let left_out = self.on_project(project, |this| this.session.add_fonts(&found));
        let Some(left_out) = left_out else {
            // It was closed.
            self.font_searches.retain(|search| search.id != id);
            return;
        };
        if let Some(search) = self.font_searches.iter_mut().find(|search| search.id == id) {
            for row in &mut search.rows {
                if left_out.contains(&row.name) {
                    row.state = FontState::Failed;
                }
            }
        }
    }

    /// The document of a search was opened: what came so far goes in it, and
    /// the rest when it comes.
    pub(super) fn fonts_opened(&mut self, id: u64, cx: &mut Context<Self>) {
        let project = self.projects.current();
        if let Some(search) = self.font_searches.iter_mut().find(|search| search.id == id) {
            search.project = Some(project);
            search.since = Instant::now();
        }
        self.keep_fonts(id);
        self.fonts_settled(id, cx);
    }

    /// Once everything is known, a notice that asks for nothing goes away.
    fn fonts_settled(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(search) = self.font_searches.iter_mut().find(|search| search.id == id) else {
            return;
        };
        if search.busy() || search.project.is_none() {
            return;
        }
        if search.rows.iter().all(|row| row.state == FontState::Here) {
            self.font_searches.retain(|search| search.id != id);
            return;
        }
        search.since = Instant::now();
        if search.missing().next().is_some() {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(STAY).await;
            this.update(cx, |this, cx| this.close_notice(id, cx)).ok();
        })
        .detach();
    }

    fn close_notice(&mut self, id: u64, cx: &mut Context<Self>) {
        let search = self.font_searches.iter_mut().find(|search| search.id == id);
        if let Some(search) = search.filter(|search| search.leaving.is_none()) {
            search.leaving = Some(Instant::now());
        }
        if self
            .font_menu
            .as_ref()
            .is_some_and(|menu| menu.search == id)
        {
            self.font_menu = None;
        }
        cx.notify();
    }

    /// After undoing or redoing, the notice tells the fonts there are now.
    pub(super) fn fonts_follow(&mut self) {
        let current = self.projects.current();
        let document = self.session.document();
        for search in &mut self.font_searches {
            if search.project != Some(current) {
                continue;
            }
            for row in search.rows.iter_mut().filter(|row| row.state.is_missing()) {
                if let Some(family) = document.family_of(&row.uses) {
                    let own = family.trim().eq_ignore_ascii_case(row.name.trim());
                    row.instead = (!own).then(|| family.to_owned());
                }
            }
        }
    }

    /// Whether something of the fonts is moving; also forgets the notices
    /// that have left.
    pub(super) fn fonts_moving(&mut self) -> bool {
        self.font_searches.retain(|search| {
            (search.leaving)
                .is_none_or(|since| motion::enabled() && since.elapsed() < motion::CLOSE)
        });
        let current = self.projects.current();
        let shown = |search: &&FontSearch| match search.project {
            Some(project) => project == current && !self.covered(),
            None => self.dialog == Some(Dialog::Import),
        };
        (self.font_searches.iter())
            .filter(shown)
            .any(FontSearch::moving)
    }

    /// Give the texts of a font that is not there another family, or none.
    fn use_instead(
        &mut self,
        id: u64,
        index: usize,
        family: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.font_menu = None;
        let Some(search) = self.font_searches.iter_mut().find(|search| search.id == id) else {
            return;
        };
        let project = search.project;
        let Some(row) = search.rows.get_mut(index) else {
            return;
        };
        if row.instead == family {
            cx.notify();
            return;
        }
        row.instead.clone_from(&family);
        let uses = row.uses.clone();
        let family = family.unwrap_or_else(|| row.name.clone());
        let Some(project) = project else {
            self.import_family_changed(&uses, &family, cx);
            return;
        };
        let changed = self.on_project(project, |this| {
            let mut document = this.session.document().clone();
            document.set_family(&uses, &family);
            this.session.replace_document(document)
        });
        if let Some(Err(error)) = changed {
            self.status = Some(strings::change_failed(&error).into());
        }
        self.redraw(cx);
    }

    fn toggle_font_menu(&mut self, search: u64, row: usize, cx: &mut Context<Self>) {
        let open =
            (self.font_menu.as_ref()).is_some_and(|menu| (menu.search, menu.row) == (search, row));
        self.font_menu = (!open).then_some(FontMenu {
            search,
            row,
            all: None,
        });
        self.find_symbols(cx);
        cx.notify();
    }

    /// Whether the letters of an installed family can be read.
    fn is_readable(&self, family: &str) -> bool {
        self.symbol_fonts()
            .is_some_and(|symbols| !symbols.contains(family))
    }

    /// A font of a document and what there is of it.
    pub(super) fn font_row(
        &self,
        search: &FontSearch,
        index: usize,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let row = &search.rows[index];
        let letters = (row.letters.clone())
            .filter(|letters| row.state == FontState::Found || self.is_readable(letters));
        let shown = appeared(row.since, motion::LETTERS);
        let plain = |opacity: f32| {
            div()
                .truncate()
                .text_size(px(13.5))
                .opacity(opacity)
                .child(row.name.clone())
        };
        // The usual letters give way to its own.
        let name = div().relative().flex_1().min_w_0().h_full();
        let place = || div().absolute().inset_0().flex().items_center();
        let name = match letters {
            Some(letters) => name
                .when(shown < 1.0 && row.state == FontState::Found, |this| {
                    this.child(place().child(plain(1.0 - shown).w_full()))
                })
                .child(
                    place().child(
                        div()
                            .w_full()
                            .truncate()
                            .font_family(letters)
                            .text_size(px(NAME_SIZE))
                            .opacity(shown)
                            .child(row.name.clone()),
                    ),
                ),
            None => name.child(place().child(plain(1.0).w_full())),
        };
        let state = |mark: AnyElement| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(10.0))
                .child(
                    muted(strings::font_state(row.state), palette).text_size(px(metrics::TEXT_S)),
                )
                .child(mark)
                .into_any_element()
        };
        let end = match row.state {
            FontState::Here | FontState::Found => {
                state(icon_image(Icon::Check, self.good()).into_any_element())
            }
            FontState::Waiting => {
                state(waiting(14.0, palette.accent, search.since).into_any_element())
            }
            FontState::Unknown | FontState::Failed => {
                let open = (self.font_menu.as_ref())
                    .is_some_and(|menu| (menu.search, menu.row) == (search.id, index));
                let id = search.id;
                let (ground, edge) = if open {
                    (palette.hover, palette.accent)
                } else {
                    (palette.well, palette.border)
                };
                let family = (row.instead.clone())
                    .or_else(|| self.fallback_font.clone())
                    .unwrap_or_default();
                control(("font-instead", index), palette, false)
                    .w(px(138.0))
                    .h(px(28.0))
                    .gap(px(metrics::SPACE_XS))
                    .bg(rgb(ground))
                    .border_color(rgb(edge))
                    .tooltip(tooltip(
                        strings::font_missing(&row.name, row.state),
                        palette,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.5))
                            .child(family),
                    )
                    .child(
                        icon_image(Icon::ChevronDown, palette.text_muted)
                            .size(px(metrics::ICON_SMALL)),
                    )
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_font_menu(id, index, cx);
                    }))
                    .into_any_element()
            }
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(metrics::SPACE_S))
            .h(px(FONT_ROW))
            .child(name)
            .child(end)
    }

    /// The color of what went well.
    pub(super) fn good(&self) -> u32 {
        if self.dark { 0x7bd88f } else { 0x1e7a3a }
    }

    /// The families to put in place of a font that is not there, if their
    /// list is open for this search: the row it belongs to and the list.
    pub(super) fn font_menu_view(
        &self,
        search: &FontSearch,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<(usize, Stateful<Div>)> {
        let menu = (self.font_menu.as_ref()).filter(|menu| menu.search == search.id)?;
        let row = search.rows.get(menu.row)?;
        let (id, index) = (search.id, menu.row);
        let list = || {
            div()
                .id("font-menu")
                .occlude()
                .flex()
                .flex_col()
                .w(px(LIST))
                .p(px(metrics::SPACE_XS))
                .rounded(px(metrics::SPACE_S))
                .border_1()
                .border_color(rgb(palette.border))
                .bg(rgb(palette.raised))
                .shadow(vec![raised_shadow(palette, 2.0)])
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        };
        let option = |key: usize, family: String, letters: Option<String>, given| {
            let chosen = row.instead == given;
            control(("font-option", key), palette, false)
                .h(px(32.0))
                .gap(px(metrics::SPACE_S))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(15.0))
                        .when_some(letters, |this, letters| this.font_family(letters))
                        .child(family),
                )
                .when(chosen, |this| {
                    this.child(icon_image(Icon::Check, palette.accent))
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    // The list goes away, and the focus must not go with it.
                    window.focus(if this.dialog.is_some() {
                        &this.dialog_focus
                    } else {
                        &this.focus
                    });
                    this.use_instead(id, index, given.clone(), cx);
                }))
        };
        let own = |family: &String| Some(family.clone()).filter(|family| self.is_readable(family));
        if let Some(field) = &menu.all {
            let query = field.read(cx).text().trim().to_lowercase();
            let installed = self.font_families.get().map_or(&[][..], Vec::as_slice);
            let families = (installed.iter())
                .filter(|family| query.is_empty() || family.to_lowercase().contains(&query))
                .take(LISTED);
            let options: Vec<_> = families
                .enumerate()
                .map(|(key, family)| option(key, family.clone(), own(family), Some(family.clone())))
                .collect();
            let none = options.is_empty();
            return Some((
                index,
                list()
                    .child(div().p(px(metrics::SPACE_XS)).child(field.clone()))
                    .children(options)
                    .when(none, |this| {
                        this.child(
                            muted(strings::no_fonts_found(), palette).p(px(metrics::SPACE_S)),
                        )
                    }),
            ));
        }
        let mut options = Vec::new();
        let found = (search.rows.iter()).filter(|row| row.state == FontState::Found);
        for row in found.take(OFFERED) {
            options.push((
                row.name.clone(),
                row.letters.clone(),
                Some(row.name.clone()),
            ));
        }
        if let Some(fallback) = &self.fallback_font {
            options.push((fallback.clone(), own(fallback), None));
        }
        if let Some(chosen) = &row.instead
            && !options
                .iter()
                .any(|(_, _, given)| given.as_ref() == Some(chosen))
        {
            options.push((chosen.clone(), own(chosen), Some(chosen.clone())));
        }
        let options: Vec<_> = (options.into_iter().enumerate())
            .map(|(key, (family, letters, given))| option(key, family, letters, given))
            .collect();
        let all = control("font-all", palette, false)
            .h(px(32.0))
            .child(
                muted(strings::all_fonts(), palette)
                    .flex_1()
                    .text_size(px(12.5)),
            )
            .child(icon_image(Icon::ChevronRight, palette.text_muted).size(px(metrics::ICON_SMALL)))
            .on_click(cx.listener(|this, _, window, cx| {
                let palette = this.palette();
                let field =
                    cx.new(|cx| FieldView::new(String::new(), palette, window, cx, |v, _, _| v));
                cx.observe(&field, |_, _, cx| cx.notify()).detach();
                window.focus(&field.read(cx).focus);
                if let Some(menu) = &mut this.font_menu {
                    menu.all = Some(field);
                }
                cx.notify();
            }));
        Some((index, list().children(options).child(all)))
    }

    /// What is told of the fonts over the canvas of a project just opened.
    pub(super) fn font_notice(
        &self,
        room: f32,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let current = self.projects.current();
        let search = (self.font_searches.iter().rev())
            .find(|search| search.project == Some(current) && search.listed)?;
        let id = search.id;
        let busy = search.busy();
        // Those that were already here are not news.
        let looked = search
            .rows
            .iter()
            .filter(|row| row.state != FontState::Here);
        let all = looked.clone().count();
        let count = |state| looked.clone().filter(|row| row.state == state).count();
        let (waiting_for, found) = (count(FontState::Waiting), count(FontState::Found));
        let missing: Vec<usize> = search.missing().map(|(index, _)| index).collect();
        let (title, detail) = if busy {
            (
                strings::fonts_looking().to_owned(),
                strings::count_of(all - waiting_for, all),
            )
        } else {
            let names: Vec<(&str, Option<&str>)> = (missing.iter())
                .map(|index| &search.rows[*index])
                .map(|row| {
                    let shown = row.instead.as_deref().or(self.fallback_font.as_deref());
                    (row.name.as_str(), shown)
                })
                .collect();
            (strings::fonts_kept(found), strings::fonts_instead(&names))
        };
        let mark = if busy {
            waiting(metrics::ICON, palette.accent, search.since).into_any_element()
        } else if found == 0 {
            icon_image(Icon::Text, palette.accent).into_any_element()
        } else {
            icon_image(Icon::Check, self.good()).into_any_element()
        };
        let shown = appeared(search.since, motion::OPEN);
        let shown = match search.leaving {
            Some(since) => 1.0 - appeared(since, motion::CLOSE),
            // From one text to another it stays where it is.
            None if busy => shown,
            None => 1.0,
        };
        let width = NOTICE.0.min(room - 2.0 * metrics::SPACE_M);
        let part = (all - waiting_for) as f32 / all.max(1) as f32;
        let bar = div()
            .relative()
            .occlude()
            .flex()
            .items_center()
            .gap(px(metrics::SPACE_M))
            .w(px(width))
            .h(px(NOTICE.1))
            .pl(px(metrics::SPACE_M + 2.0))
            .pr(px(metrics::SPACE_S))
            .overflow_hidden()
            .rounded(px(metrics::RADIUS_L))
            .border_1()
            .border_color(rgb(palette.border))
            .bg(rgb(palette.raised))
            .shadow(vec![raised_shadow(palette, 2.0)])
            .child(mark)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .when(!detail.is_empty(), |this| {
                        this.child(
                            muted(detail, palette)
                                .truncate()
                                .text_size(px(metrics::TEXT_S)),
                        )
                    }),
            )
            .when(!busy && !missing.is_empty(), |this| {
                this.child(
                    icon_button(
                        "notice-fonts",
                        Icon::Text,
                        strings::change_font_instead(),
                        palette,
                        search.open,
                    )
                    .size(px(32.0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let search = this.font_searches.iter_mut().find(|search| search.id == id);
                        if let Some(search) = search {
                            search.open = !search.open;
                        }
                        this.font_menu = None;
                        this.find_symbols(cx);
                        cx.notify();
                    })),
                )
            })
            .when(!busy, |this| {
                this.child(
                    icon_button(
                        "notice-close",
                        Icon::Close,
                        strings::close_notice(),
                        palette,
                        false,
                    )
                    .size(px(32.0))
                    .on_click(cx.listener(move |this, _, _, cx| this.close_notice(id, cx))),
                )
            })
            .when(busy, |this| {
                this.child(
                    div()
                        .absolute()
                        .left_0()
                        .bottom_0()
                        .h(px(3.0))
                        .w(gpui::relative(part))
                        .bg(rgb(palette.accent)),
                )
            });
        let panel = (search.open && !busy && !missing.is_empty()).then(|| {
            let rows: Vec<Div> = (missing.iter())
                .map(|index| self.font_row(search, *index, palette, cx))
                .collect();
            let menu = self.font_menu_view(search, palette, cx).map(|(row, menu)| {
                let line = missing.iter().position(|index| *index == row).unwrap_or(0);
                let top = metrics::SPACE_XS + FONT_ROW * (line + 1) as f32;
                menu.absolute().right(px(metrics::SPACE_M)).top(px(top))
            });
            div()
                .relative()
                .occlude()
                .w(px(width))
                .px(px(metrics::SPACE_M + 2.0))
                .py(px(metrics::SPACE_XS))
                .rounded(px(metrics::RADIUS_L))
                .border_1()
                .border_color(rgb(palette.border))
                .bg(rgb(palette.raised))
                .shadow(vec![raised_shadow(palette, 2.0)])
                .children(rows)
                .children(menu)
        });
        Some(
            div()
                .absolute()
                .top(px(self.notice_top()))
                .left(px(
                    (room - width) / 2.0 + motion::OPEN_DISTANCE * (shown - 1.0)
                ))
                .opacity(shown)
                .flex()
                .flex_col()
                .gap(px(metrics::SPACE_S))
                // The canvas under it does not take what is done here.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(bar)
                .children(panel),
        )
    }
}
