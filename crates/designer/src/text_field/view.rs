//! Single-line input backed by the pure editing state.
use super::EditState;
use crate::theme::{Palette, metrics};
use designer_ui::{prelude::*, *};
use std::ops::Range;
type Commit = dyn Fn(String, &mut Window, &mut App) -> String;
/// Adjust a numeric field by a number of steps; returns the text to show.
type Nudge = dyn Fn(f64, bool, &mut Window, &mut App) -> Option<String>;

pub(crate) struct FieldView {
    pub(crate) focus: FocusHandle,
    state: EditState,
    palette: Palette,
    line: Option<ShapedLine>,
    bounds: Bounds<Pixels>,
    scroll: Pixels,
    commit: Box<Commit>,
    nudge: Option<Box<Nudge>>,
    /// Room kept at the left for a label drawn over the field.
    inset: f32,
    /// What Esc does besides forgetting what was typed.
    leave: Option<Leave>,
    /// Whether it looks like plain text until it has the focus.
    plain: bool,
    /// Whether what holds it draws its box.
    bare: bool,
}

type Leave = Box<dyn Fn(&mut Window, &mut App)>;

impl FieldView {
    pub(crate) fn new(
        value: String,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
        commit: impl Fn(String, &mut Window, &mut App) -> String + 'static,
    ) -> Self {
        let focus = cx.focus_handle();
        // Commit after the frame that reports the blur: a change notified
        // while the window is drawing is not painted until the next event.
        cx.on_blur(&focus, window, |_, window, cx| {
            let field = cx.entity();
            window.defer(cx, move |window, cx| {
                field.update(cx, |this, cx| this.accept(window, cx));
            });
        })
        .detach();
        // Typing over the notice that several layers differ replaces it.
        cx.on_focus(&focus, window, |this: &mut Self, _, cx| {
            if this.state.text == crate::strings::mixed() {
                this.select_all(cx);
            }
        })
        .detach();
        Self {
            focus,
            state: EditState::new(value),
            palette,
            line: None,
            bounds: Bounds::default(),
            scroll: px(0.),
            commit: Box::new(commit),
            nudge: None,
            inset: metrics::SPACE_S,
            leave: None,
            plain: false,
            bare: false,
        }
    }
    /// Let Up and Down adjust the value by one step (ten with Shift).
    pub(crate) fn with_nudge(
        mut self,
        nudge: impl Fn(f64, bool, &mut Window, &mut App) -> Option<String> + 'static,
    ) -> Self {
        self.nudge = Some(Box::new(nudge));
        self
    }
    /// Tell when Esc is pressed in it.
    pub(crate) fn with_leave(mut self, leave: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.leave = Some(Box::new(leave));
        self
    }
    /// Keep room at the left for a label.
    pub(crate) fn with_inset(mut self, inset: f32) -> Self {
        self.inset = inset;
        self
    }
    /// Look like plain text, as a title that can be edited.
    pub(crate) fn plain(mut self) -> Self {
        self.plain = true;
        self.inset = metrics::SPACE_XS;
        self
    }
    /// Leave the box around it to what holds it.
    pub(crate) fn bare(mut self) -> Self {
        self.bare = true;
        self
    }
    /// Replace all the text, as if it was typed.
    pub(crate) fn put(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.state.text != text {
            self.state.select_all();
            self.state.replace(None, text, false);
            cx.notify();
        }
    }
    /// Take the colors of the interface.
    pub(crate) fn recolor(&mut self, palette: Palette) {
        self.palette = palette;
    }
    pub(crate) fn accept(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.text != self.state.original {
            let value = self.state.commit();
            self.state = EditState::new((self.commit)(value, window, cx));
        }
    }
    /// Select the whole text, so typing replaces it.
    pub(crate) fn select_all(&mut self, cx: &mut Context<Self>) {
        self.state.select_all();
        cx.notify();
    }
    /// The text currently in the field, including uncommitted typing.
    pub(crate) fn text(&self) -> &str {
        self.state.text()
    }
    /// Whether the field holds typing that was not committed.
    pub(crate) fn is_pending(&self) -> bool {
        self.state.text != self.state.original
    }
    pub(crate) fn take_pending(&mut self) -> Option<String> {
        (self.state.text != self.state.original).then(|| self.state.commit())
    }
    pub(crate) fn sync(&mut self, value: String, palette: Palette) {
        self.palette = palette;
        // Typed text survives until it is committed or cancelled: the shell
        // renders once between losing focus and the blur notification, and
        // resetting an unfocused field here would drop the edit.
        if self.state.original != value {
            self.state = EditState::new(value);
        }
    }
    fn index(&self, point: Point<Pixels>) -> usize {
        self.line.as_ref().map_or(0, |line| {
            line.closest_index_for_x(point.x - self.bounds.left() + self.scroll)
        })
    }
}

impl Render for FieldView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let focus = self.focus.clone();
        let text = self.state.text.clone();
        let selection = self.state.selection();
        let caret = self.state.caret;
        let palette = self.palette;
        let focused = focus.is_focused(window);
        div()
            .id("text-field")
            .track_focus(&self.focus)
            .key_context("TextField")
            .border_1()
            .rounded(px(metrics::RADIUS_FIELD))
            .border_color(if focused && !self.bare {
                rgb(palette.focus_ring)
            } else {
                transparent_black().into()
            })
            .when(!self.bare && (!self.plain || focused), |this| {
                this.bg(rgb(palette.well))
            })
            .pl(px(self.inset))
            .pr(px(metrics::SPACE_XS))
            .h(px(metrics::ROW_HEIGHT))
            .w_full()
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    let entering = !this.focus.is_focused(window);
                    window.focus(&this.focus);
                    if entering && this.state.text == crate::strings::mixed() {
                        this.state.select_all();
                    } else {
                        let index = this.index(event.position);
                        this.state.caret = index;
                        if !event.modifiers.shift {
                            this.state.anchor = index;
                        }
                    }
                    this.state.unmark();
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let key = event.keystroke.key.as_str();
                let shift = event.keystroke.modifiers.shift;
                let ctrl = event.keystroke.modifiers.control;
                if key == "tab" {
                    return;
                }
                match key {
                    "enter" => this.accept(window, cx),
                    "up" | "down" if this.nudge.is_some() => {
                        this.accept(window, cx);
                        let delta = if key == "up" { 1.0 } else { -1.0 };
                        let nudge = this.nudge.as_ref().expect("checked above");
                        if let Some(text) = nudge(delta, shift, window, cx) {
                            this.state = EditState::new(text);
                        }
                    }
                    "escape" => {
                        this.state.cancel();
                        if let Some(leave) = &this.leave {
                            leave(window, cx);
                        }
                    }
                    "left" => this.state.move_caret(false, shift),
                    "right" => this.state.move_caret(true, shift),
                    "home" | "end" => {
                        this.state.caret = if key == "home" {
                            0
                        } else {
                            this.state.text.len()
                        };
                        if !shift {
                            this.state.anchor = this.state.caret;
                        }
                    }
                    "backspace" => this.state.delete(false),
                    "delete" => this.state.delete(true),
                    "a" if ctrl => this.state.select_all(),
                    "c" | "x" if ctrl => {
                        let selected = this.state.selection();
                        cx.write_to_clipboard(ClipboardItem::new_string(
                            this.state.text[selected].to_owned(),
                        ));
                        if key == "x" {
                            this.state.replace(None, "", false);
                        }
                    }
                    "v" if ctrl => {
                        if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                            this.state.replace(None, &text, false);
                        }
                    }
                    _ => return,
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .child(
                canvas(
                    move |bounds, window, cx| {
                        let style = window.text_style();
                        let line = window.text_system().shape_line(
                            text.clone().into(),
                            px(metrics::TEXT_M),
                            &[TextRun {
                                len: text.len(),
                                font: style.font(),
                                color: rgb(palette.text).into(),
                                background_color: None,
                                underline: None,
                                strikethrough: None,
                            }],
                            None,
                        );
                        let scroll = if focused {
                            (line.x_for_index(caret) - bounds.size.width + px(metrics::SPACE_S))
                                .max(px(0.))
                        } else {
                            px(0.)
                        };
                        entity.update(cx, |this, _| {
                            this.line = Some(line.clone());
                            this.bounds = bounds;
                            this.scroll = scroll;
                        });
                        (line, entity, focus, scroll)
                    },
                    move |bounds, (line, entity, focus, scroll), window, cx| {
                        if focused {
                            let x = line.x_for_index(selection.start) - scroll;
                            let end = line.x_for_index(selection.end) - scroll;
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(bounds.left() + x, bounds.top()),
                                    size(end - x, bounds.size.height),
                                ),
                                rgb(palette.selected_soft),
                            ));
                            let x = line.x_for_index(caret) - scroll;
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(bounds.left() + x, bounds.top()),
                                    size(px(1.), bounds.size.height),
                                ),
                                rgb(palette.text),
                            ));
                        }
                        let _ = line.paint(
                            point(bounds.left() - scroll, bounds.top()),
                            px(metrics::ROW_HEIGHT),
                            window,
                            cx,
                        );
                        window.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx);
                    },
                )
                .size_full(),
            )
    }
}

impl EntityInputHandler for FieldView {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let start = self.state.byte_offset(range.start);
        let end = self.state.byte_offset(range.end).max(start);
        *adjusted = Some(
            self.state.text[..start].encode_utf16().count()
                ..self.state.text[..end].encode_utf16().count(),
        );
        Some(self.state.text[start..end].into())
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.state.selection_utf16(),
            reversed: self.state.caret < self.state.anchor,
        })
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.state.marked_utf16()
    }
    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.state.unmark();
        cx.notify();
    }
    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.replace(range, text, false);
        cx.notify();
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.replace(range, text, true);
        if let (Some(mark), Some(selected)) = (self.state.marked_utf16(), selected) {
            self.state.anchor = self.state.byte_offset(mark.start + selected.start);
            self.state.caret = self.state.byte_offset(mark.start + selected.end);
        }
        cx.notify();
    }
    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let line = self.line.as_ref()?;
        let x = line.x_for_index(self.state.byte_offset(range.start)) - self.scroll;
        let end = line.x_for_index(self.state.byte_offset(range.end)) - self.scroll;
        Some(Bounds::new(
            point(bounds.left() + x, bounds.top()),
            size(end - x, bounds.size.height),
        ))
    }
    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.state.text[..self.index(point)].encode_utf16().count())
    }
}
