//! The import window: a file of Figma is chosen or dropped, looked at with its
//! fonts and with what changes, and only then opened.

use std::{
    collections::{BTreeSet, HashSet},
    sync::{Arc, Mutex, PoisonError},
};

use super::export_view::{Shared, fitted, paint_picture, with_exporter};
use super::font_search::{FONT_ROW, appeared, waiting};
use super::project_bar::Slide;
use super::*;
use crate::motion;
use designer_core::{FamilyUses, SharedPage};
use designer_engine::import::Loss;
use designer_render::{
    RenderContext,
    export::{Assets, Subject},
};
use designer_ui::{Corners, RenderImage, point, size};

/// Colors of the sheets that open when a file is over them.
const SHEETS: [u32; 2] = [0xff6b4a, 0xffc145];
/// Colors of what is drawn on the one in front.
const DRAWN: (u32, u32) = (0x12454f, 0xd9d3de);
/// Size of a sheet.
const SHEET: (f32, f32) = (92.0, 120.0);
/// Around the layers that change.
const MARK: u32 = 0xd6246b;
/// Layers marked at most in a page.
const MARKED: usize = 300;
/// Height of the page shown and free room around it.
const STAGE: (f32, f32) = (366.0, 24.0);
/// Size of the miniature of a page, and of the paper in it.
const MINI: (f32, f32) = (176.0, 106.0);
const PAPER: (f32, f32) = (164.0, 70.0);
/// How much narrower a page is when they do not all fit, so that the next one
/// peeks out.
const PEEK: f32 = 26.0;
/// Width of the column with what there is in the file.
const COLUMN: f32 = 332.0;
/// Heights of the numbers of the file and of the title of its fonts.
const COUNTS: f32 = 66.0;
const FONTS_HEAD: f32 = 34.0;
/// Lowest place of the list of families, so that it is whole.
const MENU_TOP: f32 = 236.0;
/// Fonts in view without scrolling.
const FONTS: f32 = 4.0;
/// Narrower than this, the column goes under the pages.
const COMPACT: f32 = 800.0;
/// How far the window rises when the file is shown.
const RISE: f32 = 14.0;

/// A page drawn.
#[derive(Clone)]
struct Picture {
    image: Arc<RenderImage>,
    /// The part of the page it shows.
    area: Rect,
}

/// The page chosen, drawn in large.
struct Large {
    page: usize,
    version: u32,
    /// `None` for a page with nothing.
    picture: Option<Picture>,
    since: Instant,
}

struct PageView {
    name: String,
    /// Fonts of its texts, in lowercase.
    families: BTreeSet<String>,
    /// Changes when it has to be drawn again.
    version: u32,
    /// The version drawn, and how it came out.
    small: Option<(u32, Option<Picture>)>,
}

/// What changes of one kind.
struct Group {
    kind: Loss,
    count: usize,
    /// The first explanation of the file.
    detail: String,
    /// Where its layers are, by the place of their page.
    places: HashMap<usize, Vec<Rect>>,
}

/// A file that was read and is not open yet.
struct Review {
    name: String,
    bytes: u64,
    document: Document,
    layers: usize,
    omitted: usize,
    fonts: u64,
    pages: Vec<PageView>,
    groups: Vec<Group>,
    page: usize,
    /// The group whose layers are marked, and since when.
    marked: Option<(usize, Instant)>,
    large: Option<Large>,
    /// What it takes the place of while it comes in.
    before: Option<Large>,
    since: Instant,
}

#[derive(Default)]
enum Stage {
    #[default]
    Choose,
    Reading(String, Instant),
    /// The name of a file and why it cannot be read.
    Failed(String, String),
    Review(Box<Review>),
}

/// The window on its way to the tab of the project.
#[derive(Clone, Copy)]
struct Flight {
    from: (f32, f32, f32, f32),
    since: Instant,
}

/// What the import window has open.
#[derive(Default)]
pub(super) struct Importing {
    stage: Stage,
    /// Tells the latest file from those before.
    ticket: u64,
    /// How open the sheets are.
    over: Slide,
    /// Whether a page is being drawn.
    drawing: bool,
    /// Pixels in a unit of the interface.
    scale: f32,
    measures: Arc<Mutex<RenderContext>>,
    fonts_scroll: designer_ui::ScrollHandle,
    flight: Option<Flight>,
}

impl Importing {
    fn review(&self) -> Option<&Review> {
        match &self.stage {
            Stage::Review(review) => Some(review),
            _ => None,
        }
    }

    fn review_mut(&mut self) -> Option<&mut Review> {
        match &mut self.stage {
            Stage::Review(review) => Some(review),
            _ => None,
        }
    }

    /// Whether there is a file ready to be opened.
    pub fn is_ready(&self) -> bool {
        self.review().is_some()
    }
}

/// Where the layers with some identifiers are in a page.
fn places(
    nodes: &[SharedNode],
    origin: (f64, f64),
    wanted: &HashSet<NodeId>,
    found: &mut HashMap<NodeId, Rect>,
) {
    for node in nodes {
        let bounds = node.bounds.translated(origin.0, origin.1);
        if wanted.contains(&node.id) {
            found.insert(node.id, bounds);
        }
        places(&node.children, (bounds.x, bounds.y), wanted, found);
    }
}

/// The warnings by what they are about, first those with more layers.
fn groups(result: &ImportResult) -> Vec<Group> {
    let warnings = &result.report.warnings;
    let wanted = warnings.iter().filter_map(|warning| warning.node).collect();
    let mut found = Vec::new();
    for page in &result.document.pages {
        let mut here = HashMap::new();
        places(&page.nodes, (0.0, 0.0), &wanted, &mut here);
        found.push(here);
    }
    let mut kinds: HashMap<Loss, (HashSet<NodeId>, Group)> = HashMap::new();
    for warning in warnings {
        let (known, group) = kinds.entry(warning.kind).or_insert_with(|| {
            let group = Group {
                kind: warning.kind,
                count: 0,
                detail: warning.detail.clone(),
                places: HashMap::new(),
            };
            (HashSet::new(), group)
        });
        // A layer counts once, whatever it loses.
        if warning.node.is_some_and(|node| !known.insert(node)) {
            continue;
        }
        group.count += 1;
        let place = warning.node.and_then(|node| {
            let page = found.iter().position(|page| page.contains_key(&node))?;
            Some((page, found[page][&node]))
        });
        if let Some((page, bounds)) = place {
            group.places.entry(page).or_default().push(bounds);
        }
    }
    let mut groups: Vec<Group> = kinds.into_values().map(|(_, group)| group).collect();
    groups.sort_by_key(|group| (std::cmp::Reverse(group.count), group.kind));
    groups
}

/// Draw a page so that it fits in some pixels, and also in fewer. `None` if it
/// has nothing.
fn draw_page(
    page: &Page,
    assets: &Assets,
    rooms: &[(f32, f32)],
    measures: &Mutex<RenderContext>,
    exporter: &Shared,
    device: Option<(vello::wgpu::Device, vello::wgpu::Queue)>,
) -> Result<Option<Vec<Picture>>, String> {
    let subject = {
        let mut context = measures.lock().unwrap_or_else(PoisonError::into_inner);
        Subject::new(page, None, &mut context)
    };
    let Some(subject) = subject else {
        return Ok(None);
    };
    let area = subject.area();
    let fit = |(width, height): (f32, f32)| {
        (f64::from(width) / area.width)
            .min(f64::from(height) / area.height)
            .min(16.0)
    };
    let scale = fit(rooms[0]);
    let (width, height) = subject.pixels(scale);
    let mut pixels = with_exporter(exporter, device, |exporter| {
        exporter.tile(&subject, assets, scale, (0, 0), (width, height))
    })?;
    for pixel in pixels.as_chunks_mut::<4>().0 {
        // The interface takes the colors the other way round.
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    let first = image::RgbaImage::from_raw(width, height, pixels)
        .ok_or_else(|| "the picture has another size".to_owned())?;
    let mut drawn = Vec::new();
    let picture = |pixels| Picture {
        image: Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])),
        area,
    };
    for room in &rooms[1..] {
        let (width, height) = subject.pixels(fit(*room));
        let filter = image::imageops::FilterType::Triangle;
        drawn.push(picture(image::imageops::resize(
            &first, width, height, filter,
        )));
    }
    drawn.insert(0, picture(first));
    Ok(Some(drawn))
}

/// The only file of some, if it can be imported.
pub(super) fn importable(paths: &[PathBuf]) -> Option<&PathBuf> {
    let [path] = paths else {
        return None;
    };
    let extension = path.extension()?;
    ["fig", "json"]
        .iter()
        .any(|known| extension.eq_ignore_ascii_case(known))
        .then_some(path)
}

impl Shell {
    /// Read a Figma file and show it in the window. The open documents stay as
    /// they are until it is accepted.
    pub(super) fn read_import(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear_import(cx);
        self.show_dialog(Dialog::Import, window, cx);
        let ticket = self.importing.ticket;
        let name = path.file_name().map_or_else(
            || path.to_string_lossy().into_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        self.importing.stage = Stage::Reading(name.clone(), Instant::now());
        cx.spawn(async move |this, cx| {
            let work = cx.background_spawn(async move {
                let bytes = std::fs::metadata(&path).map_or(0, |file| file.len());
                let imported = import::import_figma_file(&path)?;
                let groups = groups(&imported);
                let pages = (imported.document.pages.iter())
                    .map(|page| PageView {
                        name: page.name.clone(),
                        families: page.font_families().into_keys().collect(),
                        version: 0,
                        small: None,
                    })
                    .collect();
                Ok::<_, import::ImportError>((bytes, imported, groups, pages))
            });
            let read = work.await;
            this.update(cx, |this, cx| {
                if this.importing.ticket != ticket {
                    return;
                }
                this.importing.stage = match read {
                    Ok((bytes, imported, groups, pages)) => {
                        let fonts = this.look_for_fonts(&imported.document, None, cx);
                        this.find_symbols(cx);
                        Stage::Review(Box::new(Review {
                            name,
                            bytes,
                            layers: imported.report.imported_nodes,
                            omitted: imported.report.omitted_warnings,
                            document: imported.document,
                            fonts,
                            pages,
                            groups,
                            page: 0,
                            marked: None,
                            large: None,
                            before: None,
                            since: Instant::now(),
                        }))
                    }
                    Err(error) => Stage::Failed(name, strings::import_reason(&error)),
                };
                this.draw_import(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Forget the file that was being looked at.
    pub(super) fn clear_import(&mut self, cx: &mut Context<Self>) {
        self.importing.ticket += 1;
        self.importing.drawing = false;
        let Stage::Review(review) = std::mem::take(&mut self.importing.stage) else {
            return;
        };
        self.forget_fonts(review.fonts);
        let small = review.pages.into_iter().filter_map(|page| page.small?.1);
        let large = [review.large, review.before].into_iter().flatten();
        let pictures: Vec<Picture> = small
            .chain(large.filter_map(|large| large.picture))
            .collect();
        drop_pictures(pictures, cx);
    }

    /// Choose the file in a window of the system.
    pub(super) fn open_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = chosen.await;
            match result {
                Ok(Ok(Some(paths))) => {
                    let Some(path) = paths.first().cloned() else {
                        return;
                    };
                    this.update_in(cx, |this, window, cx| this.read_import(path, window, cx))
                        .ok();
                }
                Ok(Ok(None)) | Err(_) => {}
                Ok(Err(error)) => {
                    this.update(cx, |this, cx| {
                        this.status = Some(Notice::lasting(strings::dialog_failed(&error)));
                        cx.notify();
                    })
                    .ok();
                }
            }
        })
        .detach();
    }

    /// Open the file as a project, without waiting for its fonts.
    pub(super) fn apply_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.a11y_focus = A11yNodeId(A11Y_IMPORT_APPLY);
        if self.dialog != Some(Dialog::Import) || !self.importing.is_ready() {
            return;
        }
        self.settled(window, cx, |this, window, cx| {
            let Some(review) = this.importing.review() else {
                return;
            };
            let (document, fonts) = (review.document.clone(), review.fonts);
            let changes = review.groups.iter().map(|group| group.count).sum::<usize>();
            let told = strings::import_applied(review.layers, changes + review.omitted);
            this.importing.flight = motion::enabled().then(|| Flight {
                from: this.dialog_frame(Dialog::Import, window),
                since: Instant::now(),
            });
            this.font_menu = None;
            this.show_document(Session::new(document), window, cx);
            this.status = Some(told.into());
            this.fonts_opened(fonts, cx);
            this.redraw(cx);
        });
    }

    /// A font of the file came, or did not.
    pub(super) fn import_font_arrived(&mut self, id: u64, name: &str, cx: &mut Context<Self>) {
        let name = name.trim().to_lowercase();
        let review = self.importing.review_mut();
        if let Some(review) = review.filter(|review| review.fonts == id) {
            for page in &mut review.pages {
                page.version += u32::from(page.families.contains(&name));
            }
            self.draw_import(cx);
        }
    }

    /// Give another family to some texts of the file.
    pub(super) fn import_family_changed(
        &mut self,
        uses: &FamilyUses,
        family: &str,
        cx: &mut Context<Self>,
    ) {
        if let Some(review) = self.importing.review_mut() {
            let before = review.document.clone();
            review.document.set_family(uses, family);
            let pages = review.pages.iter_mut().zip(&review.document.pages);
            for ((view, page), before) in pages.zip(&before.pages) {
                if !page.is_same(before) {
                    view.families = page.font_families().into_keys().collect();
                    view.version += 1;
                }
            }
            self.draw_import(cx);
        }
        cx.notify();
    }

    /// Draw what is not up to date: the page chosen first, and then the
    /// miniatures, one after another.
    fn draw_import(&mut self, cx: &mut Context<Self>) {
        if self.importing.drawing || self.canvas.borrow().preparing() {
            return;
        }
        let (ticket, scale) = (self.importing.ticket, self.importing.scale.max(1.0));
        let Some(review) = self.importing.review() else {
            return;
        };
        let current = |page: usize| {
            let small = &review.pages[page].small;
            (small.as_ref()).is_some_and(|(version, _)| *version == review.pages[page].version)
        };
        let chosen = review.page;
        let large = !review.large.as_ref().is_some_and(|large| {
            (large.page, large.version) == (chosen, review.pages[chosen].version)
        });
        let index = if large {
            chosen
        } else {
            match (0..review.pages.len()).find(|page| !current(*page)) {
                Some(index) => index,
                None => return,
            }
        };
        let small = (PAPER.0 * scale, PAPER.1 * scale);
        let rooms = if large {
            // As wide as the window lets it be.
            let wide = (560.0 - 2.0 * STAGE.1, STAGE.0 - 2.0 * STAGE.1);
            vec![(wide.0 * scale, wide.1 * scale), small]
        } else {
            vec![small]
        };
        let version = review.pages[index].version;
        let page: SharedPage = review.document.pages[index].clone();
        let assets = review.document.assets.clone();
        let measures = self.importing.measures.clone();
        let exporter = self.exporting.exporter.clone();
        let device = self.canvas.borrow().device();
        self.importing.drawing = true;
        cx.spawn(async move |this, cx| {
            let work = cx.background_spawn(async move {
                draw_page(&page, &assets, &rooms, &measures, &exporter, device)
            });
            let drawn = work.await;
            this.update(cx, |this, cx| {
                this.exporting.used = Some(Instant::now());
                if this.importing.ticket != ticket {
                    return;
                }
                this.importing.drawing = false;
                let drawn = drawn.unwrap_or_else(|error| {
                    log::error!("A page of the file could not be drawn: {error}");
                    None
                });
                this.show_drawn(index, version, large, drawn, cx);
                this.draw_import(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn show_drawn(
        &mut self,
        index: usize,
        version: u32,
        large: bool,
        drawn: Option<Vec<Picture>>,
        cx: &mut Context<Self>,
    ) {
        let Some(review) = self.importing.review_mut() else {
            return;
        };
        let mut drawn = drawn.unwrap_or_default();
        let small = drawn.pop();
        let mut old = Vec::new();
        old.extend(
            review.pages[index]
                .small
                .take()
                .and_then(|(_, small)| small),
        );
        review.pages[index].small = Some((version, small));
        if large {
            let new = Large {
                page: index,
                version,
                picture: drawn.pop(),
                since: Instant::now(),
            };
            old.extend(review.before.take().and_then(|large| large.picture));
            review.before = review.large.replace(new);
        }
        drop_pictures(old, cx);
    }

    /// Show another page of the file.
    fn choose_import_page(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(review) = self.importing.review_mut()
            && index < review.pages.len()
        {
            review.page = index;
            self.draw_import(cx);
        }
        cx.notify();
    }

    fn mark_import(&mut self, group: Option<usize>, cx: &mut Context<Self>) {
        if let Some(review) = self.importing.review_mut()
            && review.marked.map(|(group, _)| group) != group
        {
            review.marked = group.map(|group| (group, Instant::now()));
            cx.notify();
        }
    }

    /// Go to the next page where a group has layers.
    fn follow_import(&mut self, group: usize, cx: &mut Context<Self>) {
        let Some(review) = self.importing.review() else {
            return;
        };
        let count = review.pages.len();
        let next = (1..=count)
            .map(|step| (review.page + step) % count)
            .find(|page| review.groups[group].places.contains_key(page));
        if let Some(next) = next {
            self.choose_import_page(next, cx);
        }
    }

    /// Whether something of the window moves; also lets go of the file once
    /// the window is closed.
    pub(super) fn import_moving(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        let shown = self.dialog == Some(Dialog::Import);
        let leaving = (self.dialog_leaving).is_some_and(|(dialog, _)| dialog == Dialog::Import);
        if !shown && !leaving && !matches!(self.importing.stage, Stage::Choose) {
            self.clear_import(cx);
        }
        let scale = window.scale_factor();
        if self.importing.scale != scale {
            self.importing.scale = scale;
        }
        if shown {
            // It waited for the graphics card.
            self.draw_import(cx);
        }
        let state = &mut self.importing;
        let over = window.files_over() || matches!(state.stage, Stage::Reading(..));
        state.over.aim(if over { 1.0 } else { 0.0 });
        state.flight = state
            .flight
            .filter(|flight| flight.since.elapsed() < motion::GATHER);
        let recent = |since: Instant, length| motion::enabled() && since.elapsed() < length;
        let moving = match &state.stage {
            Stage::Choose | Stage::Failed(..) => false,
            Stage::Reading(..) => motion::enabled(),
            Stage::Review(review) => {
                recent(review.since, motion::OPEN)
                    || (review.large.as_ref())
                        .is_some_and(|large| recent(large.since, motion::LETTERS))
                    || (review.marked).is_some_and(|(_, since)| recent(since, motion::HOVER_IN))
            }
        };
        state.flight.is_some() || shown && (state.over.moving() || moving)
    }

    /// The window gathered into its tab, over everything.
    pub(super) fn import_flight(&self, palette: &Palette) -> Option<Div> {
        let flight = self.importing.flight?;
        let at = flight.since.elapsed().as_secs_f32() / motion::GATHER.as_secs_f32();
        let part = |from: f32, to: f32| ((at - from) / (to - from)).clamp(0.0, 1.0);
        let way = motion::sweep(part(0.12, 0.85));
        let to = self.shown_tab();
        let between = |from: f32, to: f32| from + (to - from) * way;
        Some(
            div()
                .absolute()
                .inset_0()
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .bg(designer_ui::rgba(palette.scrim))
                        .opacity(1.0 - part(0.1, 0.8)),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(between(flight.from.0, to.0)))
                        .top(px(between(flight.from.1, to.1)))
                        .w(px(between(flight.from.2, to.2)))
                        .h(px(between(flight.from.3, to.3)))
                        .rounded(px(between(metrics::RADIUS_XL, metrics::SPACE_S)))
                        .bg(rgb(palette.band))
                        .opacity(part(0.0, 0.14) * (1.0 - part(0.82, 1.0))),
                ),
        )
    }

    /// What an assistive program is told of the window.
    pub(super) fn import_told(&self) -> String {
        match &self.importing.stage {
            Stage::Choose => strings::import_no_result().to_owned(),
            Stage::Reading(name, _) => strings::import_reading(name),
            Stage::Failed(name, reason) => format!("{}. {reason}", strings::import_failed(name)),
            Stage::Review(review) => {
                let mut told = vec![
                    review.name.clone(),
                    strings::import_counts(
                        review.pages.len(),
                        review.layers,
                        review.document.assets.len(),
                    ),
                ];
                told.extend(self.font_search(review.fonts).map(|fonts| fonts.told()));
                told.extend(review.groups.iter().map(|group| {
                    let (name, outcome) = strings::import_loss(group.kind);
                    format!("{} {name}: {outcome}", group.count)
                }));
                told.retain(|part| !part.is_empty());
                told.join(". ")
            }
        }
    }

    // The window.

    pub(super) fn import_window(
        &self,
        width: f32,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let line = || div().flex_none().h(px(1.0)).bg(rgb(palette.border));
        let review = self.importing.review();
        let body = match review {
            Some(review) => {
                let shown = appeared(review.since, motion::OPEN);
                self.import_review(review, width, palette, cx)
                    .opacity(shown)
                    .top(px(RISE * (1.0 - shown)))
            }
            None => self.import_choice(width, palette, cx),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(self.import_heading(review, palette, cx))
            .child(line())
            .child(body.relative().flex_1().min_h_0())
            // Out of the rows with what changes, nothing is marked.
            .on_mouse_move(cx.listener(|this, _, _, cx| this.mark_import(None, cx)))
    }

    fn import_heading(
        &self,
        review: Option<&Review>,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let chip = review.map(|review| {
            div()
                .flex()
                .items_center()
                .min_w_0()
                .h(px(32.0))
                .pl(px(10.0))
                .gap(px(metrics::SPACE_S))
                .rounded(px(metrics::SPACE_S))
                .bg(rgb(palette.well))
                .child(icon_image(Icon::FilePlus, palette.accent))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_weight(designer_ui::FontWeight::SEMIBOLD)
                        .child(review.name.clone()),
                )
                .child(
                    muted(strings::file_size(review.bytes), palette)
                        .flex_none()
                        .pr(px(metrics::SPACE_XS))
                        .text_size(px(metrics::TEXT_S)),
                )
                .child(
                    div()
                        .flex_none()
                        .w(px(1.0))
                        .h(px(18.0))
                        .bg(rgb(palette.border)),
                )
                .child(
                    icon_button(
                        "import-other",
                        Icon::FolderOpen,
                        strings::import_other_file(),
                        palette,
                        false,
                    )
                    .size(px(32.0))
                    .on_click(cx.listener(|this, _, window, cx| this.open_import(window, cx))),
                )
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(metrics::SPACE_L))
            .h(px(60.0))
            .pl(px(metrics::SPACE_L))
            .pr(px(metrics::SPACE_M))
            .child(
                div()
                    .flex_none()
                    .text_size(px(metrics::TEXT_L))
                    .font_weight(designer_ui::FontWeight::BOLD)
                    .child(strings::import_title()),
            )
            .child(div().flex().flex_1().min_w_0().children(chip))
            .children(self.close_button(palette, cx))
    }

    /// Where the file is dropped, and how to get it out of Figma.
    fn import_choice(&self, width: f32, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let state = &self.importing;
        let open = state.over.at().clamp(0.0, 1.0);
        let (title, detail, failed) = match &state.stage {
            Stage::Reading(name, _) => (
                strings::import_reading(name),
                strings::import_drop_detail().to_owned(),
                false,
            ),
            Stage::Failed(name, reason) if open < 0.5 => {
                (strings::import_failed(name), reason.clone(), true)
            }
            _ if open >= 0.5 => (
                strings::import_drop().to_owned(),
                strings::import_drop_detail().to_owned(),
                false,
            ),
            _ => (
                strings::import_zone().to_owned(),
                strings::import_zone_detail().to_owned(),
                false,
            ),
        };
        let hot = open >= 0.5;
        let edge = if hot {
            palette.accent
        } else if failed {
            0xe0526f
        } else {
            palette.border
        };
        let sheet = |left: f32, top: f32, color: u32| {
            div()
                .absolute()
                .left(px(120.0 - SHEET.0 / 2.0 + left))
                .top(px(18.0 + top))
                .w(px(SHEET.0))
                .h(px(SHEET.1))
                .rounded(px(metrics::RADIUS_L))
                .bg(rgb(color))
                .shadow(vec![raised_shadow(palette, 1.0)])
        };
        // They open to the sides, and the one in front rises.
        let aside = 33.0 + 41.0 * open;
        let sheets = div().relative().flex_none().w(px(240.0)).h(px(156.0));
        let sheets = if failed {
            sheets.child(
                sheet(0.0, 0.0, 0xffffff)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon_image(Icon::Close, 0xc4164f).size(px(32.0))),
            )
        } else {
            let bar = |top: f32, width: f32| {
                div()
                    .absolute()
                    .left(px(12.0))
                    .top(px(top))
                    .w(px(width))
                    .h(px(7.0))
                    .rounded(px(3.0))
                    .bg(rgb(DRAWN.1))
            };
            sheets
                .child(sheet(-aside, 16.0, SHEETS[0]))
                .child(sheet(aside, 16.0, SHEETS[1]))
                .child(
                    sheet(0.0, -18.0 * open, 0xffffff)
                        .child(
                            div()
                                .absolute()
                                .left(px(12.0))
                                .top(px(12.0))
                                .w(px(68.0))
                                .h(px(44.0))
                                .rounded(px(metrics::RADIUS))
                                .bg(rgb(DRAWN.0)),
                        )
                        .child(
                            div()
                                .absolute()
                                .left(px(50.0))
                                .top(px(20.0))
                                .size(px(24.0))
                                .rounded_full()
                                .bg(rgb(SHEETS[1])),
                        )
                        .child(bar(66.0, 68.0))
                        .child(bar(80.0, 46.0)),
                )
        };
        let reading = match &state.stage {
            Stage::Reading(_, since) => Some(waiting(22.0, palette.accent, *since)),
            _ => None,
        };
        let zone = div()
            .id("import-zone")
            .tab_index(0)
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .items_center()
            .justify_center()
            .px(px(metrics::SPACE_L))
            .rounded(px(metrics::SPACE_M))
            .border_2()
            .border_color(rgb(edge))
            .bg(rgb(if hot {
                palette.selected_soft
            } else {
                palette.row
            }))
            .cursor_pointer()
            .focus(|style| style.border_color(rgb(palette.focus_ring)))
            .when(!hot, |this| {
                this.child(motion::hover(palette.hover, metrics::RADIUS_L))
            })
            .child(sheets)
            .child(
                div()
                    .relative()
                    .pt(px(metrics::SPACE_M))
                    .text_size(px(20.0))
                    .font_weight(designer_ui::FontWeight::BOLD)
                    .text_center()
                    .child(title),
            )
            .child(
                muted(detail, palette)
                    .relative()
                    .pt(px(metrics::SPACE_S))
                    .max_w(px(620.0))
                    .text_size(px(14.0))
                    .text_center(),
            )
            .child(
                div()
                    .relative()
                    .h(px(46.0))
                    .pt(px(metrics::SPACE_M))
                    .children(reading),
            )
            .on_click(cx.listener(|this, _, window, cx| this.open_import(window, cx)));
        let steps = strings::import_steps();
        let last = steps.len() - 1;
        let compact = width < COMPACT;
        let steps = steps.into_iter().enumerate().map(|(index, step)| {
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap(px(metrics::SPACE_M))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(28.0))
                        .rounded_full()
                        .bg(rgb(palette.well))
                        .text_color(rgb(palette.accent))
                        .font_weight(designer_ui::FontWeight::BOLD)
                        .child((index + 1).to_string()),
                )
                .child(div().flex_1().min_w_0().child(step))
                .when(index < last && !compact, |this| {
                    this.child(
                        icon_image(Icon::ChevronRight, palette.text_muted)
                            .size(px(14.0))
                            .mr(px(metrics::SPACE_L)),
                    )
                })
        });
        div()
            .flex()
            .flex_col()
            .p(px(metrics::SPACE_L))
            .gap(px(metrics::SPACE_L))
            .child(zone)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .when(compact, |this| this.flex_col().gap(px(metrics::SPACE_S)))
                    .children(steps),
            )
    }

    /// The file before it is opened.
    fn import_review(
        &self,
        review: &Review,
        width: f32,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let compact = width < COMPACT;
        let pages = div()
            .flex()
            .flex_col()
            .min_w_0()
            .gap(px(metrics::SPACE_M))
            .when(!compact, |this| this.flex_1())
            .child(self.import_stage(review, palette))
            .child(
                div()
                    .id("import-pages")
                    .flex()
                    .flex_none()
                    .gap(px(metrics::FLOAT_MARGIN))
                    .overflow_x_scroll()
                    .children(
                        (0..review.pages.len())
                            .map(|index| self.import_page(review, index, palette, cx)),
                    ),
            );
        let main = div()
            .id("import-review")
            .flex()
            .flex_1()
            .min_h_0()
            .px(px(metrics::SPACE_L))
            .pt(px(20.0))
            .pb(px(metrics::SPACE_M))
            .gap(px(metrics::SPACE_XL))
            .when(compact, |this| this.flex_col().overflow_y_scroll())
            .child(pages)
            .child(self.import_column(review, compact, palette, cx));
        let hue = theme::hue(self.accent, self.screen);
        let open = div()
            .id("import-apply")
            .tab_index(0)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .w(px(88.0))
            .h(px(36.0))
            .rounded(px(metrics::SPACE_S))
            .border_2()
            .border_color(rgb(palette.selected))
            .bg(rgb(palette.selected))
            .cursor_pointer()
            .focus(|style| style.border_color(rgb(palette.focus_ring)))
            .tooltip(tooltip(strings::import_apply_key(), palette))
            .child(motion::hover(hue.deep, metrics::RADIUS))
            .child(icon_image(Icon::Check, palette.selected_text))
            .on_click(cx.listener(|this, _, window, cx| this.apply_import(window, cx)));
        div()
            .flex()
            .flex_col()
            .child(main)
            .child(div().flex_none().h(px(1.0)).bg(rgb(palette.border)))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(metrics::SPACE_M))
                    .h(px(60.0))
                    .px(px(metrics::SPACE_L))
                    .child(
                        muted(strings::import_opens_apart(), palette)
                            .flex_1()
                            .min_w_0(),
                    )
                    .child(open),
            )
    }

    /// The page chosen, with what changes marked on it.
    fn import_stage(&self, review: &Review, palette: &Palette) -> Div {
        let ground = paper(review, review.page);
        let layer = |picture: &Picture, opacity: f32| {
            let image = picture.image.clone();
            div().absolute().inset(px(STAGE.1)).opacity(opacity).child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window: &mut Window, _: &mut App| {
                        paint_picture(&image, bounds, window);
                    },
                )
                .size_full(),
            )
        };
        let large = (review.large.as_ref()).filter(|large| large.page == review.page);
        let small =
            (review.pages[review.page].small.as_ref()).and_then(|(_, picture)| picture.as_ref());
        let mut layers = Vec::new();
        let picture = match large {
            Some(large) => {
                let shown = appeared(large.since, motion::LETTERS);
                // The letters change over the ones before.
                let before = (review.before.as_ref()).filter(|before| before.page == large.page);
                let under = match before {
                    Some(before) => before.picture.as_ref(),
                    None => small,
                };
                if shown < 1.0 {
                    layers.extend(under.map(|picture| layer(picture, 1.0)));
                }
                layers.extend(large.picture.as_ref().map(|picture| layer(picture, shown)));
                large.picture.as_ref()
            }
            // The miniature will do until it is drawn.
            None => {
                layers.extend(small.map(|picture| layer(picture, 1.0)));
                small
            }
        };
        let marks = review
            .marked
            .zip(picture)
            .and_then(|((group, since), picture)| {
                let places = review.groups[group].places.get(&review.page)?;
                let places: Vec<Rect> = places.iter().take(MARKED).copied().collect();
                let (area, image) = (picture.area, picture.image.clone());
                Some(
                    canvas(
                        |_, _, _| (),
                        move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
                            let shown = fitted(&image, bounds);
                            for place in &places {
                                paint_mark(place, area, shown, window);
                            }
                        },
                    )
                    .absolute()
                    .inset(px(STAGE.1))
                    .opacity(appeared(since, motion::HOVER_IN)),
                )
            });
        let empty = large.is_some_and(|large| large.picture.is_none());
        div()
            .relative()
            .flex_none()
            .h(px(STAGE.0))
            .overflow_hidden()
            .rounded(px(metrics::RADIUS_L))
            .border_1()
            .border_color(rgb(palette.border))
            .bg(ground)
            .children(layers)
            .children(marks)
            .when(empty, |this| {
                this.child(
                    muted(strings::import_empty_page(), palette)
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center(),
                )
            })
    }

    fn import_page(
        &self,
        review: &Review,
        index: usize,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let page = &review.pages[index];
        let chosen = review.page == index;
        let narrow = if review.pages.len() > 3 { PEEK } else { 0.0 };
        let picture = (page.small.as_ref()).and_then(|(_, picture)| picture.clone());
        let marked = (review.marked)
            .is_some_and(|(group, _)| review.groups[group].places.contains_key(&index));
        div()
            .id(("import-page", index))
            .tab_index(0)
            .relative()
            .flex_none()
            .w(px(MINI.0 - narrow))
            .h(px(MINI.1))
            .rounded(px(metrics::SPACE_S))
            .border_2()
            .border_color(if chosen {
                rgb(palette.accent).into()
            } else {
                transparent_black()
            })
            .when(chosen, |this| this.bg(rgb(palette.selected_soft)))
            .when(!chosen, |this| {
                this.child(motion::hover(palette.hover, metrics::RADIUS))
            })
            .cursor_pointer()
            .focus(|style| style.border_color(rgb(palette.focus_ring)))
            .tooltip(tooltip(page.name.clone(), palette))
            .child(
                div()
                    .absolute()
                    .left(px(4.0))
                    .top(px(4.0))
                    .w(px(PAPER.0 - narrow))
                    .h(px(PAPER.1))
                    .flex()
                    .justify_center()
                    .overflow_hidden()
                    .rounded(px(metrics::RADIUS))
                    .bg(paper(review, index))
                    .children(picture.map(|picture| {
                        canvas(
                            |_, _, _| (),
                            move |bounds, (), window: &mut Window, _: &mut App| {
                                paint_picture(&picture.image, bounds, window);
                            },
                        )
                        .flex_none()
                        .w(px(PAPER.0))
                        .h_full()
                    })),
            )
            .when(marked, |this| {
                this.child(
                    div()
                        .absolute()
                        .right(px(10.0))
                        .top(px(10.0))
                        .size(px(9.0))
                        .rounded_full()
                        .bg(rgb(MARK)),
                )
            })
            .child(
                div()
                    .absolute()
                    .left(px(metrics::SPACE_S))
                    .right(px(metrics::SPACE_S))
                    .bottom(px(6.0))
                    .truncate()
                    .text_size(px(metrics::TEXT_S))
                    .when(chosen, |this| {
                        this.font_weight(designer_ui::FontWeight::SEMIBOLD)
                    })
                    .when(!chosen, |this| this.text_color(rgb(palette.text_muted)))
                    .child(page.name.clone()),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                // Enter opens the file, not the page again.
                window.focus(&this.dialog_focus);
                this.choose_import_page(index, cx);
            }))
    }

    /// What there is in the file, its fonts and what changes.
    fn import_column(
        &self,
        review: &Review,
        compact: bool,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let counts = strings::import_count_names(
            review.pages.len(),
            review.layers,
            review.document.assets.len(),
        );
        let counts = counts.map(|(count, name)| {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .child(
                    div()
                        .text_size(px(24.0))
                        .font_weight(designer_ui::FontWeight::BOLD)
                        .child(count.to_string()),
                )
                .child(muted(name, palette).text_size(px(metrics::TEXT_S)))
        });
        let title = |label: &'static str| {
            div()
                .flex_1()
                .font_weight(designer_ui::FontWeight::SEMIBOLD)
                .child(label)
        };
        let search = self
            .font_search(review.fonts)
            .filter(|search| !search.listed || !search.rows.is_empty());
        let fonts = search.map(|search| self.import_fonts(search, palette, cx));
        // Over everything, because it is longer than its place.
        let menu = search
            .and_then(|search| self.font_menu_view(search, palette, cx))
            .map(|(row, menu)| {
                let scrolled = f32::from(self.importing.fonts_scroll.offset().y);
                let top = COUNTS + metrics::SPACE_M + FONTS_HEAD + FONT_ROW * (row + 1) as f32;
                menu.absolute()
                    .right(px(metrics::SPACE_M))
                    .top(px((top + scrolled).min(MENU_TOP)))
            });
        let clean = review.groups.is_empty() && review.omitted == 0;
        let changes = if clean {
            div()
                .flex()
                .items_center()
                .gap(px(metrics::SPACE_M))
                .px(px(metrics::SPACE_M))
                .child(icon_image(Icon::Check, self.good()))
                .child(strings::import_nothing_lost())
                .into_any_element()
        } else {
            div()
                .id("import-losses")
                .flex()
                .flex_col()
                .gap(px(metrics::SPACE_XS))
                .when(!compact, |this| this.flex_1().min_h_0().overflow_y_scroll())
                .children((0..review.groups.len()).map(|index| {
                    self.import_group(&review.groups[index], index, review, palette, cx)
                }))
                .when(review.omitted > 0, |this| {
                    this.child(
                        muted(strings::import_omitted(review.omitted), palette)
                            .p(px(metrics::SPACE_M))
                            .text_size(px(metrics::TEXT_S)),
                    )
                })
                .into_any_element()
        };
        div()
            .relative()
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(metrics::SPACE_M))
            .when(!compact, |this| this.w(px(COLUMN)).h_full())
            .child(
                div()
                    .flex()
                    .flex_none()
                    .h(px(COUNTS))
                    .px(px(metrics::SPACE_M))
                    .children(counts),
            )
            .children(fonts)
            .when(!clean, |this| {
                this.child(
                    title(strings::import_changes())
                        .flex_none()
                        .px(px(metrics::SPACE_M)),
                )
            })
            .child(changes)
            .children(menu)
    }

    /// The fonts, each with its letters once it is there.
    fn import_fonts(
        &self,
        search: &font_search::FontSearch,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let (ready, all) = (search.ready(), search.rows.len());
        let part = ready as f32 / all.max(1) as f32;
        let list = FONT_ROW * (all as f32).min(FONTS);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .child(
                div()
                    .flex_none()
                    .h(px(FONTS_HEAD))
                    .px(px(metrics::SPACE_M))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .h(px(24.0))
                            .child(
                                div()
                                    .font_weight(designer_ui::FontWeight::SEMIBOLD)
                                    .child(strings::import_fonts()),
                            )
                            .when(search.listed, |this| {
                                this.child(
                                    muted(strings::fonts_ready(ready, all), palette)
                                        .text_size(px(metrics::TEXT_S)),
                                )
                            }),
                    )
                    .child(
                        div()
                            .relative()
                            .h(px(3.0))
                            .rounded_full()
                            .bg(rgb(palette.well))
                            .child(
                                div()
                                    .h_full()
                                    .rounded_full()
                                    .bg(rgb(palette.accent))
                                    .w(designer_ui::relative(part)),
                            ),
                    ),
            )
            .child(
                div()
                    .id("import-fonts")
                    .flex()
                    .flex_col()
                    .h(px(list))
                    .px(px(metrics::SPACE_M))
                    .overflow_y_scroll()
                    .track_scroll(&self.importing.fonts_scroll)
                    .children((0..all).map(|index| self.font_row(search, index, palette, cx))),
            )
    }

    fn import_group(
        &self,
        group: &Group,
        index: usize,
        review: &Review,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let marked = review.marked.is_some_and(|(marked, _)| marked == index);
        let (name, outcome) = strings::import_loss(group.kind);
        let count = if self.dark { 0xffb02e } else { 0x9a5b00 };
        control(("import-loss", index), palette, false)
            .h(px(38.0))
            .px(px(metrics::SPACE_M))
            .gap(px(metrics::SPACE_M))
            .when(marked, |this| this.bg(rgb(palette.hover)))
            .tooltip(tooltip(group.detail.clone(), palette))
            .child(
                div()
                    .flex_none()
                    .min_w(px(20.0))
                    .text_size(px(16.0))
                    .font_weight(designer_ui::FontWeight::BOLD)
                    .text_color(rgb(count))
                    .child(group.count.to_string()),
            )
            .child(
                div()
                    .flex_none()
                    .font_weight(designer_ui::FontWeight::SEMIBOLD)
                    .child(name),
            )
            .child(muted(outcome, palette).flex_1().min_w_0().truncate())
            .when(!group.places.is_empty(), |this| {
                let color = if marked {
                    palette.accent
                } else {
                    palette.text_muted
                };
                this.child(icon_image(Icon::Eye, color))
            })
            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.mark_import(Some(index), cx);
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                window.focus(&this.dialog_focus);
                this.follow_import(index, cx);
            }))
    }
}

/// The color behind a page.
fn paper(review: &Review, page: usize) -> designer_ui::Rgba {
    let Color { r, g, b, .. } = review.document.pages[page].background;
    rgb(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b))
}

/// Mark a layer of a page that is shown in some place.
fn paint_mark(layer: &Rect, area: Rect, shown: Bounds<Pixels>, window: &mut Window) {
    const AROUND: f32 = 4.0;
    let scale = f32::from(shown.size.width) / area.width as f32;
    let corner = point(
        shown.left() + px((layer.x - area.x) as f32 * scale - AROUND),
        shown.top() + px((layer.y - area.y) as f32 * scale - AROUND),
    );
    let side = |length: f64| px(length as f32 * scale + 2.0 * AROUND);
    window.paint_quad(designer_ui::quad(
        Bounds::new(corner, size(side(layer.width), side(layer.height))),
        Corners::all(px(metrics::RADIUS)),
        transparent_black(),
        px(2.5),
        rgb(MARK),
        designer_ui::BorderStyle::Solid,
    ));
}

/// Free the memory of some pictures.
fn drop_pictures(pictures: Vec<Picture>, cx: &mut Context<Shell>) {
    if !pictures.is_empty() {
        // Later, because the window being updated cannot be reached now.
        cx.defer(move |cx| {
            for picture in pictures {
                cx.drop_image(picture.image, None);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_figma_files_can_be_dropped() {
        let files = ["a.png", "Shop.FIG", "b.json"].map(PathBuf::from);
        assert_eq!(importable(&files[1..2]), Some(&files[1]));
        assert_eq!(importable(&files[2..]), Some(&files[2]));
        assert_eq!(importable(&files[..1]), None);
        // Several at once would leave out all but one.
        assert_eq!(importable(&files[1..]), None);
    }

    #[test]
    fn losses_are_grouped_and_know_where_their_layers_are() {
        let turned = |id: &str, x: f64| {
            serde_json::json!({
                "id": id, "type": "RECTANGLE", "name": id, "relativeTransform": [[1, 0.5, 0], [0, 1, 0]],
                "absoluteBoundingBox": {"x": x, "y": 0, "width": 10, "height": 10},
            })
        };
        let mut card = turned("1:1", 100.0);
        card["type"] = "FRAME".into();
        card["children"] = serde_json::json!([turned("1:2", 110.0)]);
        card["interactions"] = serde_json::json!([{}]);
        let page = |id: &str, nodes: Vec<serde_json::Value>| serde_json::json!({"id": id, "type": "CANVAS", "name": id, "children": nodes});
        let file = serde_json::json!({"document": {"children": [
            page("0:1", vec![card]), page("0:2", vec![turned("1:3", 5.0)]),
        ]}});
        let result = import::import_figma_json(file.to_string().as_bytes()).expect("import");
        let groups = groups(&result);
        assert_eq!(
            groups
                .iter()
                .map(|group| (group.kind, group.count))
                .collect::<Vec<_>>(),
            [(Loss::Rotation, 3), (Loss::Prototype, 1)]
        );
        // In the coordinates of the page, not in those of the frame.
        let mut across: Vec<f64> = groups[0].places[&0].iter().map(|place| place.x).collect();
        across.sort_by(f64::total_cmp);
        assert_eq!(across, [100.0, 110.0]);
        assert_eq!(groups[0].places[&1].len(), 1);
    }
}
