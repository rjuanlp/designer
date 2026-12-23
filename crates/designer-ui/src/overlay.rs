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
    Window, canvas, div, point,
    prelude::*,
    px, rgb, rgba, size,
    window::{QUESTION, Question},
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
    pub(crate) fn follow_tip(&mut self) {
        let under = self.tip_under();
        if self.tip.as_ref().map(|tip| tip.of) == under {
            return;
        }
        self.dirty |= self.tip.as_ref().is_some_and(|tip| tip.shown.is_some());
        self.tip = under.map(|of| {
            let since = Instant::now();
            self.frame_at = Some(since + REST);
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
    /// Where the question and its answers are.
    places: Vec<Bounds<Pixels>>,
}

impl Window {
    /// Ask something. The answer is the number of a button, or an error if
    /// the user leaves without one.
    pub fn prompt(
        &mut self,
        level: PromptLevel,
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
            // Enter on a warning takes its last answer, the one that loses
            // nothing.
            chosen: match level {
                PromptLevel::Warning => answers.len().saturating_sub(1),
                _ => 0,
            },
            sender,
            places: Vec::new(),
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

    /// Answer as assistive technology asked to.
    pub(crate) fn follow_answer(&mut self) {
        let asked = (self.access.lock().ok()).and_then(|mut access| access.answered.take());
        let (Some((index, action)), Some(prompt)) = (asked, &mut self.prompt) else {
            return;
        };
        if index >= prompt.answers.len() {
            return;
        }
        match action {
            accesskit::Action::Click => self.answer(Some(index)),
            accesskit::Action::Focus => {
                prompt.chosen = index;
                self.refresh();
            }
            _ => {}
        }
    }

    /// What assistive technology knows of the question.
    pub(crate) fn question(&self) -> Option<Question> {
        let prompt = self.prompt.as_ref()?;
        let scale = f64::from(self.scale_factor());
        let place = |index: usize| {
            let at = prompt.places.get(index)?;
            let (x, y) = (f64::from(at.origin.x.0), f64::from(at.origin.y.0));
            let (w, h) = (f64::from(at.size.width.0), f64::from(at.size.height.0));
            Some(accesskit::Rect::new(
                x * scale,
                y * scale,
                (x + w) * scale,
                (y + h) * scale,
            ))
        };
        let id = |answer: usize| accesskit::NodeId(QUESTION.0 + 1 + answer as u64);
        let mut dialog = accesskit::Node::new(accesskit::Role::AlertDialog);
        dialog.set_label(&*prompt.title);
        if let Some(detail) = &prompt.detail {
            dialog.set_description(&**detail);
        }
        dialog.set_modal();
        dialog.set_children((0..prompt.answers.len()).map(id).collect::<Vec<_>>());
        if let Some(place) = place(0) {
            dialog.set_bounds(place);
        }
        let mut nodes = vec![(QUESTION, dialog)];
        for (index, answer) in prompt.answers.iter().enumerate() {
            let mut button = accesskit::Node::new(accesskit::Role::Button);
            button.set_label(&**answer);
            button.add_action(accesskit::Action::Click);
            button.add_action(accesskit::Action::Focus);
            if let Some(place) = place(index + 1) {
                button.set_bounds(place);
            }
            nodes.push((id(index), button));
        }
        Some((nodes, id(prompt.chosen)))
    }

    pub(crate) fn prompt_element(&mut self) -> Option<AnyElement> {
        let prompt = self.prompt.as_mut()?;
        prompt.places.clear();
        // Writes down where its container is.
        let place = || {
            let note = |bounds, window: &mut Window, _: &mut App| {
                if let Some(prompt) = &mut window.prompt {
                    prompt.places.push(bounds);
                }
            };
            canvas(note, |_, (), _, _| ())
                .absolute()
                .top_0()
                .left_0()
                .size_full()
        };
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
                .child(place())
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
            .child(place())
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
    fn assistive_technology_reads_and_answers_a_question() {
        use accesskit::{Action, Node, NodeId, Role, TreeId, TreeInfo, TreeUpdate};
        let mut app = App::new_app(crate::task::Tasks::new(|| ()).0);
        let mut window = Window::new(size(px(600.0), px(400.0)), 2.0);
        let mut root = Node::new(Role::Window);
        root.set_children([NodeId(1)]);
        let tree = |nodes| TreeUpdate {
            nodes,
            tree: Some(TreeInfo::new(NodeId(0))),
            tree_id: TreeId::ROOT,
            focus: NodeId(0),
        };
        let lone = Node::new(Role::Label);
        // The last one is not in the tree, as one that was there before.
        window.update_accessibility_tree(tree(vec![
            (NodeId(0), root),
            (NodeId(1), lone.clone()),
            (NodeId(2), lone),
        ]));
        let shown = |window: &Window| window.access.lock().unwrap().whole().unwrap();
        assert_eq!(shown(&window).nodes.len(), 2);
        struct Empty;
        impl crate::Render for Empty {
            fn render(&mut self, _: &mut Window, _: &mut crate::Context<Self>) -> impl IntoElement {
                div()
            }
        }
        window.root = Some(AnyView::from(app.new(|_| Empty)));
        let mut answer = window.prompt(PromptLevel::Info, "Save?", None, &["a", "b"], &mut app);
        window.access_updates.clear();
        window.draw(&mut app);
        let told = window.access_updates.pop().unwrap();
        assert!(told.nodes.len() == 4 && told.focus.0 == QUESTION.0 + 1);
        assert_eq!(shown(&window).nodes.len(), 5);
        // In pixels of the screen, inside the border, and one after the other.
        let place = |index: usize| told.nodes[index].1.bounds().unwrap();
        assert!(place(1).width() == 836.0 && place(2).x1 < place(3).x0);
        window.access.lock().unwrap().act(accesskit::ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node: NodeId(QUESTION.0 + 2),
            data: None,
        });
        window.follow_answer();
        assert_eq!(answer.try_recv(), Ok(Some(1)));
        window.draw(&mut app);
        let told = window.access_updates.pop().unwrap();
        assert!(told.nodes.len() == 1 && told.focus == NodeId(0));
    }

    #[test]
    fn a_question_is_answered_with_the_keyboard() {
        let mut app = App::new_app(crate::task::Tasks::new(|| ()).0);
        let mut window = Window::new(size(px(100.0), px(100.0)), 1.0);
        let ask = |window: &mut Window, app: &mut App| {
            window.prompt(PromptLevel::Warning, "?", None, &["a", "b"], app)
        };
        let mut answer = ask(&mut window, &mut app);
        for key in ["x", "left", "enter"] {
            window.prompt_key(key, false);
        }
        assert_eq!(answer.try_recv(), Ok(Some(0)));
        // A warning starts on its last answer, the one that loses nothing.
        let mut answer = ask(&mut window, &mut app);
        window.prompt_key("enter", false);
        assert_eq!(answer.try_recv(), Ok(Some(1)));
        let mut answer = ask(&mut window, &mut app);
        window.prompt_key("escape", false);
        assert!(answer.try_recv().is_err() && window.prompt.is_none());
    }
}
