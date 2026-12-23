//! The cursor over what can be turned, which the system does not have: an arc
//! with an arrow at each end, facing wherever the pointer is.
use winit::{event_loop::ActiveEventLoop, window::CustomCursor};

use crate::CursorStyle;

/// Half the side of the picture, in logical pixels.
const HALF: f64 = 13.0;
/// Radius of the arc.
const RADIUS: f64 = 8.0;
/// How far it goes to each side, in radians.
const REACH: f64 = 1.1;
/// Length of each side of an arrow.
const BARB: f64 = 4.2;
/// Points looked at in each direction of a pixel.
const FINE: u32 = 4;

/// One for each step around.
pub(crate) fn all(event_loop: &ActiveEventLoop, scale: f32) -> Vec<CustomCursor> {
    let side = (2.0 * HALF * f64::from(scale)).round() as u16;
    let steps = (360.0 / CursorStyle::TURN_STEP) as u32;
    (0..steps)
        .filter_map(|step| {
            let toward = (f64::from(step) * CursorStyle::TURN_STEP).to_radians();
            let pixels = picture(toward, u32::from(side));
            let source = CustomCursor::from_rgba(pixels, side, side, side / 2, side / 2).ok()?;
            Some(event_loop.create_custom_cursor(source))
        })
        .collect()
}

/// How far a point is from a segment.
fn from_line(point: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let along = ((point.0 - a.0) * dx + (point.1 - a.1) * dy) / (dx * dx + dy * dy);
    let along = along.clamp(0.0, 1.0);
    (point.0 - a.0 - dx * along).hypot(point.1 - a.1 - dy * along)
}

/// How far a point is from the lines, with the arc facing right.
fn from_lines((x, y): (f64, f64)) -> f64 {
    // Its middle is under the pointer.
    let (x, y) = (x + RADIUS - 1.5, y.abs());
    // Both halves are the same.
    let end = (RADIUS * REACH.cos(), RADIUS * REACH.sin());
    let arc = if y.atan2(x) <= REACH {
        (x.hypot(y) - RADIUS).abs()
    } else {
        f64::INFINITY
    };
    let barb = |turn: f64| {
        // Back from where the arc was going.
        let back = REACH - std::f64::consts::FRAC_PI_2 + turn;
        let tip = (end.0 + BARB * back.cos(), end.1 + BARB * back.sin());
        from_line((x, y), end, tip)
    };
    arc.min(barb(0.75)).min(barb(-0.75))
}

/// Straight RGBA: dark lines with a light edge, as the system has them.
fn picture(toward: f64, side: u32) -> Vec<u8> {
    let (sin, cos) = toward.sin_cos();
    let unit = 2.0 * HALF / f64::from(side);
    let mut pixels = Vec::with_capacity((side * side * 4) as usize);
    for index in 0..side * side {
        let (mut dark, mut shown) = (0, 0);
        for part in 0..FINE * FINE {
            let place = |pixel: u32, part: u32| {
                (f64::from(pixel) + (f64::from(part) + 0.5) / f64::from(FINE)) * unit - HALF
            };
            let x = place(index % side, part % FINE);
            let y = place(index / side, part / FINE);
            let far = from_lines((x * cos + y * sin, y * cos - x * sin));
            dark += u32::from(far <= 0.8);
            shown += u32::from(far <= 1.9);
        }
        let light = (255 - (255 * dark).checked_div(shown).unwrap_or(255)) as u8;
        let alpha = (255 * shown / (FINE * FINE)) as u8;
        pixels.extend([light, light, light, alpha]);
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_faces_where_it_is_told_and_leaves_its_edges_clear() {
        let side = 26;
        let shown = |toward: f64, x: u32, y: u32| {
            picture(toward, side)[((y * side + x) * 4 + 3) as usize] > 0
        };
        let (right, down, left) = (0.0, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
        // The middle of the arc, and an arrow behind it.
        assert!(shown(right, 14, 13) && shown(right, 9, 6) && !shown(right, 18, 6));
        assert!(shown(left, 11, 13) && shown(left, 16, 6) && !shown(left, 7, 6));
        assert!(shown(down, 13, 14) && shown(down, 6, 9) && !shown(down, 6, 18));
        for at in 0..side {
            assert!(!shown(right, at, 0) && !shown(left, 0, at));
        }
    }
}
