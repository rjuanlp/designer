//! How much room each element has, and where.

use super::*;

/// Where a node is, from the root of its layout.
#[derive(Clone, Copy)]
pub(super) struct Place {
    exact: Point<Pixels>,
    /// On whole pixels of the screen.
    whole: Point<Pixels>,
}

impl AnyElement {
    /// Lay it out apart from the rest of the window.
    pub(crate) fn layout_as_root(
        &mut self,
        room: Size<Option<Pixels>>,
        window: &mut Window,
        cx: &mut App,
    ) -> Size<Pixels> {
        let id = self.request_layout(window, cx);
        window.compute_layout(id, room)
    }
    /// Place it at a point, once it was laid out apart.
    pub(crate) fn prepaint_at(&mut self, origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
        // On whole pixels, as the elements inside are apart from the rest.
        let origin = point(window.whole(origin.x), window.whole(origin.y));
        let outer = std::mem::replace(&mut window.offset, origin);
        self.prepaint(window, cx);
        window.offset = outer;
    }
}

impl Window {
    pub(crate) fn add_layout(&mut self, style: taffy::Style, children: &[LayoutId]) -> LayoutId {
        let children: Vec<_> = children.iter().map(|child| child.0).collect();
        let node = if children.is_empty() {
            self.layout.new_leaf(style)
        } else {
            self.layout.new_with_children(style, &children)
        };
        LayoutId(node.expect("the children are in the tree"))
    }
    pub(crate) fn request_measured_layout(
        &mut self,
        measure: impl FnMut(taffy::Size<Option<f32>>, taffy::Size<taffy::AvailableSpace>) -> Size<f32>
        + 'static,
    ) -> LayoutId {
        let style = taffy::Style {
            display: taffy::Display::Block,
            ..taffy::Style::default()
        };
        let node = self.layout.new_leaf_with_context(style, Box::new(measure));
        LayoutId(node.expect("a leaf always fits in the tree"))
    }
    pub(super) fn compute_layout(
        &mut self,
        id: LayoutId,
        room: Size<Option<Pixels>>,
    ) -> Size<Pixels> {
        let side = |side: Option<Pixels>| {
            side.map_or(taffy::AvailableSpace::MaxContent, |side| {
                taffy::AvailableSpace::Definite(side.0)
            })
        };
        let room = taffy::Size {
            width: side(room.width),
            height: side(room.height),
        };
        let computed = self.layout.compute_layout_with_measure(
            id.0,
            room,
            |known, available, _, measure, _| match measure {
                Some(measure) => {
                    let size = measure(known, available);
                    taffy::Size {
                        width: size.width,
                        height: size.height,
                    }
                }
                None => taffy::Size::ZERO,
            },
        );
        computed.expect("the root is in the tree");
        let layout = self.layout.unrounded_layout(id.0);
        size(px(layout.size.width), px(layout.size.height))
    }
    /// Where an element is, on whole pixels of the screen.
    pub(crate) fn layout_bounds(&mut self, id: LayoutId) -> Bounds<Pixels> {
        let room = self.layout.unrounded_layout(id.0).size;
        let place = self.place(id.0);
        // Its far sides go where those of what comes next begin.
        let side = |from: Pixels, room: f32| self.whole(from + px(room)) - self.whole(from);
        let (width, height) = (
            side(place.exact.x, room.width),
            side(place.exact.y, room.height),
        );
        Bounds::new(place.whole + self.offset, size(width, height))
    }
    /// The closest whole pixel of the screen.
    pub(super) fn whole(&self, at: Pixels) -> Pixels {
        px((at.0 * self.scale).round() / self.scale)
    }
    pub(super) fn place(&mut self, node: taffy::NodeId) -> Place {
        if let Some(known) = self.origins.get(&node) {
            return *known;
        }
        let local = self.layout.unrounded_layout(node).location;
        let local = point(px(local.x), px(local.y));
        let mut place = Place {
            exact: local,
            // From its container, so that equal containers look equal.
            whole: point(self.whole(local.x), self.whole(local.y)),
        };
        if let Some(parent) = self.layout.parent(node) {
            let outer = self.place(parent);
            place.exact = place.exact + outer.exact;
            place.whole = place.whole + outer.whole;
        }
        self.origins.insert(node, place);
        place
    }
}
