//! Gradients of Figma files, fitted to the ones a layer can have here.

use designer_core::{Color, Gradient, GradientKind, GradientStop, MAX_GRADIENT_STOPS};
use serde_json::Value;

use crate::figma_path::Turn;

type Point = (f64, f64);

/// A gradient, and whether it had to be drawn in another way.
pub(crate) struct Fitted {
    pub gradient: Gradient,
    pub exact: bool,
}

/// Read a gradient paint of a layer that measures `size` before being turned;
/// here it fills the straight box around it. The plugin API and `.fig` files
/// give its place as a transform; the REST API, as three handles.
pub(crate) fn read(paint: &Value, size: Point, turn: Turn) -> Option<Fitted> {
    let opacity = paint["opacity"].as_f64().unwrap_or(1.0).clamp(0.0, 1.0);
    let mut stops: Vec<(f64, Color)> = paint["gradientStops"]
        .as_array()?
        .iter()
        .map(|stop| {
            let part = |key: &str| stop["color"][key].as_f64().map(|v| v.clamp(0.0, 1.0));
            let byte = |value: f64| (value * 255.0).round() as u8;
            let color = Color {
                r: byte(part("r")?),
                g: byte(part("g")?),
                b: byte(part("b")?),
                a: byte(part("a").unwrap_or(1.0) * opacity),
            };
            Some((stop["position"].as_f64().filter(|p| p.is_finite())?, color))
        })
        .collect::<Option<_>>()?;
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    let corners = [(0.0, 0.0), (size.0, 0.0), (0.0, size.1), size].map(|p| turn.apply(p));
    let side = |pick: fn(Point) -> f64| {
        let values = corners.map(pick);
        let low = values.into_iter().fold(f64::MAX, f64::min);
        (low, values.into_iter().fold(f64::MIN, f64::max) - low)
    };
    let ((left, width), (top, height)) = (side(|p| p.0), side(|p| p.1));
    if stops.is_empty() || !(width > 0.0 && height > 0.0) {
        return None;
    }
    // Where the gradient's own 0 to 1 square lands on the layer's.
    let own = place(paint)?;
    let at = |x, y| {
        let (x, y) = own(x, y);
        let (x, y) = turn.apply((x * size.0, y * size.1));
        ((x - left) / width, (y - top) / height)
    };
    let mut exact = true;
    let (kind, angle, start, scale) = match paint["type"].as_str()? {
        "GRADIENT_LINEAR" => {
            // It grows across its width handle, not along its line.
            let (from, along) = (at(0.0, 0.5), minus(at(1.0, 0.5), at(0.0, 0.5)));
            let side = minus(at(0.0, 1.0), from);
            let across = (side.1, -side.0);
            let reach = across.0 * along.0 + across.1 * along.1;
            if reach.abs() < 1e-9 {
                return None;
            }
            let (gx, gy) = (across.0 / reach, across.1 / reach);
            let middle = gx * (0.5 - from.0) + gy * (0.5 - from.1);
            let (gx, gy) = (gx / width, gy / height);
            let steep = gx.hypot(gy);
            let (cos, sin) = (gx / steep, gy / steep);
            let length = (width * cos).abs() + (height * sin).abs();
            let scale = 1.0 / (steep * length);
            (
                GradientKind::Linear,
                sin.atan2(cos).to_degrees(),
                0.5 - middle * scale,
                scale,
            )
        }
        kind @ ("GRADIENT_RADIAL" | "GRADIENT_DIAMOND" | "GRADIENT_ANGULAR") => {
            let center = at(0.5, 0.5);
            let (one, two) = (minus(at(1.0, 0.5), center), minus(at(0.5, 1.0), center));
            exact = (center.0 - 0.5).hypot(center.1 - 0.5) < 0.02 && kind != "GRADIENT_DIAMOND";
            if kind == "GRADIENT_ANGULAR" {
                let angle = (one.1 * height).atan2(one.0 * width).to_degrees();
                (GradientKind::Angular, angle, 0.0, 1.0)
            } else {
                let colors = Gradient {
                    kind: GradientKind::Linear,
                    angle: 0.0,
                    stops: stops
                        .iter()
                        .map(|(position, color)| GradientStop::new(*position, *color))
                        .collect(),
                };
                if let Some(gradient) = across(colors, center, one, two, (width, height)) {
                    return Some(Fitted {
                        gradient,
                        exact: false,
                    });
                }
                let (one, two) = (one.0.hypot(one.1), two.0.hypot(two.1));
                exact &= (one - two).abs() < 0.02;
                (GradientKind::Radial, 0.0, 0.0, one + two)
            }
        }
        _ => return None,
    };
    if !(scale.is_finite() && scale > 0.0 && start.is_finite() && angle.is_finite()) {
        return None;
    }
    for stop in &mut stops {
        stop.0 = start + stop.0 * scale;
    }
    let whole = Gradient {
        kind,
        angle,
        stops: stops
            .iter()
            .map(|(position, color)| GradientStop::new(*position, *color))
            .collect(),
    };
    let mut positions: Vec<f64> = stops
        .iter()
        .map(|stop| stop.0)
        .filter(|position| (0.0..=1.0).contains(position))
        .collect();
    let few = positions.len() + 2 > MAX_GRADIENT_STOPS;
    if few {
        exact = false;
        let last = (MAX_GRADIENT_STOPS - 1) as f64;
        positions = (0..MAX_GRADIENT_STOPS).map(|i| i as f64 / last).collect();
    }
    // Two stops may share a place to change the color at once.
    let kept: Vec<GradientStop> = if few {
        positions
            .iter()
            .map(|position| GradientStop::new(*position, whole.color_at(*position)))
            .collect()
    } else {
        whole
            .stops
            .iter()
            .filter(|stop| (0.0..=1.0).contains(&stop.position))
            .copied()
            .collect()
    };
    let mut kept = kept;
    if kept.first().is_none_or(|stop| stop.position > 1e-6) {
        kept.insert(0, GradientStop::new(0.0, whole.color_at(0.0)));
    }
    if kept.last().is_none_or(|stop| stop.position < 1.0 - 1e-6) || kept.len() < 2 {
        kept.push(GradientStop::new(1.0, whole.color_at(1.0)));
    }
    let gradient = Gradient {
        stops: kept,
        ..whole
    };
    gradient.is_valid().then_some(Fitted { gradient, exact })
}

/// A radial gradient far from the center of the layer, or much longer than
/// wide, looks more like a straight one: take its colors along a line that
/// crosses the layer. `one` and `two` go from `center` to its edge.
fn across(
    colors: Gradient,
    center: Point,
    one: Point,
    two: Point,
    (width, height): Point,
) -> Option<Gradient> {
    let pixels = |p: Point| (p.0 * width, p.1 * height);
    let long = |p: Point| p.0.hypot(p.1);
    let (a, b) = (pixels(one), pixels(two));
    let away = pixels(minus((0.5, 0.5), center));
    let direction = if long(a) > 2.5 * long(b) {
        b
    } else if long(b) > 2.5 * long(a) {
        a
    } else if away.0.abs() > width / 4.0 || away.1.abs() > height / 4.0 {
        away
    } else {
        return None;
    };
    let size = one.0 * two.1 - one.1 * two.0;
    if size.abs() < 1e-9 || long(direction) < 1e-9 {
        return None;
    }
    let (cos, sin) = (direction.0 / long(direction), direction.1 / long(direction));
    let length = (width * cos).abs() + (height * sin).abs();
    let last = (MAX_GRADIENT_STOPS - 1) as f64;
    let stops = (0..MAX_GRADIENT_STOPS)
        .map(|index| {
            let position = index as f64 / last;
            let step = (position - 0.5) * length;
            let at = (0.5 + step * cos / width, 0.5 + step * sin / height);
            let from = minus(at, center);
            let reach = (
                (from.0 * two.1 - from.1 * two.0) / size,
                (one.0 * from.1 - one.1 * from.0) / size,
            );
            GradientStop::new(position, colors.color_at(long(reach)))
        })
        .collect();
    let gradient = Gradient {
        kind: GradientKind::Linear,
        angle: sin.atan2(cos).to_degrees(),
        stops,
    };
    gradient.is_valid().then_some(gradient)
}

fn minus(a: Point, b: Point) -> Point {
    (a.0 - b.0, a.1 - b.1)
}

/// The place on the layer, 0 to 1, of a place on the gradient.
fn place(paint: &Value) -> Option<Box<dyn Fn(f64, f64) -> Point>> {
    let (origin, right, down) = if let Some(rows) = paint["gradientTransform"].as_array() {
        let cell = |row: usize, column: usize| rows.get(row)?.get(column)?.as_f64();
        let (a, c, e) = (cell(0, 0)?, cell(0, 1)?, cell(0, 2)?);
        let (b, d, f) = (cell(1, 0)?, cell(1, 1)?, cell(1, 2)?);
        let size = a * d - b * c;
        if size.abs() < 1e-12 || !size.is_finite() {
            return None;
        }
        (
            ((c * f - d * e) / size, (b * e - a * f) / size),
            (d / size, -b / size),
            (-c / size, a / size),
        )
    } else {
        let handle = |index: usize| {
            let handle = paint["gradientHandlePositions"].get(index)?;
            Some((handle["x"].as_f64()?, handle["y"].as_f64()?))
        };
        let (first, second, third) = (handle(0)?, handle(1)?, handle(2)?);
        let (along, side) = (minus(second, first), minus(third, first));
        let down = (side.0 * 2.0, side.1 * 2.0);
        if paint["type"].as_str() == Some("GRADIENT_LINEAR") {
            // From the middle of the left side to that of the right one.
            ((first.0 - side.0, first.1 - side.1), along, down)
        } else {
            // From the center.
            let right = (along.0 * 2.0, along.1 * 2.0);
            let corner = (first.0 - along.0 - side.0, first.1 - along.1 - side.1);
            (corner, right, down)
        }
    };
    Some(Box::new(move |x, y| {
        (
            origin.0 + right.0 * x + down.0 * y,
            origin.1 + right.1 * x + down.1 * y,
        )
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn paint(kind: &str, place: Value) -> Value {
        let mut paint = json!({
            "type": kind, "opacity": 0.5,
            "gradientStops": [
                {"position": 0, "color": {"r": 1, "g": 0, "b": 0, "a": 1}},
                {"position": 1, "color": {"r": 0, "g": 0, "b": 1, "a": 1}}
            ]
        });
        let key = if place[0].is_array() {
            "gradientTransform"
        } else {
            "gradientHandlePositions"
        };
        paint[key] = place;
        paint
    }

    #[test]
    fn a_downward_gradient_covers_the_layer() {
        for place in [
            json!([[0, 1, 0], [-1, 0, 1]]),
            json!([{"x": 0.5, "y": 0}, {"x": 0.5, "y": 1}, {"x": 0, "y": 0}]),
        ] {
            let read = read(&paint("GRADIENT_LINEAR", place), (200.0, 50.0), Turn::NONE).unwrap();
            assert!(read.exact);
            assert!((read.gradient.angle - 90.0).abs() < 1e-6);
            assert_eq!(read.gradient.stops.len(), 2);
            assert_eq!(read.gradient.stops[0].color.r, 255);
            assert_eq!(read.gradient.stops[0].color.a, 128);
        }
    }

    #[test]
    fn a_gradient_longer_than_the_layer_is_cut_at_its_edges() {
        // From half a layer before to half a layer after.
        let long = json!([{"x": -0.5, "y": 0.5}, {"x": 1.5, "y": 0.5}, {"x": -0.5, "y": 1}]);
        let read = read(&paint("GRADIENT_LINEAR", long), (100.0, 100.0), Turn::NONE).unwrap();
        let stops = &read.gradient.stops;
        assert_eq!((stops[0].position, stops[1].position), (0.0, 1.0));
        assert_eq!((stops[0].color.r, stops[1].color.r), (191, 64));
    }

    #[test]
    fn a_turned_layer_turns_its_gradient() {
        let down = json!([[0, 1, 0], [-1, 0, 1]]);
        let half = Turn::rotation(std::f64::consts::PI);
        let read = read(&paint("GRADIENT_LINEAR", down), (200.0, 50.0), half).unwrap();
        assert!((read.gradient.angle + 90.0).abs() < 1e-6);
    }

    #[test]
    fn a_radial_gradient_off_center_is_not_exact() {
        let plain = json!([{"x": 0.5, "y": 0.5}, {"x": 1, "y": 0.5}, {"x": 0.5, "y": 1}]);
        let centered = read(&paint("GRADIENT_RADIAL", plain), (9.0, 9.0), Turn::NONE).unwrap();
        assert!(centered.exact);
        assert_eq!(centered.gradient.stops[1].position, 1.0);
        // From the top edge down, and very wide: bands, red at the top.
        let bands = json!([{"x": 0.5, "y": 0}, {"x": 0.5, "y": 1}, {"x": 5, "y": 0}]);
        let bands = read(&paint("GRADIENT_RADIAL", bands), (9.0, 9.0), Turn::NONE).unwrap();
        assert!(!bands.exact);
        assert_eq!(bands.gradient.kind, GradientKind::Linear);
        assert_eq!(bands.gradient.angle.round(), 90.0);
        assert_eq!(bands.gradient.first_color().r, 255);
        assert!(
            read(
                &paint("GRADIENT_RADIAL", json!([[0, 0, 0], [0, 0, 0]])),
                (9.0, 9.0),
                Turn::NONE
            )
            .is_none()
        );
    }
}
