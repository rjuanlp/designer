//! Gradient fills.
//!
//! A layer with a gradient also keeps a plain fill, the color of the first
//! stop, for everything that only understands one color.
use serde::{Deserialize, Serialize};

use crate::Color;

/// Most stops a gradient may have.
pub const MAX_GRADIENT_STOPS: usize = 16;

/// How the colors spread over the layer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GradientKind {
    /// Along a line at an angle, from edge to edge.
    #[default]
    Linear,
    /// From the center to the edges.
    Radial,
    /// Around the center, starting at an angle.
    Angular,
    /// Every color has its own place on the layer and they blend by distance.
    Free,
}

/// A color at a place of the gradient.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GradientStop {
    /// From 0 (start) to 1 (end). Free gradients ignore it.
    pub position: f64,
    /// Color there.
    pub color: Color,
    /// Horizontal place in a free gradient, 0 to 1 of the layer's width.
    #[serde(default = "middle")]
    pub x: f64,
    /// Vertical place in a free gradient, 0 to 1 of the layer's height.
    #[serde(default = "middle")]
    pub y: f64,
}

fn middle() -> f64 {
    0.5
}

impl GradientStop {
    /// A stop whose place in a free gradient follows the diagonal.
    pub fn new(position: f64, color: Color) -> Self {
        Self {
            position,
            color,
            x: position,
            y: position,
        }
    }
}

/// Colors that blend into each other across a layer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gradient {
    /// How the colors spread.
    pub kind: GradientKind,
    /// Degrees, clockwise; 0 goes from left to right. Radial ones ignore it.
    #[serde(default)]
    pub angle: f64,
    /// Two or more colors in order.
    pub stops: Vec<GradientStop>,
}

impl Gradient {
    /// A gradient from one color to another.
    pub fn between(kind: GradientKind, angle: f64, from: Color, to: Color) -> Self {
        Self {
            kind,
            angle,
            stops: vec![GradientStop::new(0.0, from), GradientStop::new(1.0, to)],
        }
    }

    /// Whether the number and order of the stops and the angle are supported.
    pub fn is_valid(&self) -> bool {
        self.angle.is_finite()
            && (2..=MAX_GRADIENT_STOPS).contains(&self.stops.len())
            && self.stops.iter().all(|stop| {
                [stop.position, stop.x, stop.y]
                    .iter()
                    .all(|value| (0.0..=1.0).contains(value))
            })
            && self
                .stops
                .windows(2)
                .all(|pair| pair[0].position <= pair[1].position)
    }

    /// The color that stands for the gradient where only one is possible.
    pub fn first_color(&self) -> Color {
        self.stops
            .first()
            .map_or(Color::rgb(0, 0, 0), |stop| stop.color)
    }

    /// The color at a position.
    pub fn color_at(&self, position: f64) -> Color {
        let after = self
            .stops
            .iter()
            .position(|stop| stop.position >= position)
            .unwrap_or(self.stops.len());
        match (
            after.checked_sub(1).and_then(|i| self.stops.get(i)),
            self.stops.get(after),
        ) {
            (Some(from), Some(to)) => {
                let span = to.position - from.position;
                let t = if span > 0.0 {
                    (position - from.position) / span
                } else {
                    1.0
                };
                mix(from.color, to.color, t)
            }
            (Some(only), None) | (None, Some(only)) => only.color,
            (None, None) => self.first_color(),
        }
    }

    /// The color of a free gradient at a place, 0 to 1 on each axis. Closer
    /// colors weigh more, and transparent ones do not tint the others.
    pub fn free_color(&self, x: f64, y: f64) -> Color {
        let mut sum = [0.0; 4];
        let mut total = 0.0;
        for stop in &self.stops {
            let distance = (stop.x - x).powi(2) + (stop.y - y).powi(2);
            let weight = 1.0 / (distance + 1e-4).powf(1.25);
            let alpha = f64::from(stop.color.a) * weight;
            for (sum, channel) in sum
                .iter_mut()
                .zip([stop.color.r, stop.color.g, stop.color.b])
            {
                *sum += f64::from(channel) * alpha;
            }
            sum[3] += alpha;
            total += weight;
        }
        if sum[3] <= 0.0 {
            return Color {
                a: 0,
                ..self.first_color()
            };
        }
        let channel = |value: f64| (value / sum[3]).round() as u8;
        Color {
            r: channel(sum[0]),
            g: channel(sum[1]),
            b: channel(sum[2]),
            a: (sum[3] / total).round() as u8,
        }
    }

    /// The color at a place, 0 to 1 on each axis, of a layer of a size.
    pub fn color_in(&self, x: f64, y: f64, width: f64, height: f64) -> Color {
        let (dx, dy) = ((x - 0.5) * width, (y - 0.5) * height);
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let position = match self.kind {
            GradientKind::Free => return self.free_color(x, y),
            GradientKind::Linear => {
                let length = (width * cos).abs() + (height * sin).abs();
                (dx * cos + dy * sin) / length.max(f64::EPSILON) + 0.5
            }
            GradientKind::Radial => 2.0 * (x - 0.5).hypot(y - 0.5),
            GradientKind::Angular => {
                ((dy.atan2(dx) - self.angle.to_radians()) / std::f64::consts::TAU).rem_euclid(1.0)
            }
        };
        self.color_at(position.clamp(0.0, 1.0))
    }

    /// The same gradient with every color changed.
    pub fn map_colors(&self, change: impl Fn(Color) -> Color) -> Self {
        let mut gradient = self.clone();
        for stop in &mut gradient.stops {
            stop.color = change(stop.color);
        }
        gradient
    }
}

/// The color between two others.
pub(crate) fn mix(from: Color, to: Color, t: f64) -> Color {
    let channel = |from: u8, to: u8| {
        (f64::from(from) + (f64::from(to) - f64::from(from)) * t.clamp(0.0, 1.0)).round() as u8
    };
    Color {
        r: channel(from.r, to.r),
        g: channel(from.g, to.g),
        b: channel(from.b, to.b),
        a: channel(from.a, to.a),
    }
}

/// The gradient on the way between two fills. Only one of them may be plain:
/// two plain ones need no gradient.
pub(crate) fn between_fills(
    from: (Option<Color>, Option<&Gradient>),
    to: (Option<Color>, Option<&Gradient>),
    t: f64,
) -> Option<Gradient> {
    if t <= 0.0 {
        return from.1.cloned();
    }
    if t >= 1.0 {
        return to.1.cloned();
    }
    let clear = |color: Color| Color { a: 0, ..color };
    match (from.1, to.1) {
        (None, None) => None,
        (Some(a), Some(b)) => {
            let shape = if t < 0.5 { a } else { b };
            let mut gradient = shape.clone();
            for stop in &mut gradient.stops {
                stop.color = mix(a.color_at(stop.position), b.color_at(stop.position), t);
            }
            Some(gradient)
        }
        (Some(a), None) => Some(a.map_colors(|c| mix(c, to.0.unwrap_or(clear(c)), t))),
        (None, Some(b)) => Some(b.map_colors(|c| mix(from.0.unwrap_or(clear(c)), c, t))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Color = Color::rgb(200, 0, 0);
    const BLUE: Color = Color::rgb(0, 0, 200);

    #[test]
    fn stops_must_be_enough_in_range_and_in_order() {
        let gradient = Gradient::between(GradientKind::Linear, 90.0, RED, BLUE);
        assert!(gradient.is_valid());
        for change in [
            (|g: &mut Gradient| g.stops.truncate(1)) as fn(&mut Gradient),
            |g| g.stops[1].position = 1.5,
            |g| g.stops[0].position = f64::NAN,
            |g| g.stops.reverse(),
            |g| g.angle = f64::INFINITY,
            |g| g.stops = vec![g.stops[0]; MAX_GRADIENT_STOPS + 1],
        ] {
            let mut wrong = gradient.clone();
            change(&mut wrong);
            assert!(!wrong.is_valid());
        }
    }

    #[test]
    fn colors_blend_between_stops_and_hold_outside() {
        let mut gradient = Gradient::between(GradientKind::Radial, 0.0, RED, BLUE);
        gradient.stops[0].position = 0.5;
        assert_eq!(gradient.color_at(0.0), RED);
        assert_eq!(gradient.color_at(0.75), Color::rgb(100, 0, 100));
        assert_eq!(gradient.color_at(1.0), BLUE);
    }

    #[test]
    fn free_colors_blend_by_distance_and_opacity() {
        let mut gradient = Gradient::between(GradientKind::Free, 0.0, RED, BLUE);
        assert_eq!(gradient.free_color(0.0, 0.0), Color::rgb(200, 0, 0));
        assert_eq!(gradient.free_color(0.5, 0.5), Color::rgb(100, 0, 100));
        // Moving a color moves the blend.
        gradient.stops[1].x = 0.5;
        assert!(gradient.free_color(0.5, 0.5).b > 100);
        gradient.stops[1].color.a = 0;
        let faded = gradient.free_color(0.5, 0.5);
        assert_eq!((faded.r, faded.b), (200, 0));
        assert!(faded.a < 128);
        // Older files have no places.
        let stop: GradientStop =
            serde_json::from_str(r#"{"position":0,"color":{"r":1,"g":2,"b":3,"a":4}}"#).unwrap();
        assert_eq!((stop.x, stop.y), (0.5, 0.5));
    }

    #[test]
    fn each_kind_spreads_over_the_layer_in_its_way() {
        let at = |kind, angle, x, y| {
            Gradient::between(kind, angle, RED, BLUE).color_in(x, y, 200.0, 100.0)
        };
        assert_eq!(at(GradientKind::Linear, 0.0, 0.0, 0.7), RED);
        assert_eq!(at(GradientKind::Linear, 90.0, 0.7, 1.0), BLUE);
        // At any angle the corners get the first and last colors.
        assert_eq!(at(GradientKind::Linear, 45.0, 1.0, 1.0), BLUE);
        assert_eq!(at(GradientKind::Radial, 0.0, 0.5, 0.5), RED);
        assert_eq!(at(GradientKind::Radial, 0.0, 0.5, 0.0), BLUE);
        assert_eq!(
            at(GradientKind::Angular, 0.0, 0.0, 0.5),
            Color::rgb(100, 0, 100)
        );
        assert_eq!(at(GradientKind::Angular, 180.0, 0.0, 0.5), RED);
    }

    #[test]
    fn a_plain_fill_turns_into_a_gradient_gradually() {
        let gradient = Gradient::between(GradientKind::Linear, 0.0, RED, BLUE);
        let (plain, blend) = ((Some(RED), None), (Some(RED), Some(&gradient)));
        assert_eq!(between_fills(plain, blend, 0.0), None);
        assert_eq!(between_fills(plain, blend, 1.0), Some(gradient.clone()));
        let half = between_fills(plain, blend, 0.5).unwrap();
        assert_eq!(half.stops[0].color, RED);
        assert_eq!(half.stops[1].color, Color::rgb(100, 0, 100));
        let gone = between_fills(blend, (None, None), 0.5).unwrap();
        assert_eq!(gone.stops[1].color.a, 128);
    }
}
