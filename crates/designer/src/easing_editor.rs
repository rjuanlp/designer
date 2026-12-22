//! Pure geometry and validation for the easing editor.
use designer_core::Easing;

/// Width of the area that maps x from 0 to 1, in logical pixels.
pub(crate) const WIDTH: f64 = 220.0;
/// Height of the area that maps y from -0.5 to 1.5.
pub(crate) const HEIGHT: f64 = 140.0;
/// Inner margin so handles drawn on the area's edges stay grabbable.
pub(crate) const PAD: f64 = 10.0;
/// Size of the whole plot element, margin included.
pub(crate) const OUTER: (f64, f64) = (WIDTH + 2.0 * PAD, HEIGHT + 2.0 * PAD);

/// Plot-element coordinates of a curve point.
pub(crate) fn plot(x: f64, y: f64) -> (f64, f64) {
    (
        PAD + x.clamp(0.0, 1.0) * WIDTH,
        PAD + (1.5 - y.clamp(-0.5, 1.5)) * HEIGHT / 2.0,
    )
}

/// Curve point under plot-element coordinates, clamped to the valid ranges
/// and rounded to two decimals so the numeric fields stay readable.
pub(crate) fn unplot(x: f64, y: f64) -> (f64, f64) {
    let round = |v: f64| (v * 100.0).round() / 100.0;
    (
        round(((x - PAD) / WIDTH).clamp(0.0, 1.0)),
        round((1.5 - (y - PAD) * 2.0 / HEIGHT).clamp(-2.0, 3.0)),
    )
}

pub(crate) fn values(easing: Easing) -> Option<[f64; 4]> {
    easing.as_cubic_bezier().map(|(a, b, c, d)| [a, b, c, d])
}

pub(crate) fn custom(v: [f64; 4]) -> Easing {
    Easing::CubicBezier {
        x1: v[0],
        y1: v[1],
        x2: v[2],
        y2: v[3],
    }
}

/// Index (0 or 2) of the handle under plot-element coordinates.
pub(crate) fn hit(easing: Easing, x: f64, y: f64) -> Option<usize> {
    let v = values(easing)?;
    [0, 2].into_iter().find(|i| {
        let (hx, hy) = plot(v[*i], v[*i + 1]);
        (hx - x).hypot(hy - y) <= PAD
    })
}

pub(crate) fn drag(easing: Easing, handle: usize, x: f64, y: f64) -> Option<Easing> {
    let mut v = values(easing)?;
    let (x, y) = unplot(x, y);
    v[handle] = x;
    v[handle + 1] = y;
    Some(custom(v))
}

pub(crate) fn parse(easing: Easing, index: usize, text: &str) -> Option<Easing> {
    let mut v = values(easing)?;
    v[index] = text.trim().parse().ok()?;
    let easing = custom(v);
    easing.is_valid().then_some(easing)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mapping_hit_and_clamping() {
        for (x, y) in [(0.0, -0.5), (0.25, 0.75), (1.0, 1.5)] {
            let (px, py) = plot(x, y);
            assert_eq!(unplot(px, py), (x, y));
        }
        assert_eq!(plot(0.5, 3.0), (PAD + WIDTH / 2.0, PAD));
        assert_eq!(unplot(-100.0, 1000.0), (0.0, -2.0));
        assert_eq!(unplot(PAD + WIDTH * 0.76, PAD), (0.76, 1.5));
        // Linear's handles sit on the area's sides and are still hit
        // from inside the plot element's margin.
        assert_eq!(hit(Easing::Linear, 2.0, PAD + HEIGHT * 0.75), Some(0));
        assert_eq!(
            hit(Easing::Linear, OUTER.0 - 2.0, PAD + HEIGHT * 0.25),
            Some(2)
        );
        assert_eq!(hit(Easing::Constant, PAD, PAD + HEIGHT * 0.75), None);
    }
    #[test]
    fn presets_convert_and_fields_validate() {
        assert!(matches!(
            drag(Easing::EaseOut, 0, 30.0, 30.0),
            Some(Easing::CubicBezier { .. })
        ));
        assert_eq!(drag(Easing::Constant, 0, 0.0, 0.0), None);
        for s in ["NaN", "inf", "", "1.1", "-0.1"] {
            assert!(parse(Easing::Linear, 0, s).is_none());
        }
        assert!(parse(Easing::Linear, 1, " -2 ").is_some());
        assert!(parse(Easing::Linear, 3, "3.1").is_none());
    }
}
