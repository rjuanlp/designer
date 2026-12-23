//! Window-independent single-line editing with UTF-16 platform ranges.

use std::ops::Range;

// The path is written so the probe of `designer-ui` can use this file too.
#[cfg(windows)]
#[path = "text_field/view.rs"]
pub(crate) mod view;

/// Editable text and a reversible editing session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditState {
    text: String,
    original: String,
    anchor: usize,
    caret: usize,
    marked: Option<Range<usize>>,
    multiline: bool,
}

impl EditState {
    /// Begin editing with the caret at the end. Offsets are UTF-8 internally.
    pub fn new(text: String) -> Self {
        let caret = text.len();
        Self {
            original: text.clone(),
            text,
            anchor: caret,
            caret,
            marked: None,
            multiline: false,
        }
    }

    /// Begin editing text that may span several lines, caret at the end.
    pub fn multiline(text: String) -> Self {
        Self {
            multiline: true,
            ..Self::new(text)
        }
    }

    /// Caret position in UTF-8 bytes.
    pub fn caret(&self) -> usize {
        self.caret
    }

    /// Whether the composition or selection is in progress.
    pub fn is_composing(&self) -> bool {
        self.marked.is_some()
    }

    /// Put the caret at a byte offset (snapped to a character boundary),
    /// optionally extending the selection.
    pub fn set_caret(&mut self, index: usize, extend: bool) {
        self.unmark();
        let mut index = index.min(self.text.len());
        while !self.text.is_char_boundary(index) {
            index -= 1;
        }
        self.caret = index;
        if !extend {
            self.anchor = index;
        }
    }

    /// Move to the start or end of the current line.
    pub fn line_edge(&mut self, end: bool, extend: bool) {
        let index = if end {
            self.text[self.caret..]
                .find('\n')
                .map_or(self.text.len(), |i| self.caret + i)
        } else {
            self.text[..self.caret].rfind('\n').map_or(0, |i| i + 1)
        };
        self.set_caret(index, extend);
    }

    /// Insert a line break in multi-line text.
    pub fn newline(&mut self) {
        if self.multiline {
            self.replace(None, "\n", false);
        }
    }

    /// Current text, including any in-progress composition.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Selection in UTF-8 bytes, always on character boundaries.
    pub fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    /// Selection in the UTF-16 offsets used by GPUI's input handler.
    pub fn selection_utf16(&self) -> Range<usize> {
        let range = self.selection();
        self.text[..range.start].encode_utf16().count()
            ..self.text[..range.end].encode_utf16().count()
    }

    /// Marked composition range in UTF-16 offsets.
    pub fn marked_utf16(&self) -> Option<Range<usize>> {
        self.marked.as_ref().map(|range| {
            self.text[..range.start].encode_utf16().count()
                ..self.text[..range.end].encode_utf16().count()
        })
    }

    fn byte_offset(&self, offset: usize) -> usize {
        let mut units = 0;
        for (byte, ch) in self.text.char_indices() {
            if units + ch.len_utf16() > offset {
                return byte;
            }
            units += ch.len_utf16();
        }
        self.text.len()
    }

    /// Replace a platform range, or the composition/selection when absent.
    /// Newlines are ignored unless the state is multi-line.
    pub fn replace(&mut self, range: Option<Range<usize>>, text: &str, composing: bool) {
        let range = range
            .map(|range| {
                let a = self.byte_offset(range.start);
                let b = self.byte_offset(range.end);
                a.min(b)..a.max(b)
            })
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selection());
        let multiline = self.multiline;
        let text: String = text
            .replace("\r\n", "\n")
            .chars()
            .filter(|ch| !ch.is_control() || (multiline && *ch == '\n'))
            .collect();
        self.text.replace_range(range.clone(), &text);
        self.caret = range.start + text.len();
        self.anchor = self.caret;
        self.marked = composing.then_some(range.start..self.caret);
    }

    /// End composition without changing its text.
    pub fn unmark(&mut self) {
        self.marked = None;
    }

    /// Select all current text.
    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.text.len();
        self.unmark();
    }

    /// Move by one Unicode scalar, optionally extending the selection.
    pub fn move_caret(&mut self, right: bool, extend: bool) {
        self.unmark();
        let selection = self.selection();
        self.caret = if !extend && !selection.is_empty() {
            if right {
                selection.end
            } else {
                selection.start
            }
        } else if right {
            self.text[self.caret..]
                .chars()
                .next()
                .map_or(self.caret, |ch| self.caret + ch.len_utf8())
        } else {
            self.text[..self.caret]
                .char_indices()
                .next_back()
                .map_or(0, |(byte, _)| byte)
        };
        if !extend {
            self.anchor = self.caret;
        }
    }

    /// Delete the selection or the adjacent character.
    pub fn delete(&mut self, forward: bool) {
        if self.selection().is_empty() {
            self.move_caret(forward, true);
        }
        self.unmark();
        self.replace(None, "", false);
    }

    /// Accept the current value as the next cancellation baseline.
    pub fn commit(&mut self) -> String {
        self.unmark();
        self.original = self.text.clone();
        self.text.clone()
    }

    /// Restore the most recently committed value.
    pub fn cancel(&mut self) {
        let multiline = self.multiline;
        *self = Self::new(self.original.clone());
        self.multiline = multiline;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dead_keys_replace_marked_text_and_cancel_restores_baseline() {
        let mut state = EditState::new("Espa".into());
        state.replace(None, "~", true);
        assert_eq!(state.marked_utf16(), Some(4..5));
        state.replace(None, "ñ", false);
        state.replace(None, "a", false);
        assert_eq!(state.text(), "España");
        assert_eq!(state.commit(), "España");
        state.select_all();
        state.replace(None, "otro", false);
        state.cancel();
        assert_eq!(state.text(), "España");
    }

    #[test]
    fn movement_selection_and_deletion_preserve_unicode_boundaries() {
        let mut state = EditState::new("á😀z".into());
        state.move_caret(false, false);
        state.move_caret(false, true);
        assert_eq!(state.selection_utf16(), 1..3);
        state.delete(false);
        assert_eq!(state.text(), "áz");
        state.delete(true);
        state.delete(false);
        state.delete(false);
        assert_eq!(state.text(), "");
    }

    #[test]
    fn multiline_text_keeps_newlines_and_moves_by_line() {
        let mut state = EditState::multiline("uno".into());
        state.newline();
        state.replace(None, "dos\r\ntres", false);
        assert_eq!(state.text(), "uno\ndos\ntres");
        state.line_edge(false, false);
        assert_eq!(state.caret(), 8);
        state.line_edge(true, true);
        assert_eq!(state.selection(), 8..12);
        state.set_caret(5, false);
        state.line_edge(false, false);
        assert_eq!(state.caret(), 4);
        state.set_caret(1, false);
        state.replace(None, "~", true);
        assert!(state.is_composing());
        state.replace(None, "ñ", false);
        assert_eq!(state.text(), "uñno\ndos\ntres");
        // A single-line state still drops line breaks.
        let mut single = EditState::new("a".into());
        single.newline();
        single.replace(None, "b\nc", false);
        assert_eq!(single.text(), "abc");
        state.cancel();
        assert_eq!(state.text(), "uno");
        state.newline();
        assert_eq!(state.text(), "uno\n");
    }

    #[test]
    fn platform_ranges_are_clamped_without_splitting_surrogate_pairs() {
        let mut state = EditState::new("a😀b".into());
        state.replace(Some(2..usize::MAX), "é\r\n", true);
        assert_eq!(state.text(), "aé");
        assert_eq!(state.marked_utf16(), Some(1..2));
        state.replace(None, "è", false);
        assert_eq!(state.text(), "aè");
        assert_eq!(state.marked_utf16(), None);
    }
}
