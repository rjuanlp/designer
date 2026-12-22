//! Hue, saturation and value, which the color palette is drawn in.
use designer_core::Color;

/// Hue in turns, saturation and value, each 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Hsv {
    pub(crate) hue: f64,
    pub(crate) saturation: f64,
    pub(crate) value: f64,
}

impl Hsv {
    /// Grays have no hue and black no saturation: those come from `before`,
    /// so the marks of the palette do not jump.
    pub(crate) fn of(color: Color, before: Self) -> Self {
        let [r, g, b] = [color.r, color.g, color.b].map(|c| f64::from(c) / 255.0);
        let value = r.max(g).max(b);
        let range = value - r.min(g).min(b);
        if value == 0.0 {
            return Self { value, ..before };
        }
        if range == 0.0 {
            return Self {
                hue: before.hue,
                saturation: 0.0,
                value,
            };
        }
        let sixth = if value == r {
            ((g - b) / range).rem_euclid(6.0)
        } else if value == g {
            (b - r) / range + 2.0
        } else {
            (r - g) / range + 4.0
        };
        Self {
            hue: sixth / 6.0,
            saturation: range / value,
            value,
        }
    }

    pub(crate) fn color(self, alpha: u8) -> Color {
        let channel = |offset: f64| {
            let k = (offset + self.hue * 6.0).rem_euclid(6.0);
            let part = k.min(4.0 - k).clamp(0.0, 1.0);
            (self.value * (1.0 - self.saturation * part) * 255.0).round() as u8
        };
        Color {
            r: channel(5.0),
            g: channel(3.0),
            b: channel(1.0),
            a: alpha,
        }
    }

    /// Another color that goes well with this one in a gradient.
    pub(crate) fn companion(self) -> Self {
        Self {
            hue: (self.hue + 0.12).rem_euclid(1.0),
            saturation: if self.saturation < 0.1 {
                self.saturation
            } else {
                (self.saturation * 1.1).min(1.0)
            },
            value: if self.value > 0.5 {
                self.value * 0.6
            } else {
                self.value + 0.4
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_survive_the_round_trip() {
        for r in (0..=255).step_by(15) {
            for g in (0..=255).step_by(15) {
                for b in (0..=255).step_by(15) {
                    let color = Color { r, g, b, a: 77 };
                    assert_eq!(Hsv::of(color, Hsv::default()).color(77), color);
                }
            }
        }
    }

    #[test]
    fn grays_keep_the_hue_shown_before() {
        let before = Hsv {
            hue: 0.6,
            saturation: 0.5,
            value: 1.0,
        };
        assert_eq!(Hsv::of(Color::rgb(9, 9, 9), before).hue, 0.6);
        assert_eq!(Hsv::of(Color::rgb(0, 0, 0), before).saturation, 0.5);
    }
}
