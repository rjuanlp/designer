//! Choosing how the window is arranged: everything at hand, a clear canvas or
//! one piece at a time.

use super::*;
use designer_engine::preferences::Interface;

/// Every interface, in the order it is offered.
const ALL: [Interface; 3] = [Interface::ByHand, Interface::Clear, Interface::Focus];
/// Size of the drawing of an interface in the settings.
const DRAWING: (f32, f32) = (210.0, 126.0);

/// A small drawing of an interface.
fn drawing(interface: Interface, scale: f32, palette: &Palette) -> Div {
    let paper = 0xfdf1df;
    let bit = |x: f32, y: f32, w: f32, h: f32, radius: f32, color: u32| {
        div()
            .absolute()
            .left(px(x * scale))
            .top(px(y * scale))
            .w(px(w * scale))
            .h(px(h * scale))
            .rounded(px(radius * scale))
            .bg(rgb(color))
    };
    let (band, panel, piece) = (palette.band, palette.panel, palette.border);
    let coral = 0xff6b4a;
    let sun = 0xffc145;
    let sea = 0x14424b;
    let bits = match interface {
        Interface::ByHand => vec![
            bit(0.0, 0.0, 210.0, 9.0, 0.0, band),
            bit(0.0, 9.0, 32.0, 117.0, 0.0, panel),
            bit(172.0, 9.0, 38.0, 117.0, 0.0, panel),
            bit(47.0, 34.0, 78.0, 52.0, 4.0, paper),
            bit(130.0, 34.0, 26.0, 52.0, 4.0, paper),
            bit(90.0, 43.0, 26.0, 26.0, 13.0, sun),
            bit(60.0, 69.0, 64.0, 9.0, 4.0, piece),
            bit(76.0, 111.0, 52.0, 8.0, 4.0, piece),
        ],
        Interface::Clear => vec![
            bit(47.0, 28.0, 86.0, 58.0, 4.0, paper),
            bit(138.0, 28.0, 28.0, 58.0, 4.0, paper),
            bit(95.0, 40.0, 28.0, 28.0, 14.0, sun),
            bit(5.0, 5.0, 34.0, 10.0, 4.0, band),
            bit(156.0, 5.0, 46.0, 10.0, 4.0, band),
            bit(5.0, 20.0, 34.0, 66.0, 4.0, piece),
            bit(170.0, 20.0, 34.0, 62.0, 4.0, piece),
            bit(76.0, 111.0, 52.0, 8.0, 4.0, piece),
        ],
        Interface::Focus => vec![
            bit(0.0, 0.0, 210.0, 9.0, 0.0, band),
            bit(52.0, 18.0, 104.0, 24.0, 4.0, panel),
            bit(52.0, 84.0, 104.0, 24.0, 4.0, panel),
            bit(52.0, 48.0, 104.0, 31.0, 5.0, 0xffffff),
            bit(60.0, 55.0, 17.0, 17.0, 9.0, sea),
            bit(84.0, 57.0, 36.0, 5.0, 2.0, sea),
            bit(84.0, 66.0, 26.0, 4.0, 2.0, 0xb9c4c6),
            bit(136.0, 57.0, 14.0, 5.0, 2.0, coral),
            bit(15.0, 42.0, 26.0, 11.0, 3.0, piece),
            bit(168.0, 66.0, 26.0, 11.0, 3.0, piece),
            bit(76.0, 114.0, 52.0, 8.0, 4.0, piece),
        ],
    };
    div()
        .relative()
        .flex_none()
        .overflow_hidden()
        .w(px(DRAWING.0 * scale))
        .h(px(DRAWING.1 * scale))
        .rounded(px(5.0))
        .bg(rgb(palette.app))
        .children(bits)
}

impl Shell {
    pub(super) fn choose_interface(&mut self, interface: Interface, cx: &mut Context<Self>) {
        self.interface_menu = false;
        if self.interface != interface {
            self.interface = interface;
            self.interface_since = Some(Instant::now());
            self.page_card = false;
            // What is being looked at stays where it is.
            self.canvas.borrow_mut().hold_in_window();
            self.change_preferences(|preferences| preferences.interface = interface, cx);
        }
        self.redraw(cx);
    }

    fn interface_card(
        &self,
        interface: Interface,
        scale: f32,
        hint: bool,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let chosen = self.interface == interface;
        let (name, about) = strings::interface(interface);
        let (accent, focus) = (palette.accent, palette.focus_ring);
        div()
            .id(name)
            .tab_index(0)
            .flex()
            .flex_col()
            .flex_none()
            .p(px(6.0))
            .rounded(px(metrics::RADIUS_L))
            .border_2()
            .border_color(rgb(if chosen { accent } else { palette.raised }))
            .bg(rgb(if chosen {
                palette.selected_soft
            } else {
                palette.raised
            }))
            .cursor_pointer()
            .hover(|style| style.border_color(rgb(accent)))
            .focus(|style| style.border_color(rgb(focus)))
            .child(drawing(interface, scale, palette))
            .child(
                div()
                    .px(px(metrics::SPACE_XS))
                    .pt(px(metrics::SPACE_S))
                    .text_size(px(if hint { 14.0 } else { metrics::TEXT_S }))
                    .font_weight(designer_ui::FontWeight::SEMIBOLD)
                    .when(!hint, |this| this.flex().justify_center())
                    .child(name),
            )
            .when(hint, |this| {
                this.child(
                    muted(about, palette)
                        .px(px(metrics::SPACE_XS))
                        .pb(px(metrics::SPACE_XS))
                        .text_size(px(metrics::TEXT_S)),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| this.choose_interface(interface, cx)))
    }

    /// The section of the settings about the space to design.
    pub(super) fn space_settings(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(metrics::SPACE_M))
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(designer_ui::FontWeight::SEMIBOLD)
                    .child(strings::interface_title()),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .children(ALL.map(|one| self.interface_card(one, 1.0, true, palette, cx))),
            )
            .child(
                self.wheel_row(palette, cx)
                    .mt(px(metrics::SPACE_S))
                    .p(px(20.0))
                    .rounded(px(metrics::RADIUS_L))
                    .bg(rgb(palette.raised)),
            )
    }

    /// The same choice at hand, under its button of the header.
    pub(super) fn interface_chooser(
        &self,
        right: f32,
        top: f32,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.interface_menu {
            return None;
        }
        let close =
            |this: &mut Self, _: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>| {
                this.interface_menu = false;
                cx.stop_propagation();
                cx.notify();
            };
        let cards = ALL.map(|one| self.interface_card(one, 0.56, false, palette, cx));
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
                        .gap(px(metrics::SPACE_S))
                        .p(px(metrics::SPACE_M))
                        .rounded(px(metrics::RADIUS_L))
                        .border_1()
                        .border_color(rgb(palette.border))
                        .bg(rgb(palette.raised))
                        .shadow(vec![raised_shadow(palette, 2.0)])
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            muted(strings::interface_title(), palette)
                                .text_size(px(metrics::TEXT_S)),
                        )
                        .child(div().flex().gap(px(metrics::SPACE_S)).children(cards)),
                )
                .into_any_element(),
        )
    }
}
