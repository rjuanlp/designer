//! The header: the document on the left, the modes on the right.

use super::*;
use crate::motion;

/// Size of the mode switcher and place of each mode in it: left and width.
pub(super) const SWITCH: (f32, f32) = (284.0, 32.0);
const MODES: [(f32, f32); 3] = [(2.0, 88.0), (92.0, 86.0), (180.0, 102.0)];
/// Where the file menu opens, and its width.
const MENU: (f32, f32, f32) = (52.0, 44.0, 248.0);

/// A change of colors in progress.
#[derive(Clone, Copy)]
pub(super) struct Recolor {
    from: Palette,
    since: Instant,
    /// Whether the new color sweeps the header, as a new theme does.
    sweep: bool,
}

impl Recolor {
    fn length(self) -> Duration {
        motion::duration(if self.sweep {
            motion::THEME
        } else {
            motion::MODE
        })
    }

    fn progress(self) -> f32 {
        (self.since.elapsed().as_secs_f32() / self.length().as_secs_f32()).min(1.0)
    }
}

/// The mode the switcher slides from.
#[derive(Clone, Copy)]
pub(super) struct ModeSlide {
    pub from: Screen,
    pub since: Instant,
}

impl ModeSlide {
    fn total() -> Duration {
        motion::MODE + motion::LAG[1]
    }

    /// Left and width of the thumb that starts `lag` later than the first.
    fn thumb(self, to: Screen, lag: Duration) -> (f32, f32) {
        let elapsed = self.since.elapsed().as_secs_f32() / Self::total().as_secs_f32();
        let at = motion::sweep(motion::part(elapsed, Self::total(), lag, motion::MODE));
        let (from, to) = (MODES[self.from.index()], MODES[to.index()]);
        (from.0 + (to.0 - from.0) * at, from.1 + (to.1 - from.1) * at)
    }

    fn running(self) -> bool {
        motion::enabled() && self.since.elapsed() < Self::total()
    }
}

impl Shell {
    /// The colors of the current theme, mode and brightness.
    fn target_palette(&self) -> Palette {
        Palette::new(self.accent, self.screen, self.dark)
    }

    /// The colors to draw with, on their way to the target ones.
    pub(super) fn palette(&self) -> Palette {
        let target = self.target_palette();
        match self.recolor {
            Some(change) => change.from.mix(target, change.progress()),
            None => target,
        }
    }

    /// Start moving from the colors shown now. Call before changing what
    /// decides them.
    pub(super) fn recolor(&mut self, sweep: bool) {
        self.recolor = Some(Recolor {
            from: self.palette(),
            since: Instant::now(),
            sweep,
        });
    }

    /// Drop finished color and mode changes; whether any still runs.
    pub(super) fn header_moving(&mut self) -> bool {
        self.recolor = self.recolor.filter(|change| change.progress() < 1.0);
        self.mode_slide = self.mode_slide.filter(|slide| slide.running());
        self.recolor.is_some() || self.mode_slide.is_some()
    }

    pub(super) fn header(
        &self,
        mode: LayoutMode,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let band = palette.on_band();
        // A new theme sweeps in whole; a new mode blends.
        let ground = match self.recolor {
            Some(change) if change.sweep => self.target_palette().band,
            _ => palette.band,
        };
        let header = div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(metrics::SPACE_XS))
            .h(px(metrics::HEADER_HEIGHT))
            .px(px(metrics::SPACE_S))
            .bg(rgb(ground))
            .text_color(rgb(band.text))
            .children(self.recolor.filter(|change| change.sweep).map(|change| {
                // The old color stays at the right until the new one arrives.
                let width = self.free_area(window).2;
                let from = width * motion::sweep(change.progress());
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(from))
                    .w(px((width - from).max(0.0)))
                    .bg(rgb(change.from.band))
            }));
        let (interface, settings) = self.window_buttons(&band, cx);
        if self.home {
            return header
                .child(
                    div()
                        .px(px(metrics::SPACE_XS))
                        .child(splash::logo(self.accent, metrics::LOGO)),
                )
                .child(
                    div()
                        .flex_1()
                        .font_weight(designer_ui::FontWeight::SEMIBOLD)
                        .child(strings::APP_NAME),
                )
                .child(settings);
        }
        let wide = mode == LayoutMode::Wide;
        header
            .child(self.documents_button(&band, palette, cx))
            .child(self.file_button(&band, palette, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .flex()
                    .justify_center()
                    .text_size(px(metrics::TEXT_S))
                    // The narrow layout keeps its own row for messages.
                    .children(self.notice_view(&band, cx).filter(|_| wide)),
            )
            .children(self.history_buttons(&band, cx))
            .child(interface)
            .child(settings)
            .when(wide, |this| {
                this.child(div().flex_none().w(px(metrics::SPACE_XS)))
                    .child(self.mode_switch(&band, cx))
            })
    }

    /// Undo and redo.
    pub(super) fn history_buttons(
        &self,
        band: &Palette,
        cx: &mut Context<Self>,
    ) -> [AnyElement; 2] {
        [
            command(
                "undo",
                Icon::Undo,
                strings::undo(),
                self.session.can_undo(),
                band,
                cx.listener(|this, _, window, cx| this.undo(&Undo, window, cx)),
            )
            .into_any_element(),
            command(
                "redo",
                Icon::Redo,
                strings::redo(),
                self.session.can_redo(),
                band,
                cx.listener(|this, _, window, cx| this.redo(&Redo, window, cx)),
            )
            .into_any_element(),
        ]
    }

    /// The choice of interface and the settings.
    pub(super) fn window_buttons(
        &self,
        band: &Palette,
        cx: &mut Context<Self>,
    ) -> (Stateful<Div>, Stateful<Div>) {
        let settings = icon_button(
            "open-settings",
            Icon::Settings,
            Dialog::Settings.title(),
            band,
            false,
        )
        .on_click(cx.listener(|this, _, window, cx| {
            this.show_dialog(Dialog::Settings, window, cx);
        }));
        let interface = icon_button(
            "interface",
            Icon::Interface,
            strings::interface_title(),
            band,
            self.interface_menu,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.interface_menu = true;
            cx.notify();
        }));
        (interface, settings)
    }

    /// The logo, which opens the documents.
    pub(super) fn documents_button(
        &self,
        band: &Palette,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        control("open-documents", band, false)
            .h(px(metrics::TOOL))
            .px(px(metrics::SPACE_XS))
            .gap(px(2.0))
            .child(splash::logo(self.accent, metrics::LOGO))
            .child(icon_image(Icon::ChevronDown, band.text).size(px(metrics::ICON_SMALL)))
            // Nor should it show over the window it opens.
            .when(self.dialog.is_none(), |this| {
                this.tooltip(tooltip(strings::open_documents(), palette))
            })
            .on_click(cx.listener(|this, _, window, cx| {
                this.show_dialog(Dialog::Documents, window, cx);
            }))
    }

    /// The name of the document, which opens its menu.
    pub(super) fn file_button(
        &self,
        band: &Palette,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        control("file-menu", band, false)
            .min_w_0()
            .flex_shrink()
            .max_w(px(260.0))
            .gap(px(metrics::SPACE_XS))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.0))
                    .font_weight(designer_ui::FontWeight::SEMIBOLD)
                    .child(self.title()),
            )
            .child(icon_image(Icon::ChevronDown, band.text).size(px(metrics::ICON_SMALL)))
            // It would cover the open menu.
            .when(!self.file_menu, |this| {
                this.tooltip(tooltip(strings::file_menu(), palette))
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.file_menu = !this.file_menu;
                cx.notify();
            }))
    }

    /// Diseñar, Animar, Prototipar. The thumb slides to the chosen mode and
    /// its trail follows in the logo's colors.
    pub(super) fn mode_switch(&self, band: &Palette, cx: &mut Context<Self>) -> Div {
        let colors = crate::brand::logo_colors(self.accent);
        let slide = self.mode_slide;
        let thumb = |(left, width): (f32, f32), color: u32| {
            div()
                .absolute()
                .top(px(2.0))
                .left(px(left))
                .w(px(width))
                .h(px(metrics::ROW_HEIGHT))
                .rounded(px(5.0))
                .bg(rgb(color))
        };
        let rest = MODES[self.screen.index()];
        self.tab_list((0..Screen::ALL.len()).map(FocusItem::Section).collect(), cx)
            .relative()
            .flex_none()
            .w(px(SWITCH.0))
            .h(px(SWITCH.1))
            .rounded(px(7.0))
            .bg(rgb(band.band_deep))
            .children(
                slide.map(|slide| thumb(slide.thumb(self.screen, motion::LAG[1]), colors.outer)),
            )
            .children(
                slide.map(|slide| thumb(slide.thumb(self.screen, motion::LAG[0]), colors.middle)),
            )
            .child(thumb(
                slide.map_or(rest, |slide| slide.thumb(self.screen, Duration::ZERO)),
                band.tab,
            ))
            .children(Screen::ALL.into_iter().enumerate().map(|(index, screen)| {
                let active = self.screen == screen;
                let (left, width) = MODES[index];
                div()
                    .id(("screen", index))
                    .track_focus(&self.item_handle(FocusItem::Section(index), cx))
                    .absolute()
                    .top(px(2.0))
                    .left(px(left))
                    .w(px(width))
                    .h(px(metrics::ROW_HEIGHT))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(5.0))
                    .border_1()
                    .border_color(transparent_black())
                    .cursor_pointer()
                    .when(!active, |this| {
                        this.child(motion::hover(
                            theme::mix(band.band, band.band_text, 0.12),
                            5.0,
                        ))
                    })
                    .focus(|style| {
                        style.border_color(rgb(if active {
                            band.tab_text
                        } else {
                            band.focus_ring
                        }))
                    })
                    .text_color(rgb(if active {
                        band.tab_text
                    } else {
                        band.band_text
                    }))
                    .when(active, |this| {
                        this.font_weight(designer_ui::FontWeight::SEMIBOLD)
                    })
                    .child(screen.label())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_screen(screen, cx);
                    }))
            }))
    }

    /// Guardar and Guardar como, under the document's name.
    pub(super) fn file_menu_view(
        &self,
        mode: LayoutMode,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.file_menu {
            return None;
        }
        let location = match self.session.path() {
            Some(path) => path.display().to_string(),
            None => strings::not_saved_yet().to_owned(),
        };
        let unsaved = self.session.is_dirty() || self.session.path().is_none();
        let item = |id: &'static str, icon: Icon, label: &'static str, keys: &'static str| {
            control(id, palette, false)
                .gap(px(metrics::SPACE_S))
                .child(icon_image(icon, palette.text))
                .child(div().flex_1().child(label))
                .child(muted(keys, palette).text_size(px(metrics::TEXT_S)))
        };
        let (left, top) = self.bar_room();
        // Its card is a little further in.
        let (left, top) = if self.is_clear(mode) {
            (left + metrics::SPACE_XS, top + metrics::FLOAT_MARGIN)
        } else {
            (left, top)
        };
        let menu = div()
            .absolute()
            .left(px(left + MENU.0))
            .top(px(top + MENU.1))
            .w(px(MENU.2))
            .occlude()
            .flex()
            .flex_col()
            .p(px(metrics::SPACE_XS))
            .rounded(px(metrics::RADIUS_L))
            .border_1()
            .border_color(rgb(palette.border))
            .bg(rgb(palette.raised))
            .shadow(vec![raised_shadow(palette, 1.5)])
            .child(if unsaved {
                item("save", Icon::Save, strings::save(), "Ctrl+S")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.file_menu = false;
                        this.save(&Save, window, cx);
                    }))
                    .into_any_element()
            } else {
                div()
                    .opacity(0.45)
                    .child(item("save", Icon::Save, strings::save(), "Ctrl+S").tab_stop(false))
                    .into_any_element()
            })
            .child(
                item(
                    "save-as",
                    Icon::SaveAs,
                    strings::save_as(),
                    strings::save_as_keys(),
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.file_menu = false;
                    this.save_as(window, cx);
                })),
            )
            .child(
                item(
                    "export",
                    Icon::Export,
                    strings::export(),
                    strings::export_keys(),
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.show_export(&Export, window, cx);
                })),
            )
            .child(
                muted(location, palette)
                    .px(px(metrics::SPACE_S))
                    .py(px(metrics::SPACE_XS))
                    .text_size(px(metrics::TEXT_S)),
            );
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.file_menu = false;
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .child(menu.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_fill_the_switcher_without_overlapping() {
        for pair in MODES.windows(2) {
            assert!(pair[0].0 + pair[0].1 <= pair[1].0 + 2.0);
        }
        let last = MODES[2];
        assert_eq!(last.0 + last.1 + 2.0, SWITCH.0);
    }

    #[test]
    fn the_trail_follows_the_thumb_and_stops_with_it() {
        let slide = ModeSlide {
            from: Screen::Design,
            since: Instant::now(),
        };
        assert!(slide.thumb(Screen::Preview, motion::LAG[1]).0 < MODES[2].0);
        let done = ModeSlide {
            since: Instant::now() - Duration::from_secs(1),
            ..slide
        };
        for lag in [Duration::ZERO, motion::LAG[0], motion::LAG[1]] {
            assert_eq!(done.thumb(Screen::Preview, lag), MODES[2]);
        }
        assert!(!done.running());
    }
}
