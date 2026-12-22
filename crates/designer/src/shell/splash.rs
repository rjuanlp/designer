//! The start screen, shown while the GPU is being prepared.
//!
//! It never holds the user back: any click or key goes straight to the
//! interface, which works before the canvas does.

use super::*;
use gpui::{Animation, AnimationExt as _, ease_in_out};

const FADE: Duration = Duration::from_millis(180);
const SWEEP: Duration = Duration::from_millis(1400);

/// Where the start screen is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Splash {
    /// Covers the window.
    Shown,
    /// Fading out over the interface.
    Leaving,
    /// Not drawn.
    Gone,
}

impl Splash {
    /// Start leaving. Returns whether it was still shown.
    fn leave(&mut self) -> bool {
        let shown = *self == Self::Shown;
        if shown {
            *self = Self::Leaving;
        }
        shown
    }
}

impl Shell {
    /// Uncover the interface.
    pub(super) fn leave_splash(&mut self, cx: &mut Context<Self>) {
        if !self.splash.leave() {
            return;
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FADE).await;
            let _ = this.update(cx, |this, cx| {
                this.splash = Splash::Gone;
                cx.notify();
            });
        })
        .detach();
    }

    /// The start screen, while there is one.
    pub(super) fn splash_view(
        &self,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.splash == Splash::Gone {
            return None;
        }
        let view = div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(metrics::SPACE_M))
            .bg(rgb(palette.app))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.leave_splash(cx);
                }),
            )
            .child(logo(metrics::SPLASH_LOGO))
            .child(
                div()
                    .pt(px(metrics::SPACE_S))
                    .text_size(px(metrics::TEXT_XL))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(strings::APP_NAME),
            )
            .child(
                div()
                    .relative()
                    .overflow_hidden()
                    .w(px(metrics::SPLASH_BAR_WIDTH))
                    .h(px(metrics::SPLASH_BAR_HEIGHT))
                    .rounded_full()
                    .bg(rgb(palette.border))
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .h_full()
                            .w(px(metrics::SPLASH_BAR_WIDTH / 3.0))
                            .rounded_full()
                            .bg(rgb(palette.selected))
                            .with_animation(
                                "splash-progress",
                                Animation::new(SWEEP).repeat().with_easing(ease_in_out),
                                |bar, at| {
                                    let width = metrics::SPLASH_BAR_WIDTH;
                                    bar.left(px(width * (at * 4.0 - 1.0) / 3.0))
                                },
                            ),
                    ),
            )
            .child(muted(strings::CANVAS_PREPARING, palette))
            .child(muted(strings::SPLASH_SKIP, palette).text_size(px(metrics::TEXT_S)));
        Some(if self.splash == Splash::Leaving {
            view.with_animation("splash-leaving", Animation::new(FADE), |view, at| {
                view.opacity(1.0 - at)
            })
            .into_any_element()
        } else {
            view.into_any_element()
        })
    }
}

/// The application logo, in its own colors.
pub(super) fn logo(size: f32) -> gpui::Img {
    // A bare name would be taken for a web address.
    let path = if size < metrics::LOGO_DETAILED {
        crate::icons::LOGO_SMALL_PATH
    } else {
        crate::icons::LOGO_PATH
    };
    let source = gpui::Resource::Embedded(path.into());
    gpui::img(gpui::ImageSource::Resource(source))
        .flex_none()
        .size(px(size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_screen_leaves_only_once() {
        let mut splash = Splash::Shown;
        assert!(splash.leave());
        assert_eq!(splash, Splash::Leaving);
        assert!(!splash.leave());
        splash = Splash::Gone;
        assert!(!splash.leave());
        assert_eq!(splash, Splash::Gone);
    }
}
