//! Typing text layers directly on the canvas.
//!
//! While a text is being edited the canvas shows a preview document with the
//! text typed so far, drawn by the same renderer as committed text, plus the
//! caret and selection from the same layout. Ending the edit commits one
//! transaction.
use super::*;
use crate::text_edit::{self, TextEdit};
use designer_render::{document::CanvasOverlay, text};
use designer_ui::{ClipboardItem, ElementInputHandler, EntityInputHandler, UTF16Selection};
use std::ops::Range;

/// Caret width in document units before the one-pixel minimum.
const CARET_WIDTH: f64 = 1.0;

impl Shell {
    /// Whether a text is being typed on the canvas.
    pub(super) fn editing_text(&self) -> bool {
        self.text_edit.is_some()
    }

    /// Whether the text being typed is a new one. It is not in the document
    /// until the edit ends, so nothing there can be changed for it.
    pub(super) fn typing_new_text(&self) -> bool {
        self.text_edit
            .as_ref()
            .is_some_and(|edit| edit.node.is_none())
    }

    /// Before the panels change something: the text typed so far becomes a
    /// layer like any other. A new one still empty waits for its first
    /// letter, and [`Self::edit_draft`] changes it meanwhile.
    pub(super) fn settle_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let empty = |edit: &TextEdit| edit.node.is_none() && edit.state.text().trim().is_empty();
        if self.text_edit.as_ref().is_some_and(|edit| !empty(edit)) {
            self.finish_text_edit(Some(window), cx);
        }
    }

    /// Keep the keyboard on the text being typed when nothing else has it.
    pub(super) fn keep_text_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        let idle = window
            .focused(cx)
            .is_none_or(|focused| focused == self.focus);
        if self.editing_text() && idle {
            window.focus(&self.text_focus);
        }
    }

    /// Change the new text being typed. Returns nothing if there is none,
    /// so the change belongs to the document.
    pub(super) fn edit_draft(
        &mut self,
        change: impl FnOnce(&Page, NodeId) -> Result<Operation, ()>,
        cx: &mut Context<Self>,
    ) -> Option<Result<(), ()>> {
        let edit = self.text_edit.as_mut().filter(|edit| edit.node.is_none())?;
        let id = NodeId(self.session.document().next_node_id);
        let result = self
            .preview
            .as_ref()
            .ok_or(())
            .and_then(|shown| edit.change(shown, self.page, id, change));
        self.refresh_text(cx);
        Some(result)
    }

    /// Show the text typed so far on the canvas.
    pub(super) fn refresh_text(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = &self.text_edit else {
            return;
        };
        let preview = {
            let mut ctx = self.text_ctx.borrow_mut();
            edit.preview(
                self.session.document(),
                self.page,
                |content, style, width| text::measure(&mut ctx, content, style, width),
            )
        };
        match preview {
            Some((document, id)) => {
                self.preview = Some(document);
                self.selection = Some(id);
            }
            None => self.preview = None,
        }
        self.redraw(cx);
    }

    pub(super) fn start_text_edit(
        &mut self,
        edit: TextEdit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.discard_paths();
        self.drag = None;
        self.status = None;
        self.text_edit = Some(edit);
        window.focus(&self.text_focus);
        self.refresh_text(cx);
    }

    /// Start editing an existing text layer. Returns whether it started.
    pub(super) fn edit_text_node(
        &mut self,
        id: NodeId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(page) = self.session.document().page(self.page) else {
            return false;
        };
        if !crate::inspector::editable(&page.nodes, id) {
            return false;
        }
        let Some(edit) =
            (page.placement(id)).and_then(|place| TextEdit::existing(page, id, place.area))
        else {
            return false;
        };
        self.start_text_edit(edit, window, cx);
        true
    }

    /// Commit the text being typed as one transaction. Returns whether an
    /// edit was in progress.
    pub(super) fn finish_text_edit(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(edit) = self.text_edit.take() else {
            return false;
        };
        self.preview = None;
        let new_id = NodeId(self.session.document().next_node_id);
        match edit.commit_operations(self.page) {
            Some(operations) => match self.session.apply(&operations) {
                Ok(_) => {
                    self.selection = match (edit.node, &operations[..]) {
                        (_, [Operation::DeleteNode { .. }]) => None,
                        (None, _) => Some(new_id),
                        (Some(id), _) => Some(id),
                    }
                }
                Err(error) => self.status = Some(strings::change_failed(&error).into()),
            },
            None if edit.node.is_none() => self.selection = None,
            None => {}
        }
        self.tool = Tool::Move;
        if let Some(window) = window {
            window.focus(&self.focus);
        }
        self.redraw(cx);
        true
    }

    /// The corner of the text being typed, as if it were straight, and how it
    /// turns.
    fn text_place(&self, edit: &TextEdit) -> ((f64, f64), designer_core::Turn) {
        let place = (self.selection).and_then(|id| self.current_page()?.placement(id));
        match place.filter(|place| place.angle != 0.0) {
            Some(place) => ((place.area.x, place.area.y), place.turn()),
            None => (edit.origin(), designer_core::Turn::NONE),
        }
    }

    /// Caret and selection of the text being typed.
    pub(super) fn text_overlay(&self, overlay: &mut CanvasOverlay) {
        let Some(edit) = &self.text_edit else {
            return;
        };
        let ((x, y), turn) = self.text_place(edit);
        overlay.turn = turn;
        let width = edit.layout_width();
        let content = edit.state.text();
        let mut ctx = self.text_ctx.borrow_mut();
        let selection = edit.state.selection();
        if selection.is_empty() {
            let caret = text::caret(
                &mut ctx,
                content,
                &edit.style,
                width,
                edit.state.caret(),
                CARET_WIDTH,
            );
            overlay.text_caret = Some(caret.translated(x, y));
        } else {
            overlay.text_selection =
                text::selection(&mut ctx, content, &edit.style, width, selection)
                    .into_iter()
                    .map(|r| r.translated(x, y))
                    .collect();
        }
    }

    /// Handle a press on the canvas while typing: inside the text it moves
    /// the caret, outside it ends the edit. Returns whether it was handled.
    pub(super) fn text_mouse_down(
        &mut self,
        point: (f64, f64),
        extend: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(edit) = &self.text_edit else {
            return false;
        };
        let ((x, y), turn) = self.text_place(edit);
        let shown = (self.selection).and_then(|id| self.current_page()?.placement(id));
        let inside = shown.is_some_and(|place| place.contains(point));
        let point = turn.undo().apply(point);
        if !inside {
            return self.finish_text_edit(Some(window), cx);
        }
        let index = {
            let mut ctx = self.text_ctx.borrow_mut();
            text::index_at(
                &mut ctx,
                edit.state.text(),
                &edit.style,
                edit.layout_width(),
                point.0 - x,
                point.1 - y,
            )
        };
        if let Some(edit) = &mut self.text_edit {
            edit.state.set_caret(index, extend);
        }
        window.focus(&self.text_focus);
        self.redraw(cx);
        true
    }

    /// Move the caret one visual line up or down.
    fn text_vertical(&mut self, down: bool, extend: bool) {
        let Some(edit) = &mut self.text_edit else {
            return;
        };
        let mut ctx = self.text_ctx.borrow_mut();
        let width = edit.layout_width();
        let caret = text::caret(
            &mut ctx,
            edit.state.text(),
            &edit.style,
            width,
            edit.state.caret(),
            CARET_WIDTH,
        );
        let y = if down {
            caret.y + caret.height * 1.5
        } else {
            caret.y - caret.height * 0.5
        };
        let index = if y < 0.0 {
            0
        } else {
            text::index_at(&mut ctx, edit.state.text(), &edit.style, width, caret.x, y)
        };
        edit.state.set_caret(index, extend);
    }

    /// Keys while typing on the canvas. Characters arrive through the input
    /// handler instead.
    pub(super) fn text_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(edit) = &mut self.text_edit else {
            return;
        };
        let key = event.keystroke.key.as_str();
        let shift = event.keystroke.modifiers.shift;
        let ctrl = event.keystroke.modifiers.control;
        match key {
            "escape" => {
                self.finish_text_edit(Some(window), cx);
                cx.stop_propagation();
                return;
            }
            "enter" if ctrl => {
                self.finish_text_edit(Some(window), cx);
                cx.stop_propagation();
                return;
            }
            "enter" => edit.state.newline(),
            "left" => edit.state.move_caret(false, shift),
            "right" => edit.state.move_caret(true, shift),
            "home" | "end" => edit.state.line_edge(key == "end", shift),
            "backspace" => edit.state.delete(false),
            "delete" => edit.state.delete(true),
            "a" if ctrl => edit.state.select_all(),
            "c" | "x" if ctrl => {
                let selected = edit.state.selection();
                cx.write_to_clipboard(ClipboardItem::new_string(
                    edit.state.text()[selected].to_owned(),
                ));
                if key == "x" {
                    edit.state.replace(None, "", false);
                }
            }
            "v" if ctrl => {
                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    edit.state.replace(None, &text, false);
                }
            }
            "up" | "down" => self.text_vertical(key == "down", shift),
            _ => return,
        }
        cx.stop_propagation();
        self.refresh_text(cx);
    }

    /// Register the platform text input while typing, so typed characters,
    /// dead keys and IME composition reach the text.
    pub(super) fn register_text_input(
        entity: designer_ui::Entity<Self>,
        focus: &FocusHandle,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.handle_input(focus, ElementInputHandler::new(bounds, entity), cx);
    }
}

impl EntityInputHandler for Shell {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let state = &self.text_edit.as_ref()?.state;
        let text = state.text();
        let start = utf16_to_byte(text, range.start);
        let end = utf16_to_byte(text, range.end).max(start);
        *adjusted = Some(text[..start].encode_utf16().count()..text[..end].encode_utf16().count());
        Some(text[start..end].into())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let state = &self.text_edit.as_ref()?.state;
        Some(UTF16Selection {
            range: state.selection_utf16(),
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.text_edit.as_ref()?.state.marked_utf16()
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(edit) = &mut self.text_edit {
            edit.state.unmark();
            self.refresh_text(cx);
        }
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(edit) = &mut self.text_edit {
            edit.state.replace(range, text, false);
            self.refresh_text(cx);
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(edit) = &mut self.text_edit {
            edit.state.replace(range, text, true);
            self.refresh_text(cx);
        }
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        // The IME window opens next to the caret.
        let mut overlay = CanvasOverlay::default();
        self.text_overlay(&mut overlay);
        let caret = overlay
            .text_caret
            .or_else(|| overlay.text_selection.last().copied())?;
        let caret = overlay.turn.around(caret);
        let canvas = self.canvas.borrow();
        let (x0, y0) = canvas.window_point(caret.x, caret.y)?;
        let (x1, y1) = canvas.window_point(caret.x + caret.width, caret.y + caret.height)?;
        Some(Bounds::new(
            designer_ui::point(px(x0), px(y0)),
            designer_ui::size(px((x1 - x0).max(1.0)), px((y1 - y0).max(1.0))),
        ))
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let state = &self.text_edit.as_ref()?.state;
        Some(state.text()[..state.caret()].encode_utf16().count())
    }
}

fn utf16_to_byte(text: &str, offset: usize) -> usize {
    let mut units = 0;
    for (byte, ch) in text.char_indices() {
        if units + ch.len_utf16() > offset {
            return byte;
        }
        units += ch.len_utf16();
    }
    text.len()
}

/// Where a press-and-release with the text tool puts a new text: a click
/// makes auto-width text at the press, a horizontal drag of at least four
/// units makes wrapping text as wide as the drag.
pub(super) fn text_placement(start: (f64, f64), end: (f64, f64)) -> ((f64, f64), Option<f64>) {
    let width = (end.0 - start.0).abs();
    if width >= 4.0 {
        (
            (start.0.min(end.0), start.1.min(end.1)),
            Some(width.round()),
        )
    } else {
        (start, None)
    }
}

pub(super) use text_edit::frame_at;
