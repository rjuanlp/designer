//! Turned layers.
//!
//! A layer keeps its bounds as if it were straight and turns, with all that it
//! holds, around their center. So the content of a turned layer is laid out
//! like any other, and only what looks at the page has to know.

use crate::{Node, NodeId, Page, Rect, SharedNode};

/// The most degrees a layer or a key may turn, either way: a hundred times
/// around.
pub const MAX_ROTATION: f64 = 36_000.0;

/// A turn and a move, which keep every size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    cos: f64,
    sin: f64,
    x: f64,
    y: f64,
}

impl Default for Turn {
    fn default() -> Self {
        Self::NONE
    }
}

impl Turn {
    /// Leaves everything where it is.
    pub const NONE: Self = Self {
        cos: 1.0,
        sin: 0.0,
        x: 0.0,
        y: 0.0,
    };

    /// So many degrees, clockwise on the screen, around a point.
    pub fn about(degrees: f64, (x, y): (f64, f64)) -> Self {
        // Exact where it is easy to tell that it is not.
        if degrees == 0.0 {
            return Self::NONE;
        }
        let (sin, cos) = match degrees.rem_euclid(360.0) {
            0.0 => return Self::NONE,
            90.0 => (1.0, 0.0),
            180.0 => (0.0, -1.0),
            270.0 => (-1.0, 0.0),
            degrees => degrees.to_radians().sin_cos(),
        };
        Self {
            cos,
            sin,
            x: x - cos * x + sin * y,
            y: y - sin * x - cos * y,
        }
    }

    /// Whether it leaves everything where it is.
    pub fn is_none(&self) -> bool {
        *self == Self::NONE
    }

    /// The numbers of the matrix, by columns.
    pub fn matrix(&self) -> [f64; 6] {
        [self.cos, self.sin, -self.sin, self.cos, self.x, self.y]
    }

    /// Where a point goes.
    pub fn apply(&self, (x, y): (f64, f64)) -> (f64, f64) {
        (
            self.cos * x - self.sin * y + self.x,
            self.sin * x + self.cos * y + self.y,
        )
    }

    /// Where a distance points to.
    pub fn along(&self, (x, y): (f64, f64)) -> (f64, f64) {
        (self.cos * x - self.sin * y, self.sin * x + self.cos * y)
    }

    /// The one that undoes this one.
    pub fn undo(&self) -> Self {
        if self.is_none() {
            return *self;
        }
        Self {
            cos: self.cos,
            sin: -self.sin,
            x: -(self.cos * self.x + self.sin * self.y),
            y: self.sin * self.x - self.cos * self.y,
        }
    }

    /// First `inner` and then this one.
    #[must_use]
    pub fn after(&self, inner: &Self) -> Self {
        if inner.is_none() {
            return *self;
        }
        if self.is_none() {
            return *inner;
        }
        let (x, y) = self.apply((inner.x, inner.y));
        Self {
            cos: self.cos * inner.cos - self.sin * inner.sin,
            sin: self.sin * inner.cos + self.cos * inner.sin,
            x,
            y,
        }
    }

    /// The same turn when all that it turns is somewhere else.
    #[must_use]
    pub fn translated(&self, dx: f64, dy: f64) -> Self {
        if self.is_none() {
            return *self;
        }
        let (x, y) = self.along((dx, dy));
        Self {
            x: self.x + dx - x,
            y: self.y + dy - y,
            ..*self
        }
    }

    /// The straight rectangle around a turned one.
    pub fn around(&self, area: Rect) -> Rect {
        if self.is_none() {
            return area;
        }
        let (cos, sin) = (self.cos.abs(), self.sin.abs());
        let center = self.apply(area.center());
        centered(
            center,
            area.width * cos + area.height * sin,
            area.width * sin + area.height * cos,
        )
    }

    /// A rectangle of the same size with its center where this one takes it.
    pub fn carried(&self, area: Rect) -> Rect {
        if self.is_none() {
            return area;
        }
        centered(self.apply(area.center()), area.width, area.height)
    }
}

fn centered((x, y): (f64, f64), width: f64, height: f64) -> Rect {
    Rect::new(x - width / 2.0, y - height / 2.0, width, height)
}

impl Rect {
    /// The point in the middle.
    pub fn center(&self) -> (f64, f64) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    /// Whether a point is in it, edges included.
    pub fn contains(&self, (x, y): (f64, f64)) -> bool {
        x >= self.x && y >= self.y && x <= self.x + self.width && y <= self.y + self.height
    }
}

/// Where a layer is on its page.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Placement {
    /// The layer as if it were straight. Its center is where it is seen.
    pub area: Rect,
    /// Degrees that it is seen turned, clockwise.
    pub angle: f64,
}

impl Default for Rect {
    fn default() -> Self {
        Self::new(0.0, 0.0, 0.0, 0.0)
    }
}

impl Placement {
    /// The page itself, where the layers that are in no other start.
    pub const PAGE: Self = Self {
        area: Rect::new(0.0, 0.0, 0.0, 0.0),
        angle: 0.0,
    };

    /// Where a layer of this one is.
    pub fn child(&self, node: &Node) -> Self {
        self.inside(node.bounds, node.rotation)
    }

    /// Where bounds and a turn relative to this layer are.
    pub fn inside(&self, bounds: Rect, rotation: f64) -> Self {
        let area = bounds.translated(self.area.x, self.area.y);
        Self {
            area: self.turn().carried(area),
            angle: self.angle + rotation,
        }
    }

    /// Where what holds a layer that is here is, the page or another layer.
    /// Only its corner and its turn are known, so it has no size.
    #[must_use]
    pub fn parent_of(&self, node: &Node) -> Self {
        let angle = self.angle - node.rotation;
        if self.angle == 0.0 && angle == 0.0 {
            let corner = (self.area.x - node.bounds.x, self.area.y - node.bounds.y);
            return Self {
                area: Rect::new(corner.0, corner.1, 0.0, 0.0),
                angle,
            };
        }
        // The corner of its content, seen from the center of the layer.
        let (x, y) = node.bounds.center();
        let turn = Turn::about(angle, (0.0, 0.0));
        let (dx, dy) = turn.along((x, y));
        let center = self.area.center();
        Self {
            area: Rect::new(center.0 - dx, center.1 - dy, 0.0, 0.0),
            angle,
        }
    }

    /// The bounds and the turn that a layer of this one needs to be at a
    /// place: the opposite of [`Self::inside`].
    pub fn relative(&self, place: Self) -> (Rect, f64) {
        let area = self.turn().undo().carried(place.area);
        (
            area.translated(-self.area.x, -self.area.y),
            upright(place.angle - self.angle),
        )
    }

    /// Takes the straight layer to where it is seen.
    pub fn turn(&self) -> Turn {
        Turn::about(self.angle, self.area.center())
    }

    /// The straight rectangle around it.
    pub fn around(&self) -> Rect {
        self.turn().around(self.area)
    }

    /// Whether a point of the page is in it.
    pub fn contains(&self, point: (f64, f64)) -> bool {
        self.area.contains(self.turn().undo().apply(point))
    }
}

/// The same direction as an angle over -180 and up to 180 degrees.
pub fn upright(degrees: f64) -> f64 {
    let turned = degrees.rem_euclid(360.0);
    if turned > 180.0 {
        turned - 360.0
    } else {
        turned
    }
}

/// The bounds of a turned layer after its edges move along its own sides from
/// `old` to `new`, so that the sides that did not move stay where they are.
pub fn resized(old: Rect, new: Rect, rotation: f64) -> Rect {
    Turn::about(rotation, old.center()).carried(new)
}

impl Page {
    /// Where a layer is, visible or not.
    pub fn placement(&self, id: NodeId) -> Option<Placement> {
        fn find(nodes: &[SharedNode], parent: Placement, id: NodeId) -> Option<Placement> {
            nodes.iter().find_map(|node| {
                let place = || parent.child(node);
                if node.id == id {
                    Some(place())
                } else if node.children.is_empty() {
                    None
                } else {
                    find(&node.children, place(), id)
                }
            })
        }
        find(&self.nodes, Placement::PAGE, id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: (f64, f64), b: (f64, f64)) {
        assert!((a.0 - b.0).hypot(a.1 - b.1) < 1e-9, "{a:?} is not {b:?}");
    }

    #[test]
    fn a_turn_goes_clockwise_and_can_be_undone() {
        let turn = Turn::about(90.0, (10.0, 10.0));
        near(turn.apply((20.0, 10.0)), (10.0, 20.0));
        let odd = Turn::about(33.0, (3.0, -8.0));
        near(odd.undo().apply(odd.apply((5.0, 6.0))), (5.0, 6.0));
        let both = turn.after(&odd);
        near(both.apply((1.0, 2.0)), turn.apply(odd.apply((1.0, 2.0))));
        assert!(Turn::about(720.0, (1.0, 2.0)).is_none());
    }

    #[test]
    fn moving_all_that_is_turned_moves_the_result_the_same() {
        let turn = Turn::about(25.0, (4.0, 9.0));
        let (x, y) = turn.apply((2.0, 3.0));
        near(
            turn.translated(10.0, -5.0).apply((12.0, -2.0)),
            (x + 10.0, y - 5.0),
        );
    }

    #[test]
    fn a_quarter_turn_swaps_the_sides_of_what_goes_around() {
        let turn = Turn::about(90.0, (50.0, 20.0));
        let around = turn.around(Rect::new(0.0, 0.0, 100.0, 40.0));
        assert_eq!(around, Rect::new(30.0, -30.0, 40.0, 100.0));
    }

    #[test]
    fn a_layer_of_a_turned_one_goes_around_with_it() {
        let parent = Placement::PAGE.inside(Rect::new(0.0, 0.0, 100.0, 100.0), 90.0);
        let child = parent.inside(Rect::new(0.0, 0.0, 20.0, 20.0), 30.0);
        // The top left corner goes to the top right one.
        near(child.area.center(), (90.0, 10.0));
        assert_eq!(child.angle, 120.0);
        let (bounds, rotation) = parent.relative(child);
        near((bounds.x, bounds.y), (0.0, 0.0));
        assert_eq!(rotation, 30.0);
    }

    #[test]
    fn growing_on_one_side_leaves_the_opposite_one_in_place() {
        let (old, new) = (
            Rect::new(0.0, 0.0, 100.0, 40.0),
            Rect::new(0.0, 0.0, 150.0, 40.0),
        );
        let corner = |bounds: Rect| {
            Turn::about(35.0, bounds.center()).apply((bounds.x, bounds.y + bounds.height))
        };
        near(corner(resized(old, new, 35.0)), corner(old));
    }

    #[test]
    fn angles_are_said_by_the_shortest_way() {
        assert_eq!(upright(190.0), -170.0);
        assert_eq!(upright(-180.0), 180.0);
        assert_eq!(upright(720.0), 0.0);
    }
}
