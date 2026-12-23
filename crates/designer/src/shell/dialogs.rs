//! Windows that float over the project: documents, import, export and settings.

use super::thumbnails::Recent;
use super::*;
use crate::{brand::Drawing, motion, strings::SettingsTab};
use designer_engine::preferences::ProjectBar;

/// Free space kept around a window.
const MARGIN: f32 = 16.0;
/// Size of a document's miniature.
const THUMBNAIL: (f32, f32) = (215.0, 128.0);
/// Height of a task card and of its drawing.
const CARD: (f32, f32) = (150.0, 104.0);

/// Wanted size of a window.
fn wanted_size(dialog: Dialog, tab: SettingsTab) -> (f32, f32) {
    match (dialog, tab) {
        (Dialog::Documents, _) => (980.0, 800.0),
        (Dialog::Import, _) => (640.0, 520.0),
        (Dialog::Export, _) => (980.0, 640.0),
        (Dialog::Settings, SettingsTab::Appearance) => (760.0, 704.0),
        (Dialog::Settings, _) => (760.0, 652.0),
    }
}

/// Place of a window centered under `top`: left, top, width and height.
fn frame(wanted: (f32, f32), window: (f32, f32), top: f32) -> (f32, f32, f32, f32) {
    let width = wanted.0.min(window.0 - 2.0 * MARGIN);
    let height = wanted.1.min(window.1 - top - 2.0 * MARGIN);
    (
        ((window.0 - width) / 2.0).round(),
        (top + (window.1 - top - height) / 2.0).round(),
        width,
        height,
    )
}

impl Shell {
    /// Float a window over the project.
    pub(super) fn show_dialog(
        &mut self,
        dialog: Dialog,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_text_edit(Some(window), cx);
        self.animation.pause();
        self.file_menu = false;
        self.drag = None;
        self.preview = None;
        if self.dialog != Some(dialog) {
            self.dialog = Some(dialog);
            self.dialog_since = Instant::now();
            self.dialog_leaving = None;
        }
        if dialog == Dialog::Documents {
            // Another window may have opened others.
            let data_dir = designer_engine::identity::data_dir();
            let stored = designer_engine::preferences::Preferences::load(&data_dir);
            if stored.problem.is_none() {
                self.recent_documents = stored.preferences.recent;
            }
            self.load_thumbnails(cx);
        }
        window.focus(&self.dialog_focus);
        self.redraw(cx);
    }

    /// Whether the window can be closed: without a project there is nothing
    /// behind the documents.
    pub(super) fn can_close_dialog(&self) -> bool {
        !(self.home && self.dialog == Some(Dialog::Documents))
    }

    /// Close the window and go back to what is behind it.
    pub(super) fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_close_dialog() {
            return;
        }
        if self.home {
            return self.show_dialog(Dialog::Documents, window, cx);
        }
        self.dismiss_dialog();
        window.focus(&self.focus);
        self.redraw(cx);
    }

    /// Take the window away, with its short exit.
    pub(super) fn dismiss_dialog(&mut self) {
        if let Some(dialog) = self.dialog.take() {
            self.dialog_leaving = Some((dialog, Instant::now()));
        }
    }

    /// Whether a window is coming in or going away.
    pub(super) fn dialog_moving(&mut self) -> bool {
        self.dialog_leaving = self
            .dialog_leaving
            .filter(|(_, since)| motion::enabled() && since.elapsed() < motion::CLOSE);
        let opening = self.dialog.is_some()
            && motion::enabled()
            && Instant::now() < self.dialog_since + motion::OPEN + motion::LAG[1];
        opening || self.dialog_leaving.is_some()
    }

    /// Start a document for a task, in the mode that task uses.
    pub(super) fn start_task(&mut self, mode: Screen, window: &mut Window, cx: &mut Context<Self>) {
        let mut session = Session::new(Document::empty(strings::untitled()));
        let page = session.document().pages[0].id;
        let frame = Operation::AddNode {
            page,
            parent: None,
            name: strings::first_frame().into(),
            kind: NodeKind::Frame {
                clips_content: true,
                corner_radius: 0.0,
            },
            bounds: Rect::new(0.0, 0.0, 1440.0, 900.0),
            fill: Some(FRAME_FILL),
        };
        let created = session.apply(&[frame]);
        self.show_document(session, window, cx);
        match created {
            Ok(nodes) => self.selection = nodes.first().copied(),
            Err(error) => self.status = Some(strings::change_failed(&error).into()),
        }
        // At once: the project was not seen in another mode.
        self.select_screen(mode, cx);
        self.recolor = None;
        self.mode_slide = None;
    }

    /// The window and the darkening behind it.
    pub(super) fn dialog_view(
        &self,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (dialog, leaving) = match (self.dialog, self.dialog_leaving) {
            (Some(dialog), _) => (dialog, None),
            (None, Some((dialog, since))) => (dialog, Some(since)),
            (None, None) => return None,
        };
        let viewport = window.viewport_size();
        // Without a project the header stays in reach.
        let bare = self.home && dialog == Dialog::Documents;
        let top = if bare { metrics::HEADER_HEIGHT } else { 0.0 };
        let (left, y, width, height) = frame(
            wanted_size(dialog, self.settings_tab),
            (f32::from(viewport.width), f32::from(viewport.height)),
            top,
        );
        // Every settings tab hangs from the same height, so that the tabs
        // stay under the pointer.
        let y = if dialog == Dialog::Settings {
            let tallest = wanted_size(dialog, SettingsTab::Appearance);
            let available = (f32::from(viewport.width), f32::from(viewport.height));
            frame(tallest, available, top).1
        } else {
            y
        };
        let total = motion::OPEN + motion::LAG[1];
        let elapsed = Instant::now().saturating_duration_since(self.dialog_since);
        let entered = |lag: Duration| {
            if leaving.is_some() || !motion::enabled() {
                return (1.0, 0.0);
            }
            let at = elapsed.as_secs_f32() / total.as_secs_f32();
            let part = motion::part(at, total, lag, motion::OPEN);
            (
                (part * 3.0).min(1.0),
                motion::OPEN_DISTANCE * (motion::brake(part) - 1.0),
            )
        };
        let fading = leaving.map_or(1.0, |since| {
            1.0 - (since.elapsed().as_secs_f32() / motion::CLOSE.as_secs_f32()).min(1.0)
        });
        let colors = crate::brand::logo_colors(self.accent);
        let trail = [
            (motion::LAG[1], colors.outer),
            (motion::LAG[0], colors.middle),
        ]
        .into_iter()
        .filter(|_| leaving.is_none() && elapsed < total && motion::enabled())
        .map(|(lag, color)| {
            let (opacity, shift) = entered(lag);
            div()
                .absolute()
                .left(px(left + shift))
                .top(px(y))
                .w(px(width))
                .h(px(height))
                .rounded(px(metrics::RADIUS_XL))
                .opacity(opacity)
                .bg(rgb(color))
        });
        let (opacity, shift) = entered(Duration::ZERO);
        let body = match dialog {
            Dialog::Documents => self.documents(palette, cx),
            Dialog::Import => self.import_window(palette, cx),
            Dialog::Settings => self.settings(palette, cx),
            Dialog::Export => self.export_window(palette, cx),
        };
        let panel = div()
            .id("dialog")
            .track_focus(&self.dialog_focus)
            .absolute()
            .left(px(left + shift))
            .top(px(y))
            .w(px(width))
            .h(px(height))
            .occlude()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(metrics::RADIUS_XL))
            .bg(rgb(palette.panel))
            .opacity(opacity * fading)
            .when(self.dark, |this| {
                this.border_1().border_color(rgb(palette.border))
            })
            .shadow(vec![raised_shadow(palette, 3.0)])
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(body);
        let layer = div().absolute().left_0().right_0().bottom_0().top(px(top));
        let place = div().absolute().inset_0();
        Some(
            place
                .child(
                    layer
                        .occlude()
                        .when(!bare, |this| {
                            this.child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .bg(gpui::rgba(palette.scrim))
                                    .opacity(opacity * fading),
                            )
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| {
                                cx.stop_propagation();
                                if this.dialog.is_some() {
                                    this.close_dialog(window, cx);
                                }
                            }),
                        ),
                )
                .children(trail)
                .child(panel)
                .into_any_element(),
        )
    }

    fn close_button(&self, palette: &Palette, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        self.can_close_dialog().then(|| {
            icon_button(
                "close-dialog",
                Icon::Close,
                strings::close_window(),
                palette,
                false,
            )
            .size(px(38.0))
            .on_click(cx.listener(|this, _, window, cx| this.close_dialog(window, cx)))
        })
    }

    fn documents(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        // Buttons with their own well, as the fields have.
        let well = |id, icon, label| {
            icon_button(id, icon, label, palette, false)
                .size(px(38.0))
                .rounded(px(8.0))
                .bg(rgb(palette.well))
        };
        let cards = Screen::ALL
            .into_iter()
            .enumerate()
            .map(|(index, mode)| {
                let hue = theme::hue(self.accent, mode);
                let art = [Drawing::Design, Drawing::Animate, Drawing::Prototype][index];
                div()
                    .id(("task", index))
                    .tab_index(0)
                    .relative()
                    .flex_1()
                    .min_w(px(220.0))
                    .h(px(CARD.0))
                    .overflow_hidden()
                    .rounded(px(metrics::SPACE_M))
                    .border_2()
                    .border_color(rgb(hue.band))
                    .bg(rgb(hue.band))
                    .cursor_pointer()
                    .focus(|style| style.border_color(rgb(palette.focus_ring)))
                    .child(motion::hover(hue.deep, metrics::RADIUS_L))
                    .child(
                        splash::drawing(art, self.accent)
                            .absolute()
                            .top_0()
                            .left_0()
                            .w_full()
                            .h(px(CARD.1))
                            .object_fit(gpui::ObjectFit::Contain),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(20.0))
                            .bottom(px(16.0))
                            .text_size(px(metrics::TEXT_L))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(rgb(0xffffff))
                            .child(mode.task()),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.begin(Pending::Task(mode), window, cx);
                    }))
            })
            .collect::<Vec<_>>();
        let current = self.session.path().map(Path::to_owned);
        let recent: Vec<(usize, PathBuf)> = self
            .recent_documents
            .iter()
            .cloned()
            .enumerate()
            .filter(|(_, path)| self.home || Some(path) != current.as_ref())
            .collect();
        let items = recent
            .iter()
            .map(|(index, _)| FocusItem::Recent(*index))
            .collect();
        let entry = |id: ElementId, name: String, note: String, picture: AnyElement, open: bool| {
            div()
                .id(id)
                .tab_index(0)
                .flex()
                .flex_col()
                .flex_none()
                .w(px(THUMBNAIL.0 + 8.0))
                .cursor_pointer()
                .child(
                    div()
                        .p(px(2.0))
                        .border_2()
                        .rounded(px(metrics::RADIUS))
                        .border_color(if open {
                            rgb(palette.accent).into()
                        } else {
                            transparent_black()
                        })
                        .child(
                            div()
                                .relative()
                                .w(px(THUMBNAIL.0))
                                .h(px(THUMBNAIL.1))
                                .overflow_hidden()
                                .bg(rgb(palette.well))
                                .child(picture),
                        ),
                )
                .child(
                    div()
                        .px(px(metrics::SPACE_XS))
                        .pt(px(metrics::SPACE_XS))
                        .truncate()
                        .text_size(px(14.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(name),
                )
                .child(
                    muted(note, palette)
                        .px(px(metrics::SPACE_XS))
                        .truncate()
                        .text_size(px(metrics::TEXT_S)),
                )
                .rounded(px(metrics::RADIUS))
                .focus(|style| style.bg(rgb(palette.selected_soft)))
        };
        let notice = |text: &'static str| {
            muted(text, palette)
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(metrics::TEXT_S))
                .into_any_element()
        };
        let open_now = self.current_thumbnail.clone().map(|thumbnail| {
            entry(
                "current-document".into(),
                self.title(),
                if self.session.is_dirty() {
                    strings::current_behind_unsaved()
                } else {
                    strings::current_behind()
                }
                .to_owned(),
                thumbnails::view(thumbnail).into_any_element(),
                true,
            )
            .on_click(cx.listener(|this, _, window, cx| this.close_dialog(window, cx)))
        });
        let others = recent
            .iter()
            .map(|(index, path)| {
                let index = *index;
                let name = path
                    .file_stem()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());
                let open = !self.home && self.project_at(path).is_some();
                let (note, picture) = match self.thumbnails.get(path) {
                    Some(Recent::Ready(thumbnail, time)) => (
                        time.and_then(|time| time.elapsed().ok())
                            .map(strings::ago)
                            .unwrap_or_default(),
                        thumbnails::view(thumbnail.clone()).into_any_element(),
                    ),
                    Some(Recent::Missing) => (String::new(), notice(strings::file_missing())),
                    Some(Recent::Unreadable) => (String::new(), notice(strings::file_unreadable())),
                    Some(Recent::Loading) | None => (String::new(), div().into_any_element()),
                };
                let note = if open {
                    strings::already_open().to_owned()
                } else {
                    note
                };
                entry(
                    ("recent-document", index).into(),
                    name,
                    note,
                    picture,
                    false,
                )
                .track_focus(&self.item_handle(FocusItem::Recent(index), cx))
                .tooltip(tooltip(path.display().to_string(), palette))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.begin(Pending::Recent(index), window, cx);
                }))
            })
            .collect::<Vec<_>>();
        let hint = if self.home {
            strings::start_hint().to_owned()
        } else {
            strings::back_to(&self.document_name())
        };
        let nothing = self.current_thumbnail.is_none() && recent.is_empty();
        div()
            .flex()
            .flex_col()
            .size_full()
            .px(px(32.0))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(metrics::SPACE_S))
                    .pt(px(28.0))
                    .pb(px(20.0))
                    .pl(px(metrics::SPACE_XS))
                    .child(splash::logo(self.accent, 44.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .pl(px(metrics::SPACE_S))
                            .text_size(px(metrics::TEXT_XL))
                            .font_weight(gpui::FontWeight::BOLD)
                            .child(Dialog::Documents.title()),
                    )
                    .child(
                        well("open-document", Icon::FolderOpen, strings::open_document()).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.begin(Pending::Open, window, cx)
                            }),
                        ),
                    )
                    .child(
                        well("open-import", Icon::Import, strings::open_import()).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.show_dialog(Dialog::Import, window, cx);
                            }),
                        ),
                    )
                    .child(
                        well("open-sample", Icon::Shapes, strings::open_sample()).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.begin(Pending::Sample, window, cx)
                            }),
                        ),
                    )
                    .children(self.close_button(palette, cx)),
            )
            .child(
                div()
                    .id("documents-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(metrics::SPACE_M))
                            .px(px(metrics::SPACE_XS))
                            .children(cards),
                    )
                    .child(self.workspaces_section(palette, cx))
                    .child(
                        div()
                            .px(px(metrics::SPACE_XS))
                            .pt(px(metrics::SPACE_L))
                            .pb(px(metrics::SPACE_S))
                            .text_size(px(16.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(strings::your_documents()),
                    )
                    .when(nothing, |this| {
                        this.child(
                            muted(strings::no_recent_documents(), palette)
                                .px(px(metrics::SPACE_XS)),
                        )
                    })
                    .child(
                        self.tab_list(items, cx)
                            .flex()
                            .flex_wrap()
                            .gap(px(5.0))
                            .children(open_now)
                            .children(others),
                    ),
            )
            .child(
                // An error, as a file that did not open, takes the hint's
                // place.
                div()
                    .flex_none()
                    .px(px(metrics::SPACE_XS))
                    .py(px(metrics::SPACE_M))
                    .truncate()
                    .map(|this| match self.status.clone() {
                        Some(status) => this.child(status),
                        None => this.text_color(rgb(palette.text_muted)).child(hint),
                    }),
            )
    }

    /// Title row of a small window.
    pub(super) fn dialog_heading(
        &self,
        dialog: Dialog,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .pl(px(28.0))
            .pr(px(metrics::SPACE_M))
            .pt(px(metrics::SPACE_M))
            .child(
                div()
                    .text_size(px(metrics::TEXT_L))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(dialog.title()),
            )
            .children(self.close_button(palette, cx))
    }

    fn import_window(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let report = self
            .import_preview
            .as_ref()
            .map(|result| &result.report)
            .or(self.import_report.as_ref());
        let summary = report.map_or_else(
            || strings::import_no_result().to_owned(),
            |report| strings::import_summary(report.imported_nodes, import_warning_count(report)),
        );
        let missing = (self.import_preview.as_ref())
            .zip(self.font_families.get())
            .map(|(import, installed)| font_view::missing_families(&import.document, installed))
            .filter(|missing| !missing.is_empty());
        let warnings: Vec<Div> = report
            .into_iter()
            .flat_map(|report| report.warnings.iter())
            .take(100)
            .map(|warning| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(metrics::SPACE_XS))
                    .child(warning.source_path.clone())
                    .child(muted(warning.detail.clone(), palette))
            })
            .collect();
        let heading = |label: &'static str| {
            div()
                .pt(px(metrics::SPACE_S))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(label)
        };
        let clean =
            report.is_some_and(|report| report.warnings.is_empty() && report.omitted_warnings == 0);
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(self.dialog_heading(Dialog::Import, palette, cx))
            .child(
                div()
                    .id("import-body")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .gap(px(metrics::SPACE_S))
                    .px(px(28.0))
                    .py(px(metrics::SPACE_S))
                    .child(muted(strings::import_description(), palette))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .gap(px(metrics::SPACE_S))
                            .child(
                                icon_button(
                                    "import-pick-file",
                                    Icon::FolderOpen,
                                    strings::import_pick_file(),
                                    palette,
                                    self.import_preview.is_none(),
                                )
                                .on_click(cx.listener(
                                    |this, _, window, cx| {
                                        this.open_import(window, cx);
                                    },
                                )),
                            )
                            .child(command(
                                "import-apply",
                                Icon::Check,
                                strings::import_apply(),
                                self.import_preview.is_some(),
                                palette,
                                cx.listener(|this, _, window, cx| {
                                    this.apply_import(window, cx);
                                }),
                            )),
                    )
                    .child(heading(strings::import_report()))
                    .child(div().child(summary))
                    .children(missing.map(|names| div().child(strings::fonts_missing(&names))))
                    .child(heading(strings::import_warnings()))
                    .children(warnings)
                    .children(
                        report
                            .map(import_warning_count)
                            .filter(|count| *count > 100)
                            .map(|count| muted(strings::import_more_warnings(count), palette)),
                    )
                    .when(clean, |this| {
                        this.child(muted(strings::import_no_warnings(), palette))
                    })
                    .children(
                        report
                            .map(|report| report.omitted_warnings)
                            .filter(|omitted| *omitted > 0)
                            .map(|omitted| {
                                muted(strings::import_omitted_warnings(omitted), palette)
                            }),
                    ),
            )
            .children(self.status.clone().map(|status| {
                div()
                    .flex_none()
                    .px(px(28.0))
                    .py(px(metrics::SPACE_M))
                    .child(status)
            }))
    }

    fn settings(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let tabs = SettingsTab::ALL
            .into_iter()
            .enumerate()
            .map(|(index, tab)| {
                let active = self.settings_tab == tab;
                div()
                    .flex()
                    .flex_col()
                    .child(
                        control(("settings-tab", index), palette, false)
                            .text_size(px(14.0))
                            .when(active, |this| this.font_weight(gpui::FontWeight::SEMIBOLD))
                            .when(!active, |this| this.text_color(rgb(palette.text_muted)))
                            .child(tab.label())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.settings_tab = tab;
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .h(px(3.0))
                            .mx(px(metrics::SPACE_S))
                            .rounded_full()
                            .when(active, |this| this.bg(rgb(palette.accent))),
                    )
            })
            .collect::<Vec<_>>();
        let body = match self.settings_tab {
            SettingsTab::Appearance => self.appearance(palette, cx),
            SettingsTab::Shortcuts => shortcuts(palette),
            SettingsTab::System => self.system(palette),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(self.dialog_heading(Dialog::Settings, palette, cx))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap(px(metrics::SPACE_S))
                    .px(px(20.0))
                    .pt(px(metrics::SPACE_XS))
                    .border_b_1()
                    .border_color(rgb(palette.border))
                    .children(tabs),
            )
            .child(
                div()
                    .id("settings-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(px(28.0))
                    .pt(px(16.0))
                    .child(body),
            )
    }

    fn appearance(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let brightness = [
            (strings::theme_light(), Icon::Sun, false),
            (strings::theme_dark(), Icon::Moon, true),
        ];
        let themes = Accent::ALL
            .into_iter()
            .enumerate()
            .map(|(index, accent)| {
                let chosen = self.accent == accent;
                let own = Palette::new(accent, self.screen, self.dark);
                div()
                    .id(("accent", index))
                    .tab_index(0)
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(metrics::SPACE_S))
                    .cursor_pointer()
                    .child(
                        div()
                            .p(px(3.0))
                            .rounded(px(metrics::SPACE_M))
                            .border_2()
                            .border_color(if chosen {
                                rgb(palette.accent).into()
                            } else {
                                transparent_black()
                            })
                            .child(
                                div()
                                    .relative()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .justify_between()
                                    .w(px(122.0))
                                    .h(px(116.0))
                                    .pt(px(14.0))
                                    .pb(px(10.0))
                                    .rounded(px(9.0))
                                    .overflow_hidden()
                                    .bg(rgb(if self.dark { own.raised } else { own.app }))
                                    .child(motion::hover(own.hover, 9.0))
                                    .child(splash::logo(accent, 54.0))
                                    .child(div().flex().gap(px(3.0)).children(
                                        Screen::ALL.into_iter().map(|mode| {
                                            div()
                                                .w(px(32.0))
                                                .h(px(22.0))
                                                .rounded(px(5.0))
                                                .bg(rgb(theme::hue(accent, mode).band))
                                        }),
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .when(chosen, |this| this.font_weight(gpui::FontWeight::SEMIBOLD))
                            .child(strings::accent_label(accent)),
                    )
                    .rounded(px(metrics::SPACE_M))
                    .focus(|style| style.bg(rgb(palette.selected_soft)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.set_accent(accent, cx);
                        this.save_preferences(window);
                    }))
            })
            .collect::<Vec<_>>();
        let title = |label: &'static str| {
            div()
                .text_size(px(14.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(label)
        };
        div()
            .flex()
            .flex_col()
            .gap(px(metrics::SPACE_M))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(title(strings::appearance_mode()))
                    .child(
                        div()
                            .flex()
                            .p(px(2.0))
                            .rounded(px(7.0))
                            .bg(rgb(palette.well))
                            .children(brightness.into_iter().enumerate().map(
                                |(index, (label, icon, dark))| {
                                    segment(("theme", index), palette, self.dark == dark)
                                        .w(px(102.0))
                                        .gap(px(metrics::SPACE_XS))
                                        .child(icon_image(icon, palette.text))
                                        .child(label)
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.set_theme(dark, cx);
                                            this.save_preferences(window);
                                        }))
                                },
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(title(strings::LANGUAGE))
                    .child(
                        div()
                            .flex()
                            .p(px(2.0))
                            .rounded(px(7.0))
                            .bg(rgb(palette.well))
                            .children(Language::ALL.into_iter().enumerate().map(
                                |(index, language)| {
                                    let chosen = designer_engine::language::current() == language;
                                    segment(("language", index), palette, chosen)
                                        .w(px(102.0))
                                        .child(strings::language_label(language))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.set_language(language, window, cx);
                                        }))
                                },
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(title(strings::open_projects()))
                            .child(
                                muted(strings::open_projects_hint(), palette)
                                    .text_size(px(metrics::TEXT_S)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .p(px(2.0))
                            .rounded(px(7.0))
                            .bg(rgb(palette.well))
                            .children(
                                [
                                    (strings::bar_side(), Icon::BarSide, ProjectBar::Side),
                                    (strings::bar_top(), Icon::BarTop, ProjectBar::Top),
                                ]
                                .into_iter()
                                .enumerate()
                                .map(
                                    |(index, (label, icon, bar))| {
                                        let chosen = self.projects.bar == bar;
                                        segment(("project-bar", index), palette, chosen)
                                            .w(px(102.0))
                                            .gap(px(metrics::SPACE_XS))
                                            .child(icon_image(icon, palette.text))
                                            .child(label)
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.set_project_bar(bar, window, cx);
                                            }))
                                    },
                                ),
                            ),
                    ),
            )
            .child(title(strings::theme()))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .gap(px(metrics::SPACE_XS))
                    .children(themes),
            )
            .child(
                div()
                    .mt(px(metrics::SPACE_S))
                    .pt(px(metrics::SPACE_M))
                    .border_t_1()
                    .border_color(rgb(palette.border))
                    .child(muted(strings::theme_hint(), palette)),
            )
    }

    fn system(&self, palette: &Palette) -> Div {
        let host = self.canvas.borrow();
        let adapter = match (host.adapter(), host.error()) {
            (Some(name), _) => div().child(name.to_owned()),
            (None, None) => muted(strings::canvas_preparing(), palette),
            (None, error) => div()
                .flex()
                .flex_col()
                .gap(px(metrics::SPACE_XS))
                .child(strings::graphics_unavailable())
                .children(error.map(|error| muted(error.to_owned(), palette))),
        };
        let heading = |label: &'static str| {
            div()
                .text_size(px(14.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(label)
        };
        let line = |label: &'static str, value: String| {
            div()
                .flex()
                .flex_col()
                .gap(px(metrics::SPACE_XS))
                .child(muted(label, palette))
                .child(
                    div()
                        .px(px(metrics::SPACE_M))
                        .py(px(metrics::SPACE_S))
                        .rounded(px(metrics::RADIUS))
                        .bg(rgb(palette.well))
                        .child(value),
                )
        };
        div()
            .flex()
            .flex_col()
            .gap(px(metrics::SPACE_M))
            .child(heading(strings::agents()))
            .child(line(
                strings::agent_connect(),
                strings::AGENT_CONNECT_COMMAND.to_owned(),
            ))
            .child(line(
                strings::agent_open(),
                strings::AGENT_OPEN_COMMAND.to_owned(),
            ))
            .child(line(
                strings::agent_pipe(),
                designer_engine::identity::session_pipe(),
            ))
            .child(
                heading(strings::graphics())
                    .mt(px(metrics::SPACE_S))
                    .pt(px(metrics::SPACE_M))
                    .border_t_1()
                    .border_color(rgb(palette.border)),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(metrics::SPACE_L))
                    .child(muted(strings::graphics_adapter(), palette))
                    .child(adapter),
            )
    }
}

fn shortcuts(palette: &Palette) -> Div {
    div().flex().flex_wrap().gap(px(metrics::SPACE_L)).children(
        strings::shortcut_groups().into_iter().map(|(title, list)| {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(280.0))
                .child(
                    div()
                        .pb(px(metrics::SPACE_S))
                        .text_size(px(14.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(title),
                )
                .children(list.iter().map(|(action, keys)| {
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .h(px(42.0))
                        .border_b_1()
                        .border_color(rgb(palette.border))
                        .child(*action)
                        .child(
                            div()
                                .px(px(metrics::SPACE_S))
                                .py(px(metrics::SPACE_XS))
                                .rounded(px(5.0))
                                .bg(rgb(palette.well))
                                .child(*keys),
                        )
                }))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_are_centered_and_never_leave_the_screen() {
        assert_eq!(
            frame((980.0, 620.0), (1440.0, 900.0), 0.0),
            (230.0, 140.0, 980.0, 620.0)
        );
        for dialog in Dialog::ALL {
            for tab in SettingsTab::ALL {
                let small = (metrics::MIN_WINDOW_WIDTH, metrics::MIN_WINDOW_HEIGHT);
                let top = metrics::HEADER_HEIGHT;
                let (x, y, width, height) = frame(wanted_size(dialog, tab), small, top);
                assert!(x >= 0.0 && x + width <= small.0);
                assert!(y >= top && y + height <= small.1);
                assert!(width > 300.0 && height > 300.0);
            }
        }
    }
}
