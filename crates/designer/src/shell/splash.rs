//! The start screen, shown while the GPU is being prepared.
//!
//! The logo races in from the left. When the canvas is ready, bands in its
//! colors sweep to the right and uncover the project. It never holds the user
//! back: any click or key uncovers the interface, which works before the
//! canvas does.

use super::*;
use crate::{
    brand::{Drawing, logo_colors},
    motion,
};

/// Delay between the arcs of the logo as they come in.
const ARC_STEP: Duration = Duration::from_millis(110);
/// How long one arc takes.
const ARC: Duration = Duration::from_millis(460);
/// When the name comes in, and how long it takes.
const NAME: (Duration, Duration) = (Duration::from_millis(560), Duration::from_millis(220));
/// The whole entrance.
const ENTRANCE: Duration = Duration::from_millis(850);
/// Delay between the bands that uncover the interface.
const BAND_STEP: Duration = Duration::from_millis(70);
/// How long one band takes.
const BAND: Duration = Duration::from_millis(430);
/// How long the logo takes to race out.
const EXIT: Duration = Duration::from_millis(230);
/// The bands together.
const LEAVE: Duration = Duration::from_millis(640);
/// Distance the logo travels.
const TRAVEL: f32 = 360.0;

/// Where the start screen is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Splash {
    /// Covers the window since this moment.
    Shown(Instant),
    /// Sweeping away over the interface.
    Leaving(Instant),
    /// Not drawn.
    Gone,
}

impl Splash {
    /// Start leaving. Returns whether it was still shown.
    fn leave(&mut self, now: Instant) -> bool {
        let shown = matches!(self, Self::Shown(_));
        if shown {
            *self = Self::Leaving(now);
        }
        shown
    }

    /// Whether the entrance has been seen whole.
    fn entered(self, now: Instant) -> bool {
        match self {
            Self::Shown(since) => {
                now.saturating_duration_since(since) >= motion::duration(ENTRANCE)
            }
            _ => true,
        }
    }

    /// Whether nothing behind it can be seen.
    pub(super) fn covers(self) -> bool {
        matches!(self, Self::Shown(_))
    }
}

/// Progress of a part of the animation, from 0 to 1.
fn at(elapsed: Duration, delay: Duration, length: Duration) -> f32 {
    if motion::enabled() {
        (elapsed.saturating_sub(delay).as_secs_f32() / length.as_secs_f32()).min(1.0)
    } else {
        1.0
    }
}

impl Shell {
    /// Uncover the interface.
    pub(super) fn leave_splash(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        if !self.splash.leave(now) {
            return;
        }
        if self.dialog.is_some() {
            // The window at the start slides in once the bands have passed.
            self.dialog_since = now + motion::duration(LEAVE);
        }
        cx.notify();
    }

    /// Move the start screen along; asks for frames while it is animated.
    pub(super) fn splash_tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        match self.splash {
            Splash::Shown(_) => {
                // The window may take a while to appear: the entrance starts
                // with the first frame, so that it is seen whole.
                if !std::mem::replace(&mut self.splash_drawn, true) {
                    self.splash = Splash::Shown(now);
                }
                if !self.splash.entered(now) {
                    window.request_animation_frame();
                } else if !self.canvas.borrow().preparing() {
                    self.leave_splash(cx);
                    window.request_animation_frame();
                }
            }
            Splash::Leaving(since) => {
                if now.saturating_duration_since(since) >= motion::duration(LEAVE) {
                    self.splash = Splash::Gone;
                }
                window.request_animation_frame();
            }
            Splash::Gone => {}
        }
    }

    /// The start screen, while there is one.
    pub(super) fn splash_view(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let now = Instant::now();
        let colors = logo_colors(self.accent);
        let width = f32::from(window.viewport_size().width);
        let cover = div().absolute().inset_0().occlude().overflow_hidden();
        match self.splash {
            Splash::Gone => None,
            Splash::Shown(since) => {
                let elapsed = now.saturating_duration_since(since);
                Some(
                    cover
                        .bg(rgb(colors.tile))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                this.leave_splash(cx);
                            }),
                        )
                        .child(self.splash_logo(elapsed, 0.0))
                        .into_any_element(),
                )
            }
            Splash::Leaving(since) => {
                let elapsed = now.saturating_duration_since(since);
                let bands = [colors.tile, colors.outer, colors.middle, colors.inner];
                Some(
                    cover
                        .children(bands.into_iter().enumerate().rev().map(|(index, color)| {
                            let passed = motion::sweep(at(elapsed, BAND_STEP * index as u32, BAND));
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .left(px(width * passed))
                                .w(px(width))
                                .bg(rgb(color))
                        }))
                        .child(self.splash_logo(ENTRANCE, at(elapsed, Duration::ZERO, EXIT)))
                        .into_any_element(),
                )
            }
        }
    }

    /// The logo and the name, `elapsed` into the entrance and `leaving` from
    /// 0 to 1 into the exit.
    fn splash_logo(&self, elapsed: Duration, leaving: f32) -> Div {
        let colors = logo_colors(self.accent);
        let side = metrics::SPLASH_LOGO;
        let name = motion::brake(at(elapsed, NAME.0, NAME.1));
        let arcs = [colors.outer, colors.middle, colors.inner, colors.tile];
        let light = theme::luminance(colors.tile) > 0.4;
        div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(metrics::SPACE_M))
            .opacity(1.0 - leaving)
            .child(
                div()
                    .relative()
                    .size(px(side))
                    .left(px(TRAVEL * leaving * leaving))
                    .children(arcs.into_iter().enumerate().map(|(index, color)| {
                        let passed = at(elapsed, ARC_STEP * index as u32, ARC);
                        svg()
                            .path(Drawing::Arc(index).path(self.accent))
                            .absolute()
                            .top_0()
                            .left(px(TRAVEL * (motion::brake(passed) - 1.0)))
                            .size(px(side))
                            .opacity((passed * 3.0).min(1.0))
                            .text_color(rgb(color))
                    })),
            )
            .child(
                div()
                    .relative()
                    .top(px(metrics::SPACE_M * (1.0 - name)))
                    .opacity(name)
                    .text_size(px(metrics::SPLASH_NAME))
                    .font_weight(designer_ui::FontWeight::SEMIBOLD)
                    .text_color(rgb(if light { colors.inner } else { 0xffffff }))
                    .child(strings::APP_NAME),
            )
    }
}

/// The application logo, in the colors of a theme.
pub(super) fn logo(accent: Accent, size: f32) -> designer_ui::Img {
    drawing(Drawing::Logo, accent).flex_none().size(px(size))
}

/// A drawing in the colors of a theme.
pub(super) fn drawing(drawing: Drawing, accent: Accent) -> designer_ui::Img {
    // A bare name would be taken for a web address.
    let source = designer_ui::Resource::Embedded(drawing.path(accent).into());
    designer_ui::img(designer_ui::ImageSource::Resource(source))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_screen_leaves_only_once() {
        let now = Instant::now();
        let mut splash = Splash::Shown(now);
        assert!(splash.covers() && !splash.entered(now));
        assert!(splash.entered(now + ENTRANCE));
        assert!(splash.leave(now));
        assert_eq!(splash, Splash::Leaving(now));
        assert!(!splash.covers() && !splash.leave(now));
        splash = Splash::Gone;
        assert!(!splash.leave(now));
        assert_eq!(splash, Splash::Gone);
    }

    #[test]
    fn every_part_fits_in_its_phase() {
        assert!(ARC_STEP * 3 + ARC <= ENTRANCE);
        assert!(NAME.0 + NAME.1 <= ENTRANCE);
        assert!(BAND_STEP * 3 + BAND <= LEAVE);
    }
}
