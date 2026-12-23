//! Long lists of rows of the same height, of which only those in view exist.

use std::{cell::RefCell, ops::Range, rc::Rc};

use crate::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, Hitbox, InspectorElementId,
    InteractiveElement, IntoElement, LayoutId, Pixels, ScrollWheelEvent, StyleRefinement, Styled,
    Window, div::Interactivity, point, px, size,
};

/// Where a row ends up when the list moves to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollStrategy {
    /// At the top.
    Top,
    /// In the middle.
    Center,
}

#[derive(Default)]
struct Scroll {
    /// How far the first row is above the top.
    offset: f32,
    wanted: Option<(usize, ScrollStrategy)>,
}

/// Moves a list from outside.
#[derive(Clone, Default)]
pub struct UniformListScrollHandle(Rc<RefCell<Scroll>>);

impl UniformListScrollHandle {
    /// A handle for a new list.
    pub fn new() -> Self {
        Self::default()
    }
    /// Show a row, moving only if it is out of view.
    pub fn scroll_to_item(&self, index: usize, strategy: ScrollStrategy) {
        self.0.borrow_mut().wanted = Some((index, strategy));
    }
}

type Rows = Box<dyn Fn(Range<usize>, &mut Window, &mut App) -> Vec<AnyElement>>;

/// A long list of rows of the same height.
pub struct UniformList {
    count: usize,
    rows: Rows,
    interactivity: Interactivity,
    scroll: Option<UniformListScrollHandle>,
}

/// A long list of rows of the same height. The function makes those asked.
pub fn uniform_list<R: IntoElement>(
    id: impl Into<ElementId>,
    count: usize,
    rows: impl Fn(Range<usize>, &mut Window, &mut App) -> Vec<R> + 'static,
) -> UniformList {
    let mut interactivity = Interactivity::default();
    interactivity.id = Some(id.into());
    interactivity.style.layout.overflow.y = taffy::Overflow::Scroll;
    UniformList {
        count,
        rows: Box::new(move |range, window, cx| {
            rows(range, window, cx)
                .into_iter()
                .map(IntoElement::into_any_element)
                .collect()
        }),
        interactivity,
        scroll: None,
    }
}

impl UniformList {
    /// Move it from outside.
    pub fn track_scroll(mut self, handle: UniformListScrollHandle) -> Self {
        self.scroll = Some(handle);
        self
    }
}

impl Styled for UniformList {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.interactivity.style
    }
}
impl InteractiveElement for UniformList {
    fn interactivity(&mut self) -> &mut Interactivity {
        &mut self.interactivity
    }
}
impl IntoElement for UniformList {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

/// The offset after a wish to show a row, and the rows in view.
fn place(scroll: &mut Scroll, count: usize, row: f32, height: f32) -> Range<usize> {
    if count == 0 || row <= 0.0 {
        return 0..0;
    }
    if let Some((index, strategy)) = scroll.wanted.take() {
        let top = index.min(count - 1) as f32 * row;
        if top < scroll.offset || top + row > scroll.offset + height {
            scroll.offset = match strategy {
                // Coming from above, the row stops at the bottom.
                ScrollStrategy::Top if top > scroll.offset => top + row - height,
                ScrollStrategy::Top => top,
                ScrollStrategy::Center => top - (height - row) / 2.0,
            };
        }
    }
    let most = (count as f32 * row - height).max(0.0);
    scroll.offset = scroll.offset.clamp(0.0, most);
    let first = (scroll.offset / row).floor() as usize;
    let last = ((scroll.offset + height) / row).ceil() as usize;
    first..last.min(count)
}

/// What a list prepared to draw.
pub struct ListState {
    hitbox: Option<Hitbox>,
    rows: Vec<AnyElement>,
    scroll: UniformListScrollHandle,
}

impl Element for UniformList {
    type RequestLayoutState = ();
    type PrepaintState = ListState;

    fn id(&self) -> Option<ElementId> {
        self.interactivity.id.clone()
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, ()) {
        let layout = self.interactivity.style.layout.clone();
        (window.request_layout(layout, &[]), ())
    }
    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> ListState {
        let hitbox = self.interactivity.prepaint(bounds, window);
        let scroll = self.scroll.clone().unwrap_or_else(|| {
            window.with_element_state(id.expect("a list has a name"), |state, _| {
                let state: UniformListScrollHandle = state.unwrap_or_default();
                (state.clone(), state)
            })
        });
        let width = bounds.size.width;
        let text = self.interactivity.style.text.clone();
        let rows = window.with_text_refinement(&text, |window| {
            let mut sample = match self.count {
                0 => Vec::new(),
                _ => (self.rows)(0..1, window, cx),
            };
            let row = sample.first_mut().map_or(px(0.0), |row| {
                row.layout_as_root(size(Some(width), None), window, cx)
                    .height
            });
            let (range, offset) = {
                let scroll = &mut *scroll.0.borrow_mut();
                let range = place(scroll, self.count, row.0, bounds.size.height.0);
                (range, scroll.offset)
            };
            let first = range.start;
            let mut rows = (self.rows)(range, window, cx);
            window.with_mask(Some(bounds), |window| {
                for (index, element) in rows.iter_mut().enumerate() {
                    element.layout_as_root(size(Some(width), Some(row)), window, cx);
                    let top = (first + index) as f32 * row.0 - offset;
                    let origin = point(bounds.origin.x, bounds.origin.y + px(top));
                    element.prepaint_at(origin, window, cx);
                }
            });
            rows
        });
        ListState {
            hitbox,
            rows,
            scroll,
        }
    }
    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        state: &mut ListState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (scroll, hitbox) = (state.scroll.clone(), state.hitbox.clone());
        let line = window.text_style().line_height();
        window.on_mouse_event(move |event: &ScrollWheelEvent, phase, window, cx| {
            let over = match &hitbox {
                Some(hitbox) => hitbox.is_hovered(window),
                None => bounds.contains(&event.position),
            };
            if phase.bubble() && over {
                scroll.0.borrow_mut().offset -= event.delta.pixel_delta(line).y.0;
                cx.stop_propagation();
                window.refresh();
            }
        });
        let rows = &mut state.rows;
        self.interactivity.paint(
            id,
            bounds,
            state.hitbox.as_ref(),
            window,
            cx,
            |window, cx| {
                for row in rows {
                    row.paint(window, cx);
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_rows_in_view_are_made_and_the_ends_hold() {
        let mut scroll = Scroll::default();
        assert_eq!(place(&mut scroll, 0, 28.0, 100.0), 0..0);
        assert_eq!(place(&mut scroll, 10_000, 28.0, 100.0), 0..4);
        scroll.offset = 14.0;
        assert_eq!(place(&mut scroll, 10_000, 28.0, 100.0), 0..5);
        scroll.offset = 1e9;
        assert_eq!(place(&mut scroll, 10_000, 28.0, 112.0), 9_996..10_000);
        scroll.offset = -5.0;
        assert_eq!(place(&mut scroll, 2, 28.0, 100.0), 0..2);
        assert_eq!(scroll.offset, 0.0);
    }

    #[test]
    fn a_wanted_row_comes_into_view_without_moving_more_than_needed() {
        let mut scroll = Scroll {
            wanted: Some((2, ScrollStrategy::Top)),
            ..Scroll::default()
        };
        place(&mut scroll, 100, 10.0, 50.0);
        assert_eq!(scroll.offset, 0.0);
        scroll.wanted = Some((9, ScrollStrategy::Top));
        place(&mut scroll, 100, 10.0, 50.0);
        assert_eq!(scroll.offset, 50.0);
        scroll.wanted = Some((3, ScrollStrategy::Top));
        place(&mut scroll, 100, 10.0, 50.0);
        assert_eq!(scroll.offset, 30.0);
        scroll.wanted = Some((50, ScrollStrategy::Center));
        place(&mut scroll, 100, 10.0, 50.0);
        assert_eq!(scroll.offset, 480.0);
    }
}
