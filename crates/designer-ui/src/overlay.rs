//! What goes over the rest of a window: explanations beside the pointer,
//! panels placed at a point, and questions.

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use futures_channel::oneshot;

use crate::{
    AnyElement, AnyView, App, Bounds, Corner, Element, ElementId, FontWeight, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, ParentElement, Pixels, Point, SharedString, Size,
    Window, div, point, prelude::*, px, rgb, rgba, size,
};

/// The pointer rests this long before the explanation shows.
const REST: Duration = Duration::from_millis(500);
/// From the point of the pointer to the explanation, under the arrow.
const BESIDE: (f32, f32) = (10.0, 18.0);

pub(crate) type TipBuilder = Rc<dyn Fn(&mut Window, &mut App) -> AnyView>;

/// The explanation of the element under the pointer.
pub(crate) struct Tip {
    of: GlobalElementId,
    since: Instant,
    /// It does not show until the pointer leaves and comes back.
    dismissed: bool,
    /// What shows, and beside what point.
    shown: Option<(AnyView, Point<Pixels>)>,
}

impl Window {
    /// The pointer moved: its explanation changes with the element under it.
    pub(crate) fn follow_tip(&mut self, cx: &mut App) {
        let under = self.tip_under();
        if self.tip.as_ref().map(|tip| tip.of) == under {
            return;
        }
        self.dirty |= self.tip.as_ref().is_some_and(|tip| tip.shown.is_some());
        self.tip = under.map(|of| {
            let since = Instant::now();
            cx.frame_at = Some(since + REST);
            Tip {
                of,
                since,
                dismissed: false,
                shown: None,
            }
        });
    }

    /// Something else is happening.
    pub(crate) fn dismiss_tip(&mut self) {
        if let Some(tip) = &mut self.tip {
            tip.dismissed = true;
            self.dirty |= tip.shown.take().is_some();
        }
    }

    pub(crate) fn paint_tip(&mut self, cx: &mut App) {
        let Some(mut tip) = self.tip.take() else {
            return;
        };
        if !tip.dismissed
            && tip.since.elapsed() >= REST
            && let Some(build) = self.tip_of(tip.of)
        {
            let (view, at) = match tip.shown.take() {
                Some(shown) => shown,
                None => (build(self, cx), self.mouse),
            };
            let mut element = view.element(self, cx);
            let room = element.layout_as_root(size(None, None), self, cx);
            let below = point(at.x + px(BESIDE.0), at.y + px(BESIDE.1));
            let mut origin = inside(below, room, self.viewport, px(4.0));
            if below.y + room.height > self.viewport.height {
                // Moving it only up would leave it under the pointer.
                origin.y = (at.y - room.height - px(6.0)).max(px(0.0));
            }
            element.prepaint_at(origin, self, cx);
            element.paint(self, cx);
            tip.shown = Some((view, at));
        }
        self.tip = Some(tip);
    }
}

/// The closest place where something fits, with a margin around.
fn inside(
    at: Point<Pixels>,
    room: Size<Pixels>,
    window: Size<Pixels>,
    margin: Pixels,
) -> Point<Pixels> {
    let side =
        |at: Pixels, room: Pixels, window: Pixels| at.min(window - room - margin).max(margin);
    point(
        side(at.x, room.width, window.width),
        side(at.y, room.height, window.height),
    )
}

/// Puts its content at a point of the window, whatever is around it.
#[derive(Default)]
pub struct Anchored {
    children: Vec<AnyElement>,
    corner: Corner,
    position: Point<Pixels>,
    margin: Option<Pixels>,
}

/// Puts its content at a point of the window, whatever is around it.
pub fn anchored() -> Anchored {
    Anchored::default()
}

impl Anchored {
    /// The corner of the content that goes to the point.
    pub fn anchor(mut self, corner: Corner) -> Self {
        self.corner = corner;
        self
    }
    /// The point.
    pub fn position(mut self, position: Point<Pixels>) -> Self {
        self.position = position;
        self
    }
    /// Move it as needed to fit in the window, with a margin.
    pub fn snap_to_window_with_margin(mut self, margin: impl Into<Pixels>) -> Self {
        self.margin = Some(margin.into());
        self
    }
}

impl ParentElement for Anchored {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}
impl IntoElement for Anchored {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}
impl Element for Anchored {
    type RequestLayoutState = ();
    type PrepaintState = AnyElement;
    fn id(&self) -> Option<ElementId> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, ()) {
        let style = taffy::Style {
            position: taffy::Position::Absolute,
            ..taffy::Style::default()
        };
        (window.add_layout(style, &[]), ())
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let mut content = div().children(self.children.drain(..)).into_any_element();
        let room = content.layout_as_root(size(None, None), window, cx);
        let mut at = self.position;
        if matches!(self.corner, Corner::TopRight | Corner::BottomRight) {
            at.x -= room.width;
        }
        if matches!(self.corner, Corner::BottomLeft | Corner::BottomRight) {
            at.y -= room.height;
        }
        if let Some(margin) = self.margin {
            at = inside(at, room, window.viewport_size(), margin);
        }
        content.prepaint_at(at, window, cx);
        content
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        content: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        content.paint(window, cx);
    }
}

/// How serious a question is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptLevel {
    /// Something to know.
    Info,
    /// Something to be careful with.
    Warning,
    /// Something that went wrong.
    Critical,
}

/// A question over the window, which waits for the answer.
pub(crate) struct Prompt {
    title: SharedString,
    detail: Option<SharedString>,
    answers: Vec<SharedString>,
    /// The answer that the Enter key gives.
    chosen: usize,
    sender: oneshot::Sender<usize>,
}

impl Window {
    /// Ask something. The answer is the number of a button, or an error if
    /// the user leaves without one.
    pub fn prompt(
        &mut self,
        _level: PromptLevel,
        title: &str,
        detail: Option<&str>,
        answers: &[&str],
        _cx: &mut App,
    ) -> oneshot::Receiver<usize> {
        let (sender, answer) = oneshot::channel();
        self.prompt = Some(Prompt {
            title: title.to_owned().into(),
            detail: detail.map(|detail| detail.to_owned().into()),
            answers: answers.iter().map(|a| (*a).to_owned().into()).collect(),
            chosen: 0,
            sender,
        });
        self.dismiss_tip();
        self.refresh();
        answer
    }

    fn answer(&mut self, answer: Option<usize>) {
        if let (Some(prompt), Some(answer)) = (self.prompt.take(), answer) {
            // Whoever asked may have gone.
            let _ = prompt.sender.send(answer);
        }
        self.refresh();
    }

    pub(crate) fn prompt_key(&mut self, key: &str, back: bool) {
        let Some(prompt) = &mut self.prompt else {
            return;
        };
        let count = prompt.answers.len().max(1);
        match key {
            "tab" if back => prompt.chosen = (prompt.chosen + count - 1) % count,
            "left" | "up" => prompt.chosen = (prompt.chosen + count - 1) % count,
            "tab" | "right" | "down" => prompt.chosen = (prompt.chosen + 1) % count,
            "enter" | "space" => {
                let chosen = prompt.chosen;
                return self.answer(Some(chosen));
            }
            "escape" => return self.answer(None),
            _ => return,
        }
        self.refresh();
    }

    pub(crate) fn prompt_element(&self) -> Option<AnyElement> {
        let prompt = self.prompt.as_ref()?;
        // Text, softer text, panel, button, border and focus.
        let [text, soft, panel, button, border, focus] = if self.dark {
            [0xf2f2f4, 0xb9bac2, 0x26272c, 0x34363d, 0x474a53, 0x8fb4ff]
        } else {
            [0x1b1c20, 0x54565f, 0xfdfdfe, 0xeeeff2, 0xcfd1d8, 0x2f6bdc]
        }
        .map(rgb);
        let answers = prompt.answers.iter().enumerate().map(|(index, answer)| {
            div()
                .id(("prompt-answer", index))
                .px(px(14.0))
                .py(px(6.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(if index == prompt.chosen {
                    focus
                } else {
                    border
                })
                .bg(button)
                .cursor_pointer()
                .hover(|style| style.border_color(focus))
                .on_click(move |_, window, _| window.answer(Some(index)))
                .child(answer.clone())
        });
        let card = div()
            .w(px(420.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .p(px(20.0))
            .rounded(px(10.0))
            .border_1()
            .border_color(border)
            .bg(panel)
            .text_color(text)
            .text_size(px(13.0))
            .child(
                div()
                    .text_size(px(16.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(prompt.title.clone()),
            )
            .children((prompt.detail.clone()).map(|detail| div().text_color(soft).child(detail)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap(px(8.0))
                    .pt(px(8.0))
                    .children(answers),
            );
        Some(
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .occlude()
                .bg(rgba(0x0000_0080))
                .child(card)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_does_not_fit_moves_inside_the_window() {
        let window = size(px(200.0), px(100.0));
        let room = size(px(50.0), px(40.0));
        let place = |x, y| inside(point(px(x), px(y)), room, window, px(4.0));
        assert_eq!(place(20.0, 20.0), point(px(20.0), px(20.0)));
        assert_eq!(place(190.0, 90.0), point(px(146.0), px(56.0)));
        assert_eq!(place(-30.0, -30.0), point(px(4.0), px(4.0)));
    }

    #[test]
    fn a_question_is_answered_with_the_keyboard() {
        let mut app = App::new_app(crate::task::Tasks::new(|| ()).0);
        let mut window = Window::new(size(px(100.0), px(100.0)), 1.0);
        let ask = |window: &mut Window, app: &mut App| {
            window.prompt(PromptLevel::Warning, "?", None, &["a", "b"], app)
        };
        let mut answer = ask(&mut window, &mut app);
        for key in ["x", "right", "enter"] {
            window.prompt_key(key, false);
        }
        assert_eq!(answer.try_recv(), Ok(Some(1)));
        let mut answer = ask(&mut window, &mut app);
        window.prompt_key("escape", false);
        assert!(answer.try_recv().is_err() && window.prompt.is_none());
    }
}
