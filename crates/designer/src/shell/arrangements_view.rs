//! The arrangements of the panels: those that come with the application, the
//! ones each person keeps, and going back to the usual one.

use super::pieces::{HEAD, width};
use super::selection_view::MenuItem;
use super::*;
use crate::{motion, text_field::view::FieldView};
use designer_engine::{
    arrangement::{Arrangement, Group, Kept, MAX_KEPT, Mode, Side},
    preferences::{Interface, PanelKind},
};
use designer_ui::Entity;

/// Width of the card, and of each arrangement in it.
const CARD: f32 = 308.0;
const EACH: (f32, f32) = (136.0, 108.0);
const EDGE: f32 = 14.0;
/// Size of the small drawing, and the window it stands for.
const DRAWING: (f32, f32) = (128.0, 74.0);
const WINDOW: (f32, f32) = (1_130.0, 740.0);
/// From the right edge of the window to the card.
const FROM_RIGHT: f32 = 132.0;
/// Size of the notice, and how long it stays.
const NOTICE: (f32, f32) = (330.0, 46.0);
const STAY: Duration = Duration::from_secs(7);

/// What was there before another arrangement, to put it back.
pub(super) struct Before {
    interface: Interface,
    mode: Mode,
    panels: Arrangement,
    /// The interface that was being used.
    from: Interface,
    text: SharedString,
    since: Instant,
}

/// Those kept by the person, and what is being done with them.
#[derive(Default)]
pub(super) struct Shelf {
    pub kept: Vec<Kept>,
    pub before: Option<Before>,
    /// The one with its menu open, and where.
    pub menu: Option<(usize, Point<Pixels>)>,
    pub renaming: Option<(usize, Entity<FieldView>)>,
}

/// Those that come with the application, for a mode.
fn usual(mode: Mode) -> [(&'static str, Interface, Arrangement); 4] {
    let own = |interface| {
        let name = strings::interface(interface).0;
        (name, interface, Arrangement::usual(interface, mode))
    };
    [
        own(Interface::ByHand),
        (
            strings::arrangement_right(),
            Interface::ByHand,
            Arrangement::at_right(mode),
        ),
        own(Interface::Clear),
        own(Interface::Focus),
    ]
}

/// Where the panels of an arrangement are in its small drawing.
fn zones(own: &Arrangement) -> Vec<[f32; 4]> {
    const INSET: f32 = 4.0;
    const GAP: f32 = 3.0;
    let (sx, sy) = (DRAWING.0 / WINDOW.0, DRAWING.1 / WINDOW.1);
    let mut zones = Vec::new();
    for (side, _, area) in sides::lay(own, WINDOW).groups {
        let (mut x, mut y) = (area.x * sx, area.y * sy);
        let (mut right, mut bottom) = ((area.x + area.w) * sx, (area.y + area.h) * sy);
        // The edge of the window has more room than two that touch.
        let ends = |near: &mut f32, far: &mut f32, room: f32| {
            *near += if *near < 1.0 { INSET } else { GAP / 2.0 };
            *far -= if *far > room - 1.0 { INSET } else { GAP / 2.0 };
        };
        if side == Side::Bottom {
            ends(&mut x, &mut right, DRAWING.0);
        } else {
            (x, right) = if side == Side::Left {
                (INSET, right)
            } else {
                (x, DRAWING.0 - INSET)
            };
        }
        ends(&mut y, &mut bottom, DRAWING.1);
        zones.push([x, y, right - x, bottom - y]);
    }
    for stack in &own.floating {
        const FLOAT: f32 = 9.0;
        let kinds = stack.kinds();
        let usual = kinds.iter().map(|kind| width(*kind)).fold(0.0, f32::max);
        let w = (stack.width.unwrap_or(usual) * sx).min(DRAWING.0 - 2.0 * FLOAT);
        let height = |group: &Group| {
            let body = group.size.unwrap_or_else(|| {
                group.front().map_or(180.0, |front| {
                    if PanelKind::MAIN.contains(&front) {
                        sides::floating_height(front)
                    } else {
                        180.0
                    }
                })
            });
            (HEAD + if group.folded { 0.0 } else { body }) * sy
        };
        let x = FLOAT + stack.x.clamp(0.0, 1.0) * (DRAWING.0 - 2.0 * FLOAT - w);
        let mut y = (FLOAT + stack.y.max(0.0) * sy).min(DRAWING.1 - FLOAT - 6.0);
        for group in &stack.groups {
            let h = height(group).min(DRAWING.1 - INSET - y);
            if h > 1.0 {
                zones.push([x, y, w, h]);
            }
            y += h + 1.0;
        }
    }
    zones
}

fn drawing(own: &Arrangement, color: u32, palette: &Palette) -> Div {
    div()
        .relative()
        .flex_none()
        .overflow_hidden()
        .w(px(DRAWING.0))
        .h(px(DRAWING.1))
        .rounded(px(7.0))
        .bg(rgb(palette.well))
        .children(zones(own).into_iter().map(|[x, y, w, h]| {
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(w))
                .h(px(h))
                .rounded(px(2.0))
                .opacity(0.75)
                .bg(rgb(color))
        }))
}

impl Shell {
    /// Use an arrangement in this mode. What was there can be put back from
    /// a notice, unless it can be chosen again.
    fn use_arrangement(
        &mut self,
        interface: Interface,
        panels: Arrangement,
        text: SharedString,
        always_tell: bool,
        cx: &mut Context<Self>,
    ) {
        self.leave_kept_name(cx);
        let mode = self.screen.mode();
        let from = self.interface;
        let old = std::mem::replace(self.pieces.all.of_mut(interface, mode), panels);
        let changed = !old.same(self.pieces.all.of(interface, mode));
        let known = (usual(mode).iter())
            .any(|(_, own, panels)| *own == interface && panels.same(&old))
            || (self.shelf.kept.iter())
                .any(|kept| kept.interface == interface && kept.panels_for(mode).same(&old));
        self.shelf.before = None;
        if changed && (always_tell || !known) {
            self.tell_arrangement(
                Before {
                    interface,
                    mode,
                    panels: old,
                    from,
                    text,
                    since: Instant::now(),
                },
                cx,
            );
        }
        self.pieces.unsaved = true;
        self.go_to_interface(interface, cx);
    }

    fn go_to_interface(&mut self, interface: Interface, cx: &mut Context<Self>) {
        let same = self.interface == interface;
        self.choose_interface(interface, cx);
        if same && interface == Interface::ByHand {
            self.canvas.borrow_mut().glide();
        }
    }

    fn tell_arrangement(&mut self, before: Before, cx: &mut Context<Self>) {
        let since = before.since;
        self.shelf.before = Some(before);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(STAY).await;
            this.update(cx, |this, cx| {
                // Another may have come after it.
                if (this.shelf.before.as_ref()).is_some_and(|before| before.since == since) {
                    this.shelf.before = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Put back what was there before the last arrangement.
    fn undo_arrangement(&mut self, cx: &mut Context<Self>) {
        if let Some(before) = self.shelf.before.take() {
            *self.pieces.all.of_mut(before.interface, before.mode) = before.panels;
            self.pieces.unsaved = true;
            self.go_to_interface(before.from, cx);
        }
        cx.notify();
    }

    /// The panels of this interface and mode, as they come.
    fn usual_arrangement(&mut self, cx: &mut Context<Self>) {
        let panels = Arrangement::usual(self.interface, self.screen.mode());
        let text = strings::arrangement_usual_back().into();
        self.use_arrangement(self.interface, panels, text, true, cx);
    }

    /// Change what is kept, in the file too.
    fn change_kept(&mut self, change: impl FnOnce(&mut Vec<Kept>), cx: &mut Context<Self>) {
        self.change_preferences(
            |preferences| change(&mut preferences.kept_arrangements.0),
            cx,
        );
    }

    fn keep_arrangement(&mut self, cx: &mut Context<Self>) {
        let (interface, mode) = (self.interface, self.screen.mode());
        let panels = self.panels().clone();
        self.change_kept(
            |kept| {
                let name = Kept::next_name(kept, strings::my_arrangement());
                if kept.len() < MAX_KEPT {
                    kept.push(Kept {
                        name,
                        interface,
                        mode,
                        panels,
                    });
                }
            },
            cx,
        );
    }

    fn rename_kept(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.shelf.kept.get(at).map(|kept| kept.name.clone()) else {
            return;
        };
        let shell = cx.weak_entity();
        let palette = self.palette();
        let view = cx.new(|cx| {
            FieldView::new(name, palette, window, cx, move |text, _, cx| {
                let name = text.clone();
                // The window may have closed.
                let _ = shell.update(cx, |this, cx| {
                    this.shelf.renaming = None;
                    this.name_kept(at, &name, cx);
                });
                text
            })
        });
        window.focus(&view.read(cx).focus);
        self.shelf.renaming = Some((at, view));
        cx.notify();
    }

    fn name_kept(&mut self, at: usize, name: &str, cx: &mut Context<Self>) {
        self.change_kept(
            |kept| {
                if let Some(kept) = kept.get_mut(at) {
                    kept.rename(name);
                }
            },
            cx,
        );
    }

    /// What was being typed counts when the card goes away.
    pub(super) fn leave_kept_name(&mut self, cx: &mut Context<Self>) {
        if let Some((at, view)) = self.shelf.renaming.take()
            && let Some(name) = view.update(cx, |view, _| view.take_pending())
        {
            self.name_kept(at, &name, cx);
        }
    }

    /// Put the name back once its field lost the focus with nothing to
    /// commit.
    pub(super) fn sync_kept_name(&mut self, window: &Window, cx: &mut Context<Self>) {
        if let Some((_, view)) = &self.shelf.renaming {
            let view = view.read(cx);
            if !view.focus.is_focused(window) && !view.is_pending() {
                self.shelf.renaming = None;
            }
        }
    }

    // What is seen.

    fn arrangement_card(
        &self,
        id: ElementId,
        name: AnyElement,
        own: &Arrangement,
        chosen: bool,
        palette: &Palette,
    ) -> Stateful<Div> {
        let (accent, focus) = (palette.accent, palette.focus_ring);
        let color = if chosen { accent } else { palette.text_muted };
        div()
            .id(id)
            .tab_index(0)
            .flex()
            .flex_col()
            .flex_none()
            .items_center()
            .w(px(EACH.0))
            .h(px(EACH.1))
            .pt(px(2.0))
            .rounded(px(9.0))
            .border_2()
            .border_color(if chosen {
                rgb(accent)
            } else {
                transparent_black().into()
            })
            .when(chosen, |this| this.bg(rgb(palette.selected_soft)))
            .cursor_pointer()
            .hover(|style| style.border_color(rgb(accent)))
            .focus(|style| style.border_color(rgb(focus)))
            .child(drawing(own, color, palette))
            .child(
                div()
                    .flex()
                    .w_full()
                    .h(px(26.0))
                    .px(px(metrics::SPACE_XS))
                    .items_center()
                    .justify_center()
                    .text_size(px(12.5))
                    .when(chosen, |this| {
                        this.font_weight(designer_ui::FontWeight::SEMIBOLD)
                    })
                    .child(name),
            )
    }

    /// The arrangements, under the button of the header.
    pub(super) fn arrangements_view(
        &self,
        layout: LayoutMode,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.interface_menu {
            return None;
        }
        let (mut right, top) = self.chooser_corner(layout);
        if layout == LayoutMode::Wide && !self.is_clear(layout) {
            right = FROM_RIGHT;
        }
        let mode = self.screen.mode();
        let now = self.panels();
        let is_now = |interface: Interface, panels: &Arrangement| {
            interface == self.interface && panels.same(now)
        };
        let kept: Vec<Arrangement> = (self.shelf.kept.iter())
            .map(|kept| kept.panels_for(mode))
            .collect();
        // One of the person goes before an equal one of the application.
        let mine = (self.shelf.kept.iter().zip(&kept))
            .position(|(own, panels)| is_now(own.interface, panels));
        let usual = usual(mode).into_iter().map(|(name, interface, panels)| {
            let chosen = mine.is_none() && is_now(interface, &panels);
            self.arrangement_card(
                name.into(),
                name.into_any_element(),
                &panels,
                chosen,
                palette,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                let text = strings::arrangement_chosen(name).into();
                this.use_arrangement(interface, panels.clone(), text, false, cx);
            }))
        });
        let usual: Vec<_> = usual.collect();
        let cards = self.shelf.kept.iter().zip(&kept).enumerate();
        let own: Vec<_> = cards
            .map(|(at, (own, panels))| {
                let renaming = (self.shelf.renaming.as_ref()).filter(|(other, _)| *other == at);
                let name = renaming.map_or_else(
                    || div().truncate().child(own.name.clone()).into_any_element(),
                    |(_, view)| div().w_full().child(view.clone()).into_any_element(),
                );
                let (interface, label) = (own.interface, own.name.clone());
                let panels = panels.clone();
                self.arrangement_card(
                    ("kept", at).into(),
                    name,
                    &panels,
                    mine == Some(at),
                    palette,
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.leave_kept_name(cx);
                        this.shelf.menu = Some((at, event.position));
                        cx.notify();
                    }),
                )
                .when(renaming.is_none(), |this| {
                    this.on_click(cx.listener(move |this, _, _, cx| {
                        let text = strings::arrangement_chosen(&label).into();
                        this.use_arrangement(interface, panels.clone(), text, false, cx);
                    }))
                })
            })
            .collect();
        let close =
            |this: &mut Self, _: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>| {
                this.leave_kept_name(cx);
                this.interface_menu = false;
                cx.stop_propagation();
                cx.notify();
            };
        let grid = || div().flex().flex_wrap().gap(px(metrics::SPACE_S));
        let button = |inside: AnyElement| {
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(30.0))
                .rounded(px(7.0))
                .bg(rgb(palette.well))
                .child(inside)
        };
        let can_keep = mine.is_none() && self.shelf.kept.len() < MAX_KEPT;
        let is_usual = now.same(&Arrangement::usual(self.interface, mode));
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .h(px(54.0))
            .pl(px(18.0))
            .pr(px(EDGE))
            .child(
                div()
                    .flex_1()
                    .text_size(px(14.5))
                    .font_weight(designer_ui::FontWeight::BOLD)
                    .child(strings::arrangement_title()),
            )
            .child(button(command(
                "keep-arrangement",
                Icon::Save,
                strings::keep_arrangement(),
                can_keep,
                palette,
                cx.listener(|this, _, _, cx| this.keep_arrangement(cx)),
            )))
            .child(button(command(
                "usual-arrangement",
                Icon::Reset,
                strings::usual_arrangement(),
                !is_usual,
                palette,
                cx.listener(|this, _, _, cx| this.usual_arrangement(cx)),
            )));
        let room = f32::from(window.viewport_size().height) - top - metrics::SPACE_M;
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(close))
                .on_mouse_down(MouseButton::Right, cx.listener(close))
                .child(
                    div()
                        .absolute()
                        .right(px(right))
                        .top(px(top))
                        .flex()
                        .flex_col()
                        .w(px(CARD))
                        .max_h(px(room.max(EACH.1)))
                        .rounded(px(EDGE))
                        .border_1()
                        .border_color(rgb(palette.border))
                        .bg(rgb(palette.raised))
                        .shadow(vec![raised_shadow(palette, 2.0)])
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                        .child(head)
                        .child(
                            div()
                                .id("arrangements")
                                .flex()
                                .flex_col()
                                .min_h_0()
                                .overflow_y_scroll()
                                .px(px(EDGE - 1.0))
                                .pb(px(EDGE))
                                .child(grid().children(usual))
                                .when(!own.is_empty(), |this| {
                                    this.child(
                                        muted(strings::my_arrangements(), palette)
                                            .flex()
                                            .flex_none()
                                            .items_center()
                                            .h(px(36.0))
                                            .px(px(metrics::SPACE_XS))
                                            .text_size(px(12.5))
                                            .font_weight(designer_ui::FontWeight::SEMIBOLD),
                                    )
                                    .child(grid().children(own))
                                }),
                        ),
                )
                .into_any_element(),
        )
    }

    pub(super) fn kept_menu_view(
        &self,
        window: &Window,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (at, place) = self.shelf.menu?;
        self.shelf.kept.get(at)?;
        let rename = MenuItem::new(
            Icon::Pencil,
            strings::rename(),
            "",
            move |this, window, cx| this.rename_kept(at, window, cx),
        );
        let delete = MenuItem::new(Icon::Trash, strings::delete(), "", move |this, _, cx| {
            this.change_kept(
                |kept| {
                    if at < kept.len() {
                        kept.remove(at);
                    }
                },
                cx,
            );
        });
        let groups = vec![vec![rename], vec![delete]];
        Some(self.popup_menu(place, groups, window, palette, cx))
    }

    pub(super) fn arrangement_moving(&self) -> bool {
        motion::enabled()
            && (self.shelf.before.as_ref())
                .is_some_and(|before| before.since.elapsed() < motion::OPEN)
    }

    /// What was changed, over the canvas, with a button to put it back.
    pub(super) fn arrangement_notice(
        &self,
        room: f32,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let before = self.shelf.before.as_ref()?;
        // It belongs to its mode.
        if before.mode != self.screen.mode() {
            return None;
        }
        let shown = font_search::appeared(before.since, motion::OPEN);
        let width = NOTICE.0.min(room - 2.0 * metrics::SPACE_M);
        let left = (room - width) / 2.0 + motion::OPEN_DISTANCE * (shown - 1.0);
        Some(
            div()
                .absolute()
                .occlude()
                .top(px(self.notice_top()))
                .left(px(left))
                .opacity(shown)
                .flex()
                .items_center()
                .gap(px(metrics::SPACE_XS))
                .w(px(width))
                .h(px(NOTICE.1))
                .pl(px(EDGE))
                .pr(px(metrics::SPACE_S))
                .rounded(px(metrics::RADIUS_L))
                .border_1()
                .border_color(rgb(palette.border))
                .bg(rgb(palette.raised))
                .shadow(vec![raised_shadow(palette, 2.0)])
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_weight(designer_ui::FontWeight::SEMIBOLD)
                        .child(before.text.clone()),
                )
                .child(
                    icon_button(
                        "arrangement-undo",
                        Icon::Undo,
                        strings::undo_arrangement(),
                        palette,
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.undo_arrangement(cx))),
                )
                .child(
                    icon_button(
                        "arrangement-close",
                        Icon::Close,
                        strings::close_notice(),
                        palette,
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.shelf.before = None;
                        cx.notify();
                    })),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_drawings_stay_inside() {
        for mode in Mode::ALL {
            for (name, _, own) in usual(mode) {
                for [x, y, w, h] in zones(&own) {
                    assert!(x >= 0.0 && y >= 0.0 && w > 1.0 && h > 1.0, "{name}");
                    assert!(x + w <= DRAWING.0 && y + h <= DRAWING.1, "{name}");
                }
            }
        }
    }

    #[test]
    fn small_drawings_show_each_group() {
        let count = |own: &Arrangement| zones(own).len();
        let [hand, right, clear, focus] = usual(Mode::Design).map(|(.., own)| count(&own));
        assert_eq!([hand, right, clear, focus], [3, 2, 2, 0]);
    }
}
