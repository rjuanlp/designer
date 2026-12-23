//! Lengths, points and boxes in logical pixels.

use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

/// A length in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pixels(pub(crate) f32);

/// A length in logical pixels.
pub const fn px(value: f32) -> Pixels {
    Pixels(value)
}

impl Pixels {
    /// The larger of two lengths.
    pub fn max(self, other: Self) -> Self {
        Self(self.0.max(other.0))
    }
    /// The smaller of two lengths.
    pub fn min(self, other: Self) -> Self {
        Self(self.0.min(other.0))
    }
    /// Its size without the sign.
    pub fn abs(self) -> Self {
        Self(self.0.abs())
    }
}

// No length is made from something that is not a number.
impl Eq for Pixels {}
impl Ord for Pixels {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}
impl PartialOrd for Pixels {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl From<Pixels> for f64 {
    fn from(value: Pixels) -> Self {
        value.0.into()
    }
}

impl From<Pixels> for f32 {
    fn from(value: Pixels) -> Self {
        value.0
    }
}
impl From<f32> for Pixels {
    fn from(value: f32) -> Self {
        Self(value)
    }
}
impl Add for Pixels {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self(self.0 + other.0)
    }
}
impl Sub for Pixels {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self(self.0 - other.0)
    }
}
impl AddAssign for Pixels {
    fn add_assign(&mut self, other: Self) {
        self.0 += other.0;
    }
}
impl SubAssign for Pixels {
    fn sub_assign(&mut self, other: Self) {
        self.0 -= other.0;
    }
}
impl Neg for Pixels {
    type Output = Self;
    fn neg(self) -> Self {
        Self(-self.0)
    }
}
impl Mul<f32> for Pixels {
    type Output = Self;
    fn mul(self, factor: f32) -> Self {
        Self(self.0 * factor)
    }
}
impl Div<f32> for Pixels {
    type Output = Self;
    fn div(self, divisor: f32) -> Self {
        Self(self.0 / divisor)
    }
}

impl Div for Pixels {
    type Output = f32;
    fn div(self, divisor: Self) -> f32 {
        self.0 / divisor.0
    }
}

/// A place in the window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point<T = Pixels> {
    /// Distance from the left.
    pub x: T,
    /// Distance from the top.
    pub y: T,
}

/// A point from its coordinates.
pub const fn point<T>(x: T, y: T) -> Point<T> {
    Point { x, y }
}

impl Add for Point<Pixels> {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        point(self.x + other.x, self.y + other.y)
    }
}
impl Sub for Point<Pixels> {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        point(self.x - other.x, self.y - other.y)
    }
}

/// Width and height.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size<T = Pixels> {
    /// Width.
    pub width: T,
    /// Height.
    pub height: T,
}

/// A size from its sides.
pub const fn size<T>(width: T, height: T) -> Size<T> {
    Size { width, height }
}

/// A box.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds<T = Pixels> {
    /// Its top left corner.
    pub origin: Point<T>,
    /// Its size.
    pub size: Size<T>,
}

impl<T> Bounds<T> {
    /// A box from its corner and size.
    pub const fn new(origin: Point<T>, size: Size<T>) -> Self {
        Self { origin, size }
    }
}

impl Bounds<Pixels> {
    /// A window of a size in the middle of the screen. The platform decides
    /// the place when the window opens.
    pub fn centered(_display: Option<()>, size: Size<Pixels>, _cx: &crate::App) -> Self {
        Self::new(Point::default(), size)
    }
    /// Its left side.
    pub fn left(&self) -> Pixels {
        self.origin.x
    }
    /// Its top side.
    pub fn top(&self) -> Pixels {
        self.origin.y
    }
    /// Its right side.
    pub fn right(&self) -> Pixels {
        self.origin.x + self.size.width
    }
    /// Its bottom side.
    pub fn bottom(&self) -> Pixels {
        self.origin.y + self.size.height
    }
    /// A box between two corners.
    pub fn from_corners(from: Point<Pixels>, to: Point<Pixels>) -> Self {
        Self::new(from, size(to.x - from.x, to.y - from.y))
    }
    /// Its middle.
    pub fn center(&self) -> Point<Pixels> {
        point(
            self.origin.x + self.size.width / 2.0,
            self.origin.y + self.size.height / 2.0,
        )
    }
    /// A box larger by a distance on every side.
    pub fn dilate(&self, by: Pixels) -> Self {
        Self::new(
            point(self.origin.x - by, self.origin.y - by),
            size(self.size.width + by * 2.0, self.size.height + by * 2.0),
        )
    }
    /// Whether a point is inside. The right and bottom sides are not.
    pub fn contains(&self, point: &Point<Pixels>) -> bool {
        point.x >= self.left()
            && point.x < self.right()
            && point.y >= self.top()
            && point.y < self.bottom()
    }
    /// What two boxes share. Without anything in common it has no area.
    pub fn intersect(&self, other: &Self) -> Self {
        let origin = point(self.left().max(other.left()), self.top().max(other.top()));
        let corner = point(
            self.right().min(other.right()),
            self.bottom().min(other.bottom()),
        );
        Self::new(
            origin,
            size(
                (corner.x - origin.x).max(px(0.0)),
                (corner.y - origin.y).max(px(0.0)),
            ),
        )
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.size.width.0 <= 0.0 || self.size.height.0 <= 0.0
    }
}

/// A side of an element: fixed, a part of its container, or worked out.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Length {
    /// Logical pixels.
    Pixels(Pixels),
    /// Part of the container, where 1 is all of it.
    Fraction(f32),
    /// Decided by the content.
    #[default]
    Auto,
}

impl From<Pixels> for Length {
    fn from(value: Pixels) -> Self {
        Self::Pixels(value)
    }
}

/// A part of the container, where 1 is all of it.
pub const fn relative(fraction: f32) -> Length {
    Length::Fraction(fraction)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_leave_out_their_far_sides_and_never_shrink_below_nothing() {
        let a = Bounds::new(point(px(0.0), px(0.0)), size(px(10.0), px(10.0)));
        assert!(a.contains(&point(px(0.0), px(9.9))));
        assert!(!a.contains(&point(px(10.0), px(0.0))));
        let b = Bounds::new(point(px(20.0), px(5.0)), size(px(10.0), px(10.0)));
        assert!(a.intersect(&b).is_empty());
        let c = Bounds::new(point(px(4.0), px(5.0)), size(px(10.0), px(10.0)));
        assert_eq!(
            a.intersect(&c),
            Bounds::new(point(px(4.0), px(5.0)), size(px(6.0), px(5.0)))
        );
    }
}
