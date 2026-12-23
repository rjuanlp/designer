//! Boxes that scroll, seen from outside.

use std::{cell::RefCell, rc::Rc};

use crate::{Bounds, Pixels, Point, Size, px, size};

#[derive(Clone, Debug, Default)]
struct Scroll {
    /// Zero at the start, and negative from there.
    offset: Point<Pixels>,
    bounds: Bounds<Pixels>,
    most: Size<Pixels>,
    children: Vec<Bounds<Pixels>>,
    wanted: Option<usize>,
}

/// Moves a box that scrolls, and tells where it is.
#[derive(Clone, Debug, Default)]
pub struct ScrollHandle(Rc<RefCell<Scroll>>);

impl ScrollHandle {
    /// A handle for a new box.
    pub fn new() -> Self {
        Self::default()
    }
    /// How far the content moved: zero at the start and negative from there.
    pub fn offset(&self) -> Point<Pixels> {
        self.0.borrow().offset
    }
    /// Move the content.
    pub fn set_offset(&self, offset: Point<Pixels>) {
        self.0.borrow_mut().offset = offset;
    }
    /// How far the content can move.
    pub fn max_offset(&self) -> Size<Pixels> {
        self.0.borrow().most
    }
    /// Where the box is.
    pub fn bounds(&self) -> Bounds<Pixels> {
        self.0.borrow().bounds
    }
    /// Where a child would be without scrolling.
    pub fn bounds_for_item(&self, index: usize) -> Option<Bounds<Pixels>> {
        self.0.borrow().children.get(index).copied()
    }
    /// Show a child, moving only as much as needed.
    pub fn scroll_to_item(&self, index: usize) {
        self.0.borrow_mut().wanted = Some(index);
    }

    /// Take the measures of a frame and leave the offset inside them.
    pub(crate) fn measure(
        &self,
        bounds: Bounds<Pixels>,
        content: Size<Pixels>,
        children: Vec<Bounds<Pixels>>,
    ) -> Point<Pixels> {
        let scroll = &mut *self.0.borrow_mut();
        scroll.bounds = bounds;
        scroll.most = size(
            (content.width - bounds.size.width).max(px(0.0)),
            (content.height - bounds.size.height).max(px(0.0)),
        );
        scroll.children = children;
        if let Some(item) = (scroll.wanted.take()).and_then(|index| scroll.children.get(index)) {
            let offset = &mut scroll.offset;
            if item.top() + offset.y < bounds.top() {
                offset.y = bounds.top() - item.top();
            } else if item.bottom() + offset.y > bounds.bottom() {
                offset.y = bounds.bottom() - item.bottom();
            }
            if item.left() + offset.x < bounds.left() {
                offset.x = bounds.left() - item.left();
            } else if item.right() + offset.x > bounds.right() {
                offset.x = bounds.right() - item.right();
            }
        }
        scroll.offset.x = scroll.offset.x.min(px(0.0)).max(-scroll.most.width);
        scroll.offset.y = scroll.offset.y.min(px(0.0)).max(-scroll.most.height);
        scroll.offset
    }

    /// Move the content by some distance. Returns whether it moved.
    pub(crate) fn scroll_by(&self, by: Point<Pixels>) -> bool {
        let scroll = &mut *self.0.borrow_mut();
        let before = scroll.offset;
        scroll.offset.x = (before.x + by.x).min(px(0.0)).max(-scroll.most.width);
        scroll.offset.y = (before.y + by.y).min(px(0.0)).max(-scroll.most.height);
        scroll.offset != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::point;

    fn area(y: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(0.0), px(y)), size(px(10.0), px(height)))
    }

    #[test]
    fn the_content_stays_inside_and_children_come_into_view() {
        let handle = ScrollHandle::new();
        let rows: Vec<_> = (0..10)
            .map(|row| area(20.0 + row as f32 * 10.0, 10.0))
            .collect();
        let frame = || handle.measure(area(20.0, 30.0), size(px(10.0), px(100.0)), rows.clone());
        assert_eq!(frame().y, px(0.0));
        assert_eq!(handle.max_offset().height, px(70.0));
        assert!(!handle.scroll_by(point(px(0.0), px(5.0))));
        assert!(handle.scroll_by(point(px(0.0), px(-500.0))));
        assert_eq!(frame().y, px(-70.0));
        handle.scroll_to_item(1);
        assert_eq!(frame().y, px(-10.0));
        handle.scroll_to_item(5);
        assert_eq!(frame().y, px(-30.0));
        handle.scroll_to_item(4);
        assert_eq!(frame().y, px(-30.0));
    }
}
