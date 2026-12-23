//! Colors.

/// A color by its red, green, blue and opacity, from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rgba {
    /// Red.
    pub r: f32,
    /// Green.
    pub g: f32,
    /// Blue.
    pub b: f32,
    /// Opacity.
    pub a: f32,
}

/// A color by its hue, saturation, lightness and opacity, from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hsla {
    /// Hue.
    pub h: f32,
    /// Saturation.
    pub s: f32,
    /// Lightness.
    pub l: f32,
    /// Opacity.
    pub a: f32,
}

impl Hsla {
    /// The same color with part of its opacity.
    pub fn opacity(self, part: f32) -> Self {
        Self {
            a: self.a * part.clamp(0.0, 1.0),
            ..self
        }
    }
}

/// An opaque color written as `0xRRGGBB`.
pub fn rgb(hex: u32) -> Rgba {
    rgba((hex << 8) | 0xff)
}

/// A color written as `0xRRGGBBAA`.
pub fn rgba(hex: u32) -> Rgba {
    let [r, g, b, a] = hex.to_be_bytes().map(|byte| f32::from(byte) / 255.0);
    Rgba { r, g, b, a }
}

/// Black that does not show.
pub fn transparent_black() -> Hsla {
    Hsla::default()
}

impl From<Rgba> for Hsla {
    fn from(color: Rgba) -> Self {
        let Rgba { r, g, b, a } = color;
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let (l, delta) = ((max + min) / 2.0, max - min);
        if delta == 0.0 {
            return Self {
                h: 0.0,
                s: 0.0,
                l,
                a,
            };
        }
        let s = delta / (1.0 - (2.0 * l - 1.0).abs());
        let sector = if max == r {
            ((g - b) / delta).rem_euclid(6.0)
        } else if max == g {
            (b - r) / delta + 2.0
        } else {
            (r - g) / delta + 4.0
        };
        Self {
            h: sector / 6.0,
            s,
            l,
            a,
        }
    }
}

impl From<Hsla> for Rgba {
    fn from(color: Hsla) -> Self {
        let Hsla { h, s, l, a } = color;
        let chroma = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let sector = (h * 6.0).rem_euclid(6.0);
        let x = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
        let m = l - chroma / 2.0;
        let (r, g, b) = match sector as u32 {
            0 => (chroma, x, 0.0),
            1 => (x, chroma, 0.0),
            2 => (0.0, chroma, x),
            3 => (0.0, x, chroma),
            4 => (x, 0.0, chroma),
            _ => (chroma, 0.0, x),
        };
        Self {
            r: r + m,
            g: g + m,
            b: b + m,
            a,
        }
    }
}

impl From<Rgba> for vello::peniko::Color {
    fn from(color: Rgba) -> Self {
        Self::new([color.r, color.g, color.b, color.a])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_survive_the_way_through_hue() {
        for hex in [
            0x000000, 0xffffff, 0x18191d, 0x6957eb, 0xe63b2e, 0x00923b, 0x123456,
        ] {
            let (color, back) = (rgb(hex), Rgba::from(Hsla::from(rgb(hex))));
            for (a, b) in [(color.r, back.r), (color.g, back.g), (color.b, back.b)] {
                assert!((a - b).abs() < 0.002, "{hex:06x}: {color:?} {back:?}");
            }
        }
    }
}
