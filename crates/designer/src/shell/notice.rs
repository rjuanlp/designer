//! What the program tells in passing: it leaves by itself, or when it is
//! closed. What went wrong stays until it is closed.

use super::*;

/// How long a notice stays, and what each letter adds to read it.
const STAY: Duration = Duration::from_secs(4);
const LETTER: Duration = Duration::from_millis(35);

#[derive(Clone, Debug)]
pub(super) struct Notice {
    pub text: SharedString,
    lasting: bool,
    since: Instant,
}

impl<T: Into<SharedString>> From<T> for Notice {
    fn from(text: T) -> Self {
        Self {
            text: text.into(),
            lasting: false,
            since: Instant::now(),
        }
    }
}

impl std::fmt::Display for Notice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.text.as_ref())
    }
}

impl Notice {
    /// One that stays until it is closed or something else is told.
    pub fn lasting(text: impl Into<SharedString>) -> Self {
        Self {
            lasting: true,
            ..Self::from(text.into())
        }
    }

    pub fn says(&self, text: &str) -> bool {
        AsRef::<str>::as_ref(&self.text) == text
    }

    fn stay(&self) -> Duration {
        let letters = AsRef::<str>::as_ref(&self.text).chars().count();
        STAY + LETTER * letters as u32
    }

    /// How long until it leaves, if it does by itself.
    fn left(&self, now: Instant) -> Option<Duration> {
        let gone = now.saturating_duration_since(self.since);
        (!self.lasting).then(|| self.stay().saturating_sub(gone))
    }
}

impl Shell {
    /// Let the notice go when its time ends, but not from under the pointer.
    pub(super) fn follow_notice(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(notice) = &mut self.status else {
            self.notice_waits = None;
            self.notice_area.set(None);
            return;
        };
        let now = Instant::now();
        let Some(mut left) = notice.left(now) else {
            return;
        };
        if left.is_zero() {
            let area = self.notice_area.get();
            if area.is_some_and(|area| area.contains(&window.mouse_position())) {
                notice.since = now;
                left = notice.stay();
            } else {
                self.status = None;
                self.notice_waits = None;
                self.notice_area.set(None);
                return;
            }
        }
        let since = notice.since;
        if self.notice_waits == Some(since) {
            return;
        }
        self.notice_waits = Some(since);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(left).await;
            this.update(cx, |_, cx| cx.notify()).ok();
        })
        .detach();
    }

    /// The notice with the button that closes it.
    pub(super) fn notice_view(&self, palette: &Palette, cx: &mut Context<Self>) -> Option<Div> {
        let notice = self.status.as_ref()?;
        let area = self.notice_area.clone();
        Some(
            div()
                .relative()
                .flex()
                .items_center()
                .gap(px(metrics::SPACE_S))
                .min_w_0()
                .child(
                    canvas(move |bounds, _, _| area.set(Some(bounds)), |_, (), _, _| ())
                        .absolute()
                        .size_full(),
                )
                .child(div().min_w_0().child(notice.text.clone()))
                .child(
                    icon_button(
                        "notice-close",
                        Icon::Close,
                        strings::close_notice(),
                        palette,
                        false,
                    )
                    .size(px(22.0))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.status = None;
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
    fn a_notice_leaves_after_there_was_time_to_read_it_and_an_error_stays() {
        let short = Notice::from("Guardado");
        let long = Notice::from("a".repeat(120));
        assert!(long.stay() > short.stay());
        let later = short.since + Duration::from_secs(60);
        assert_eq!(short.left(later), Some(Duration::ZERO));
        assert!(short.left(short.since).unwrap() >= STAY);
        assert_eq!(Notice::lasting("No se pudo guardar").left(later), None);
    }
}
