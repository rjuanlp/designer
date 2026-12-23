//! Long lists of rows of the same height, of which only those in view exist.

use std::{cell::RefCell, ops::Range, rc::Rc};

use crate::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, Hitbox, InspectorElementId,
    InteractiveElement, IntoElement, LayoutId, Pixels, ScrollHandle, ScrollWheelEvent, Size,
    StyleRefinement, Styled, Window, div::Interactivity, point, px, size,
};

/// Where a row ends up when the list moves to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollStrategy {
    /// At the top.
    Top,
    /// In the middle.
    Center,
}

/// The measures of a list in its last frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct ItemSize {
    /// A row.
    pub item: Size<Pixels>,
    /// All of them.
    pub contents: Size<Pixels>,
}

/// Where a list is.
#[derive(Clone, Debug, Default)]
pub struct UniformListScrollState {
    /// Its place and how far it moved.
    pub base_handle: ScrollHandle,
    /// Its measures, once it was drawn.
    pub last_item_size: Option<ItemSize>,
    wanted: Option<(usize, ScrollStrategy)>,
}

/// Moves a list from outside.
#[derive(Clone, Debug, Default)]
pub struct UniformListScrollHandle(pub Rc<RefCell<UniformListScrollState>>);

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

/// How far the first row is above the top, after a wish to show a row.
fn place(
    offset: f32,
    wanted: Option<(usize, ScrollStrategy)>,
    count: usize,
    row: f32,
    height: f32,
) -> f32 {
    let mut offset = offset;
    if let (Some((index, strategy)), true) = (wanted, count > 0) {
        let top = index.min(count - 1) as f32 * row;
        if top < offset || top + row > offset + height {
            offset = match strategy {
                // Coming from above, the row stops at the bottom.
                ScrollStrategy::Top if top > offset => top + row - height,
                ScrollStrategy::Top => top,
                ScrollStrategy::Center => top - (height - row) / 2.0,
            };
        }
    }
    let most = (count as f32 * row - height).max(0.0);
    offset.clamp(0.0, most)
}

/// The rows in view.
fn seen(offset: f32, count: usize, row: f32, height: f32) -> Range<usize> {
    if count == 0 || row <= 0.0 {
        return 0..0;
    }
    let first = (offset / row).floor() as usize;
    let last = ((offset + height) / row).ceil() as usize;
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
        (window.add_layout(layout, &[]), ())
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
                let (height, wanted) = (bounds.size.height.0, scroll.wanted.take());
                let list = &scroll.base_handle;
                let offset = place(-list.offset().y.0, wanted, self.count, row.0, height);
                let contents = size(width, row * self.count as f32);
                list.set_offset(point(px(0.0), px(-offset)));
                list.measure(bounds, contents, Vec::new());
                scroll.last_item_size = Some(ItemSize {
                    item: size(width, row),
                    contents,
                });
                (seen(offset, self.count, row.0, height), offset)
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
                let by = point(px(0.0), event.delta.pixel_delta(line).y);
                if scroll.0.borrow().base_handle.scroll_by(by) {
                    window.refresh();
                }
                cx.stop_propagation();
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
        let rows = |offset: f32, count: usize, height: f32| {
            let offset = place(offset, None, count, 28.0, height);
            seen(offset, count, 28.0, height)
        };
        assert_eq!(rows(0.0, 0, 100.0), 0..0);
        assert_eq!(rows(0.0, 10_000, 100.0), 0..4);
        assert_eq!(rows(14.0, 10_000, 100.0), 0..5);
        assert_eq!(rows(1e9, 10_000, 112.0), 9_996..10_000);
        assert_eq!(rows(-5.0, 2, 100.0), 0..2);
        assert_eq!(seen(0.0, 5, 0.0, 100.0), 0..0);
    }

    #[test]
    fn a_wanted_row_comes_into_view_without_moving_more_than_needed() {
        let show = |offset, row, strategy| place(offset, Some((row, strategy)), 100, 10.0, 50.0);
        assert_eq!(show(0.0, 2, ScrollStrategy::Top), 0.0);
        assert_eq!(show(0.0, 9, ScrollStrategy::Top), 50.0);
        assert_eq!(show(50.0, 3, ScrollStrategy::Top), 30.0);
        assert_eq!(show(30.0, 50, ScrollStrategy::Center), 480.0);
        assert_eq!(
            place(0.0, Some((3, ScrollStrategy::Top)), 0, 10.0, 50.0),
            0.0
        );
    }
}
