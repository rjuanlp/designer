//! The notice that the application closed because of an error the last time.
use super::*;
use crate::motion;
use designer_engine::{crash::Left, preferences::Interface};

/// Size of the notice.
const NOTICE: (f32, f32) = (430.0, 50.0);

/// What is told of the last close.
pub(super) struct CrashNotice {
    left: Left,
    since: Instant,
}

impl CrashNotice {
    pub fn new(left: Left) -> Self {
        let since = Instant::now();
        Self { left, since }
    }
}

impl Shell {
    /// Note what is being done, for a report.
    pub(super) fn note_doing(&self) {
        let playing = if self.animation.is_playing() {
            ", playing"
        } else {
            ""
        };
        let pages = self.session.document().pages.len();
        crate::crash::doing(&format!(
            "{:?}{playing}, {:?}, {pages} pages",
            self.screen, self.interface
        ));
    }

    /// Where the notices over the canvas go, under what floats at the top.
    pub(super) fn notice_top(&self) -> f32 {
        match self.interface {
            Interface::ByHand => 20.0,
            Interface::Clear => clear_view::UNDER,
            Interface::Focus => metrics::FLOAT_MARGIN + focus_view::PATH + metrics::SPACE_M,
        }
    }

    pub(super) fn crash_moving(&self) -> bool {
        motion::enabled()
            && (self.crash.as_ref()).is_some_and(|crash| crash.since.elapsed() < motion::OPEN)
    }

    /// The notice, over the canvas.
    pub(super) fn crash_notice(
        &self,
        room: f32,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let crash = self.crash.as_ref()?;
        let shown = font_search::appeared(crash.since, motion::OPEN);
        let width = NOTICE.0.min(room - 2.0 * metrics::SPACE_M);
        let report = crash.left.report.clone();
        Some(
            div()
                .absolute()
                .occlude()
                .top(px(self.notice_top()))
                .left(px(
                    (room - width) / 2.0 + motion::OPEN_DISTANCE * (shown - 1.0)
                ))
                .opacity(shown)
                .flex()
                .items_center()
                .gap(px(metrics::SPACE_S))
                .w(px(width))
                .h(px(NOTICE.1))
                .pl(px(metrics::SPACE_M + 2.0))
                .pr(px(metrics::SPACE_S))
                .rounded(px(metrics::RADIUS_L))
                .border_1()
                .border_color(rgb(palette.border))
                .bg(rgb(palette.raised))
                .shadow(vec![raised_shadow(palette, 2.0)])
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .font_weight(designer_ui::FontWeight::SEMIBOLD)
                                .child(strings::closed_badly(crash.left.known)),
                        )
                        .child(
                            muted(strings::report_kept(), palette)
                                .truncate()
                                .text_size(px(metrics::TEXT_S)),
                        ),
                )
                .child(
                    icon_button(
                        "crash-open",
                        Icon::Page,
                        strings::see_report(),
                        palette,
                        false,
                    )
                    .size(px(32.0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        // The program that this computer opens texts with.
                        let opened = std::process::Command::new("explorer").arg(&report).spawn();
                        match opened {
                            Ok(_) => this.crash = None,
                            Err(error) => {
                                this.status = Some(Notice::lasting(strings::dialog_failed(&error)));
                            }
                        }
                        cx.notify();
                    })),
                )
                .child(
                    icon_button(
                        "crash-close",
                        Icon::Close,
                        strings::close_notice(),
                        palette,
                        false,
                    )
                    .size(px(32.0))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.crash = None;
                        cx.notify();
                    })),
                ),
        )
    }
}
