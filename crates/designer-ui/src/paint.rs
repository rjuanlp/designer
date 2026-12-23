//! What boxes and drawings are filled with, and free paths.

use vello::{
    kurbo::{self, Affine, BezPath, PathEl, RoundedRectRadii, SvgArc, Vec2},
    peniko::{self, Color},
};

use crate::{Bounds, Hsla, Pixels, Point, Rgba};

/// A color at a place of a gradient.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LinearColorStop {
    color: Hsla,
    at: f32,
}

/// A color at a place of a gradient, from 0 to 1.
pub fn linear_color_stop(color: impl Into<Hsla>, at: f32) -> LinearColorStop {
    LinearColorStop {
        color: color.into(),
        at,
    }
}

/// What fills a box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Background {
    /// A color.
    Solid(Hsla),
    /// From a color to another in a direction, in degrees: 0 is upwards and
    /// 90 to the right.
    Linear(f32, [LinearColorStop; 2]),
}

/// From a color to another in a direction, in degrees: 0 is upwards and 90 to
/// the right.
pub fn linear_gradient(angle: f32, from: LinearColorStop, to: LinearColorStop) -> Background {
    Background::Linear(angle, [from, to])
}

impl Default for Background {
    fn default() -> Self {
        Self::Solid(Hsla::default())
    }
}
impl From<Hsla> for Background {
    fn from(color: Hsla) -> Self {
        Self::Solid(color)
    }
}
impl From<Rgba> for Background {
    fn from(color: Rgba) -> Self {
        Self::Solid(color.into())
    }
}

pub(crate) fn faded(color: Hsla, opacity: f32) -> Color {
    Rgba::from(color.opacity(opacity)).into()
}

impl Background {
    /// What Vello fills with, or nothing if it would not show.
    pub(crate) fn brush(&self, area: kurbo::Rect, opacity: f32) -> Option<peniko::Brush> {
        match self {
            Self::Solid(color) => (color.a * opacity > 0.0).then(|| faded(*color, opacity).into()),
            Self::Linear(angle, stops) => {
                if opacity <= 0.0 || stops.iter().all(|stop| stop.color.a <= 0.0) {
                    return None;
                }
                let (sin, cos) = f64::from(*angle).to_radians().sin_cos();
                let half = (area.width() * sin.abs() + area.height() * cos.abs()) / 2.0;
                let reach = Vec2::new(sin, -cos) * half;
                let center = area.center();
                let stops = stops.map(|stop| (stop.at, faded(stop.color, opacity)));
                Some(
                    peniko::Gradient::new_linear(center - reach, center + reach)
                        .with_stops(stops)
                        .into(),
                )
            }
        }
    }
}

/// A value for each corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corners<T = Pixels> {
    /// Top left.
    pub top_left: T,
    /// Top right.
    pub top_right: T,
    /// Bottom right.
    pub bottom_right: T,
    /// Bottom left.
    pub bottom_left: T,
}

impl<T: Copy> Corners<T> {
    /// The same for all.
    pub fn all(value: T) -> Self {
        Self {
            top_left: value,
            top_right: value,
            bottom_right: value,
            bottom_left: value,
        }
    }
}
impl From<Pixels> for Corners {
    fn from(radius: Pixels) -> Self {
        Self::all(radius)
    }
}
impl Corners {
    /// Radii in physical pixels, none larger than half a side.
    pub(crate) fn radii(&self, scale: f32, most: f64) -> RoundedRectRadii {
        let radius = |radius: Pixels| f64::from(radius.0 * scale).clamp(0.0, most.max(0.0));
        RoundedRectRadii::new(
            radius(self.top_left),
            radius(self.top_right),
            radius(self.bottom_right),
            radius(self.bottom_left),
        )
    }
}

/// A corner of a box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Corner {
    /// Top left.
    #[default]
    TopLeft,
    /// Top right.
    TopRight,
    /// Bottom left.
    BottomLeft,
    /// Bottom right.
    BottomRight,
}

/// Part of the window outside of which nothing is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContentMask<T = Pixels> {
    /// The part.
    pub bounds: Bounds<T>,
}

/// A finished path, in logical pixels.
#[derive(Clone, Debug)]
pub struct Path {
    pub(crate) shape: BezPath,
    pub(crate) stroke: Option<Pixels>,
}

/// Builds a path step by step.
#[derive(Clone, Debug)]
pub struct PathBuilder(Path);

impl PathBuilder {
    /// A path to fill.
    pub fn fill() -> Self {
        Self(Path {
            shape: BezPath::new(),
            stroke: None,
        })
    }
    /// A path to draw as a line of some width.
    pub fn stroke(width: Pixels) -> Self {
        Self(Path {
            shape: BezPath::new(),
            stroke: Some(width),
        })
    }
    fn begun(&mut self) -> &mut BezPath {
        if self.0.shape.elements().is_empty() {
            self.0.shape.move_to(kurbo::Point::ZERO);
        }
        &mut self.0.shape
    }
    /// Begin somewhere.
    pub fn move_to(&mut self, to: Point<Pixels>) {
        self.0.shape.move_to(place(to));
    }
    /// A straight line.
    pub fn line_to(&mut self, to: Point<Pixels>) {
        self.begun().line_to(place(to));
    }
    /// A curve with a control point.
    pub fn curve_to(&mut self, to: Point<Pixels>, control: Point<Pixels>) {
        self.begun().quad_to(place(control), place(to));
    }
    /// A curve with two control points.
    pub fn cubic_bezier_to(&mut self, to: Point<Pixels>, a: Point<Pixels>, b: Point<Pixels>) {
        self.begun().curve_to(place(a), place(b), place(to));
    }
    /// An arc of an ellipse, with the flags of SVG.
    pub fn arc_to(
        &mut self,
        radii: Point<Pixels>,
        x_rotation: Pixels,
        large_arc: bool,
        sweep: bool,
        to: Point<Pixels>,
    ) {
        let from = match self.begun().elements().last() {
            Some(PathEl::MoveTo(at) | PathEl::LineTo(at)) => *at,
            Some(PathEl::QuadTo(_, at) | PathEl::CurveTo(_, _, at)) => *at,
            _ => kurbo::Point::ZERO,
        };
        let arc = kurbo::Arc::from_svg_arc(&SvgArc {
            from,
            to: place(to),
            radii: place(radii).to_vec2(),
            x_rotation: f64::from(x_rotation.0).to_radians(),
            large_arc,
            sweep,
        });
        match arc {
            Some(arc) => self.0.shape.extend(arc.append_iter(0.01)),
            None => self.0.shape.line_to(place(to)),
        }
    }
    /// Go back to where the contour began.
    pub fn close(&mut self) {
        self.begun().close_path();
    }
    /// The finished path.
    pub fn build(self) -> anyhow::Result<Path> {
        anyhow::ensure!(self.0.shape.is_finite(), "the path has no end");
        Ok(self.0)
    }
}

fn place(point: Point<Pixels>) -> kurbo::Point {
    kurbo::Point::new(f64::from(point.x.0), f64::from(point.y.0))
}

/// Draws a path with a scale from logical to physical pixels.
pub(crate) fn draw(
    scene: &mut vello::Scene,
    path: &Path,
    paint: &Background,
    scale: f32,
    opacity: f32,
) {
    use kurbo::Shape as _;
    let Some(brush) = paint.brush(path.shape.bounding_box(), opacity) else {
        return;
    };
    let place = Affine::scale(f64::from(scale));
    match path.stroke {
        Some(width) => {
            let stroke = kurbo::Stroke::new(f64::from(width.0)).with_caps(kurbo::Cap::Butt);
            scene.stroke(&stroke, place, &brush, None, &path.shape);
        }
        None => scene.fill(peniko::Fill::NonZero, place, &brush, None, &path.shape),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{point, px};
    use kurbo::Shape as _;

    #[test]
    fn two_half_arcs_make_an_ellipse() {
        let mut path = PathBuilder::fill();
        let radii = point(px(20.0), px(10.0));
        path.move_to(point(px(0.0), px(10.0)));
        path.arc_to(radii, px(0.0), false, true, point(px(40.0), px(10.0)));
        path.arc_to(radii, px(0.0), false, true, point(px(0.0), px(10.0)));
        path.close();
        let shape = path.build().expect("a finite path").shape;
        let area = shape.area().abs();
        assert!((area - std::f64::consts::PI * 200.0).abs() < 1.0, "{area}");
    }

    #[test]
    fn gradients_go_from_side_to_side() {
        let area = kurbo::Rect::new(0.0, 0.0, 100.0, 40.0);
        let stops = [0.0, 1.0].map(|at| linear_color_stop(crate::rgb(0xffffff), at));
        let ends = |angle| match linear_gradient(angle, stops[0], stops[1]).brush(area, 1.0) {
            Some(peniko::Brush::Gradient(gradient)) => match gradient.kind {
                peniko::GradientKind::Linear(line) => (line.start, line.end),
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        };
        let close = |a: kurbo::Point, x: f64, y: f64| a.distance((x, y).into()) < 0.01;
        let (start, end) = ends(90.0);
        assert!(close(start, 0.0, 20.0) && close(end, 100.0, 20.0));
        let (start, end) = ends(0.0);
        assert!(close(start, 50.0, 40.0) && close(end, 50.0, 0.0));
        assert!(stops[0].color.a > 0.0);
        assert!(Background::default().brush(area, 1.0).is_none());
    }
}
