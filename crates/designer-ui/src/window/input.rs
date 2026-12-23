//! Writing text, also with input methods.

use super::*;

/// The selected text, in the units of the platform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UTF16Selection {
    /// What is selected.
    pub range: Range<usize>,
    /// Whether the caret is at its start.
    pub reversed: bool,
}

/// An entity that the user can write in. Ranges count UTF-16 units.
pub trait EntityInputHandler: 'static + Sized {
    /// Part of the text, and the range it really is.
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<String>;
    /// What is selected.
    fn selected_text_range(
        &mut self,
        ignore_disabled_input: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<UTF16Selection>;
    /// What is being composed.
    fn marked_text_range(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Range<usize>>;
    /// End the composition, leaving its text.
    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>);
    /// Write a text over a range, the composition or the selection.
    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    /// The same, with a text that is still being composed.
    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    /// Where a range is.
    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        element_bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>>;
    /// The character under a point.
    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<usize>;
}

/// Connects the area of an element with the entity that is written in.
pub struct ElementInputHandler<V> {
    entity: Entity<V>,
    bounds: Bounds<Pixels>,
}

impl<V: 'static> ElementInputHandler<V> {
    /// For an area and its entity.
    pub fn new(bounds: Bounds<Pixels>, entity: Entity<V>) -> Self {
        Self { entity, bounds }
    }
}

/// What the platform does with a field, whatever its type.
pub(crate) trait InputHandler {
    fn write(&mut self, text: &str, window: &mut Window, cx: &mut App);
    fn compose(
        &mut self,
        text: &str,
        caret: Option<(usize, usize)>,
        window: &mut Window,
        cx: &mut App,
    );
    fn caret(&mut self, window: &mut Window, cx: &mut App) -> Option<Bounds<Pixels>>;
}

impl<V: EntityInputHandler> InputHandler for ElementInputHandler<V> {
    fn write(&mut self, text: &str, window: &mut Window, cx: &mut App) {
        cx.update_entity(&self.entity, |this, cx| {
            this.replace_text_in_range(None, text, window, cx);
        });
    }
    fn compose(
        &mut self,
        text: &str,
        caret: Option<(usize, usize)>,
        window: &mut Window,
        cx: &mut App,
    ) {
        cx.update_entity(&self.entity, |this, cx| {
            // Composing ends with an empty text, even if nothing began.
            if text.is_empty() && this.marked_text_range(window, cx).is_none() {
                return;
            }
            let units = |byte: usize| text.get(..byte).unwrap_or(text).encode_utf16().count();
            let caret = caret.map(|(start, end)| units(start)..units(end));
            this.replace_and_mark_text_in_range(None, text, caret, window, cx);
            if text.is_empty() {
                this.unmark_text(window, cx);
            }
        });
    }
    fn caret(&mut self, window: &mut Window, cx: &mut App) -> Option<Bounds<Pixels>> {
        let area = self.bounds;
        cx.update_entity(&self.entity, |this, cx| {
            let selection = this.selected_text_range(true, window, cx)?;
            this.bounds_for_range(selection.range, area, window, cx)
        })
    }
}

impl Window {
    pub(super) fn write(&mut self, event: &KeyDownEvent, cx: &mut App) {
        let keys = event.keystroke.modifiers;
        // Control with Alt is AltGr, which writes.
        if cx.propagate
            && keys.control == keys.alt
            && !keys.platform
            && let Some(text) = &event.keystroke.key_char
        {
            self.with_input(|input, window| input.write(text, window, cx));
        }
    }

    /// Send what the user writes to the element with the focus.
    pub fn handle_input<V: EntityInputHandler>(
        &mut self,
        focus: &FocusHandle,
        handler: ElementInputHandler<V>,
        _cx: &App,
    ) {
        if focus.is_focused(self) {
            self.next.input = Some(Box::new(handler));
        }
    }
    pub(crate) fn takes_input(&self) -> bool {
        self.shown.input.is_some()
    }
    pub(crate) fn with_input<R>(
        &mut self,
        f: impl FnOnce(&mut dyn InputHandler, &mut Self) -> R,
    ) -> Option<R> {
        let mut input = self.shown.input.take_if(|_| self.prompt.is_none())?;
        let result = f(&mut *input, self);
        self.shown.input = Some(input);
        Some(result)
    }
}
