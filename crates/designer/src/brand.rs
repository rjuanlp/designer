//! The logo and the drawings that take their colors from the theme.
//!
//! The logo is one drawing in one palette per theme: `assets/logo.svg` holds the
//! first one and the others replace its colors.

use designer_engine::preferences::Accent;

use crate::theme;

/// Prefix of every asset path served here.
const PREFIX: &str = "brand/";
/// The logo in the palette of [`Accent::Plum`].
const LOGO: &str = include_str!("../assets/logo.svg");

/// Colors of the logo, from the background to the center.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogoColors {
    /// Background tile, also the start screen's background.
    pub tile: u32,
    /// Outer arc, the last of the trail.
    pub outer: u32,
    /// Middle arc.
    pub middle: u32,
    /// Inner arc, which leads.
    pub inner: u32,
}

impl LogoColors {
    fn all(self) -> [u32; 4] {
        [self.tile, self.outer, self.middle, self.inner]
    }
}

/// The logo colors of a theme.
pub fn logo_colors(accent: Accent) -> LogoColors {
    let (tile, outer, middle, inner) = match accent {
        Accent::Plum => (0x2b1038, 0xf0246b, 0xffb02e, 0xfff3dc),
        Accent::Sea => (0x0c3b3e, 0xff6b3d, 0xffc145, 0xf8f0dc),
        Accent::Raspberry => (0xd81e5b, 0x7a0f3a, 0xffb02e, 0xffffff),
        Accent::Cream => (0xfff3dc, 0xf0246b, 0xffb02e, 0x2b1038),
        Accent::Forest => (0x12351f, 0x6cc24a, 0xf4c95d, 0xfbf6e3),
        Accent::Cobalt => (0x10206b, 0xff7a2f, 0x6fb7ff, 0xffffff),
        Accent::Midnight => (0x0b1026, 0x7c6bff, 0x35c9e8, 0xf4f6ff),
        Accent::Graphite => (0x1c1c1c, 0x8c8c8c, 0xc9c9c9, 0xffffff),
        Accent::Clay => (0x53200f, 0xf08a4b, 0xc9c36a, 0xfff1e2),
        Accent::Lavender => (0xe4dbff, 0x7a52e0, 0xff8fb8, 0x2c1c66),
        Accent::Mint => (0xd6f8e8, 0x14926b, 0xff8a6b, 0x0c3b2c),
        Accent::Lemon => (0xffe046, 0xf2542d, 0xffffff, 0x2e2600),
        Accent::Sky => (0xd6ecff, 0x2f8fe8, 0xffc857, 0x0b2a4a),
        Accent::Bubblegum => (0xffd0e4, 0xe5398f, 0x55c6d3, 0x4a0b2e),
        Accent::Sunset => (0x2a1746, 0xff6b3d, 0xffb347, 0xffe9d6),
        Accent::Wine => (0x4a0e1c, 0xc8a14b, 0xebd9a8, 0xfff8ec),
        Accent::Aurora => (0x0a1430, 0x2ee6a6, 0x8b6cff, 0xeafbff),
        Accent::Ink => (0xf7f4ec, 0xd6322b, 0x9a9486, 0x1a1814),
    };
    LogoColors {
        tile,
        outer,
        middle,
        inner,
    }
}

/// A drawing served as an embedded asset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drawing {
    /// The logo on its tile.
    Logo,
    /// One arc of the logo, drawn as a mask so it can be tinted: 0 is the
    /// outer arc and 3 the hole in the center.
    Arc(usize),
    /// A screen being designed.
    Design,
    /// A motion curve with its keys.
    Animate,
    /// Two linked screens.
    Prototype,
}

impl Drawing {
    const ALL: [Self; 8] = [
        Self::Logo,
        Self::Arc(0),
        Self::Arc(1),
        Self::Arc(2),
        Self::Arc(3),
        Self::Design,
        Self::Animate,
        Self::Prototype,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Logo => "logo",
            Self::Arc(0) => "arc-0",
            Self::Arc(1) => "arc-1",
            Self::Arc(2) => "arc-2",
            Self::Arc(_) => "arc-3",
            Self::Design => "design",
            Self::Animate => "animate",
            Self::Prototype => "prototype",
        }
    }

    /// Asset path of the drawing in a theme.
    pub fn path(self, accent: Accent) -> String {
        format!("{PREFIX}{}/{}.svg", accent.id(), self.name())
    }

    fn svg(self, accent: Accent) -> String {
        match self {
            Self::Logo => logo(accent),
            Self::Arc(index) => {
                let path = LOGO
                    .lines()
                    .filter(|line| line.contains("<path"))
                    .nth(index)
                    .unwrap_or_default();
                format!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">{path}</svg>"#
                )
            }
            Self::Design => art(&design_art(theme::hue(
                accent,
                crate::strings::Screen::Design,
            ))),
            Self::Animate => art(&animate_art(theme::hue(
                accent,
                crate::strings::Screen::Animate,
            ))),
            Self::Prototype => art(&prototype_art(theme::hue(
                accent,
                crate::strings::Screen::Preview,
            ))),
        }
    }
}

fn hex(color: u32) -> String {
    format!("#{color:06X}")
}

fn logo(accent: Accent) -> String {
    let from = logo_colors(Accent::Plum).all().map(hex);
    let to = logo_colors(accent).all().map(hex);
    LOGO.lines()
        .map(|line| {
            // Each element has one color, so nothing is replaced twice.
            from.iter()
                .zip(&to)
                .find(|(from, _)| line.contains(from.as_str()))
                .map_or_else(|| line.to_owned(), |(from, to)| line.replace(from, to))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Wraps a card drawing. It is twice the shown size to stay sharp.
fn art(body: &str) -> String {
    format!(
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 292 140" "#,
            r#"width="584" height="280" fill="none">{}</svg>"#
        ),
        body
    )
}

fn design_art(hue: theme::Hue) -> String {
    let (band, deep) = (hex(hue.band), hex(hue.deep));
    format!(
        r##"<rect x="84" y="26" width="130" height="104" rx="8" fill="{deep}"/><rect x="96" y="38" width="106" height="40" rx="4" fill="#fff"/><rect x="96" y="86" width="48" height="32" rx="4" fill="#FFB02E"/><rect x="154" y="86" width="48" height="32" rx="4" fill="#F5A9BD"/><path d="M196 104 227 116.600 212.800 122.200 207.200 136.200Z" fill="#fff" stroke="{band}" stroke-width="2"/>"##
    )
}

fn animate_art(hue: theme::Hue) -> String {
    let band = hex(hue.band);
    let key = |x: i32, y: i32, fill: &str| {
        format!(
            r#"<path d="M{x} {}l14 14-14 14-14-14Z" fill="{fill}" stroke="{band}" stroke-width="3"/>"#,
            y - 14
        )
    };
    format!(
        r##"<path d="M30 120C100 120 110 34 262 34" stroke="#fff" stroke-width="5"/>{}{}{}"##,
        key(30, 120, "#fff"),
        key(146, 66, "#FFB02E"),
        key(262, 34, "#fff"),
    )
}

fn prototype_art(hue: theme::Hue) -> String {
    let band = hex(hue.band);
    format!(
        r##"<rect x="36" y="30" width="84" height="100" rx="8" fill="#fff"/><rect x="172" y="30" width="84" height="100" rx="8" fill="#fff" fill-opacity="0.65"/><rect x="50" y="96" width="56" height="18" rx="9" fill="{band}"/><path d="M106 105C140 105 136 76 168 76" stroke="#FFB02E" stroke-width="4"/><circle cx="170" cy="76" r="8" fill="#FFB02E"/>"##
    )
}

/// The SVG document stored at an asset path.
pub fn from_path(path: &str) -> Option<String> {
    let (accent, name) = path
        .strip_prefix(PREFIX)?
        .strip_suffix(".svg")?
        .split_once('/')?;
    let accent = Accent::ALL.into_iter().find(|a| a.id() == accent)?;
    let drawing = Drawing::ALL.into_iter().find(|d| d.name() == name)?;
    Some(drawing.svg(accent))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_drawing_is_served_in_every_theme() {
        for accent in Accent::ALL {
            for drawing in Drawing::ALL {
                let svg = from_path(&drawing.path(accent)).expect("a drawing");
                assert!(svg.starts_with("<svg ") && svg.trim_end().ends_with("</svg>"));
                assert!(svg.contains('/'), "{drawing:?} is empty");
            }
        }
        assert_eq!(from_path("brand/plum/missing.svg"), None);
        assert_eq!(from_path("icons/key.svg"), None);
    }

    #[test]
    fn the_logo_file_is_the_first_palette_and_the_others_replace_it_whole() {
        assert_eq!(logo(Accent::Plum).trim_end(), LOGO.trim_end());
        for accent in Accent::ALL {
            let svg = logo(accent);
            for color in logo_colors(accent).all() {
                assert!(svg.contains(&hex(color)), "{accent:?} lacks {color:06x}");
            }
            assert_eq!(svg.matches("fill=").count(), 5);
        }
    }
}
