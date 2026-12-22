//! Interface design tokens. Components must take every color and dimension
//! from here; values authored by users are document data, not tokens.

use designer_engine::preferences::Accent;

use crate::strings::Screen;

/// One color family: the band of a mode and the shades derived from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hue {
    /// Header, active tool and main buttons. White reads on it.
    pub band: u32,
    /// The band darkened, for wells on it.
    pub deep: u32,
    /// The band lightened until it reads on the dark panels.
    pub light: u32,
    /// Tint for selected rows in the light theme.
    pub soft_light: u32,
    /// Tint for selected rows in the dark theme.
    pub soft_dark: u32,
}

const fn hue_of(band: u32, deep: u32, light: u32, soft_light: u32, soft_dark: u32) -> Hue {
    Hue {
        band,
        deep,
        light,
        soft_light,
        soft_dark,
    }
}

const PLUM: Hue = hue_of(0x4f2065, 0x371647, 0xb29dbb, 0xe8e2eb, 0x3c353f);
const PINK: Hue = hue_of(0xc4164f, 0x890f37, 0xe28ba7, 0xf7e1e8, 0x45313b);
const AMBER: Hue = hue_of(0xa05000, 0x703800, 0xc89a6b, 0xf3e8de, 0x40342f);
const TEAL: Hue = hue_of(0x0d4f54, 0x09373b, 0x8babad, 0xe0e8e9, 0x34383c);
const CORAL: Hue = hue_of(0xbc3d12, 0x842b0d, 0xd9927a, 0xf6e6e0, 0x433332);
const OCHRE: Hue = hue_of(0x7f5600, 0x593c00, 0xb7a070, 0xeee9de, 0x3d3630);
const RASPBERRY: Hue = hue_of(0x8e1140, 0x630c2d, 0xcb92a7, 0xf0e0e6, 0x41333b);
const ROSE: Hue = hue_of(0xc9184f, 0x8d1137, 0xe387a3, 0xf8e1e8, 0x45313a);
const COPPER: Hue = hue_of(0x9a4e00, 0x6c3700, 0xc69c70, 0xf2e8de, 0x403530);

/// The color family of a mode in a theme.
pub fn hue(accent: Accent, mode: Screen) -> Hue {
    let [design, animate, prototype] = match accent {
        Accent::Plum => [PLUM, PINK, AMBER],
        Accent::Sea => [TEAL, CORAL, OCHRE],
        Accent::Raspberry => [RASPBERRY, ROSE, COPPER],
        Accent::Cream => [PINK, AMBER, PLUM],
    };
    match mode {
        Screen::Design => design,
        Screen::Animate => animate,
        Screen::Preview => prototype,
    }
}

/// Semantic colors, as `0xRRGGBB` (`shadow` is `0xRRGGBBAA`).
///
/// Surfaces come in tiers so the interface reads in depth: `app` is the
/// recessed area around the canvas, `panel` the side panels and windows,
/// `well` the fields sunk into them and `raised` what floats above.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    /// Window background behind the panels.
    pub app: u32,
    /// Side panels, timeline and floating windows.
    pub panel: u32,
    /// Fields and groups of options.
    pub well: u32,
    /// Heading rows inside a panel.
    pub row: u32,
    /// Surfaces that float above the canvas, such as the tool bar.
    pub raised: u32,
    /// Shadow under raised surfaces, with alpha.
    pub shadow: u32,
    /// Darkening behind a floating window, with alpha.
    pub scrim: u32,
    /// Lines between panels and around controls.
    pub border: u32,
    /// Primary text.
    pub text: u32,
    /// Secondary text and inactive labels.
    pub text_muted: u32,
    /// Background of a hovered control.
    pub hover: u32,
    /// The mode's color: header, active tool and main buttons.
    pub selected: u32,
    /// The same color, darkened, for wells on the header.
    pub selected_deep: u32,
    /// Background of the selected row in a list, a quiet tint of the accent.
    pub selected_soft: u32,
    /// Text on a selected background.
    pub selected_text: u32,
    /// The mode's color for icons, curves and lines on the panels.
    pub accent: u32,
    /// Keyboard focus ring.
    pub focus_ring: u32,
}

impl Palette {
    /// The colors of a theme while in a mode.
    pub fn new(accent: Accent, mode: Screen, dark: bool) -> Self {
        let hue = hue(accent, mode);
        let base = if dark { DARK } else { LIGHT };
        Self {
            selected: hue.band,
            selected_deep: hue.deep,
            selected_soft: if dark { hue.soft_dark } else { hue.soft_light },
            accent: if dark { hue.light } else { hue.band },
            ..base
        }
    }

    /// The same roles for controls placed on the header's band, whose names
    /// also appear over it.
    pub fn on_band(self) -> Self {
        Self {
            well: self.selected_deep,
            raised: self.selected_deep,
            border: self.selected_deep,
            hover: self.selected_deep,
            text: 0xffffff,
            text_muted: 0xffffff,
            focus_ring: 0xffffff,
            ..self
        }
    }

    /// The colors between two palettes, while one replaces the other.
    /// Shadows carry alpha and change at once.
    pub fn mix(self, to: Self, at: f32) -> Self {
        let c = |from, to| mix(from, to, at);
        Self {
            app: c(self.app, to.app),
            panel: c(self.panel, to.panel),
            well: c(self.well, to.well),
            row: c(self.row, to.row),
            raised: c(self.raised, to.raised),
            shadow: to.shadow,
            scrim: to.scrim,
            border: c(self.border, to.border),
            text: c(self.text, to.text),
            text_muted: c(self.text_muted, to.text_muted),
            hover: c(self.hover, to.hover),
            selected: c(self.selected, to.selected),
            selected_deep: c(self.selected_deep, to.selected_deep),
            selected_soft: c(self.selected_soft, to.selected_soft),
            selected_text: c(self.selected_text, to.selected_text),
            accent: c(self.accent, to.accent),
            focus_ring: c(self.focus_ring, to.focus_ring),
        }
    }
}

/// Neutrals of the dark theme.
const DARK: Palette = Palette {
    app: 0x131114,
    panel: 0x1e1b20,
    well: 0x2b272e,
    row: 0x242026,
    raised: 0x2c282f,
    shadow: 0x0000_008c,
    scrim: 0x0000_008c,
    border: 0x37323a,
    text: 0xf5f2f6,
    text_muted: 0xada6b1,
    hover: 0x343038,
    selected: PLUM.band,
    selected_deep: PLUM.deep,
    selected_soft: PLUM.soft_dark,
    selected_text: 0xffffff,
    accent: PLUM.light,
    focus_ring: 0x7fb4ff,
};

/// Neutrals of the light theme.
const LIGHT: Palette = Palette {
    app: 0xe3e1e4,
    panel: 0xffffff,
    well: 0xf2f0f3,
    row: 0xf7f5f8,
    raised: 0xffffff,
    shadow: 0x1b17_1d33,
    scrim: 0x0000_0066,
    border: 0xdddadf,
    text: 0x1b171d,
    text_muted: 0x5f5863,
    hover: 0xe9e6eb,
    selected: PLUM.band,
    selected_deep: PLUM.deep,
    selected_soft: PLUM.soft_light,
    selected_text: 0xffffff,
    accent: PLUM.band,
    focus_ring: 0x0b5fd1,
};

/// The color between two others, from 0 to 1.
pub fn mix(from: u32, to: u32, at: f32) -> u32 {
    let at = at.clamp(0.0, 1.0);
    [16, 8, 0].into_iter().fold(0, |color, shift| {
        let (a, b) = ((from >> shift) & 0xff, (to >> shift) & 0xff);
        let channel = (a as f32 + (b as f32 - a as f32) * at).round() as u32;
        color | (channel << shift)
    })
}

/// WCAG 2 relative luminance of an sRGB color.
pub fn luminance(color: u32) -> f64 {
    let channel = |shift: u32| {
        let value = f64::from((color >> shift) & 0xff) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

/// Dimensions in logical pixels.
pub mod metrics {
    /// Initial window size.
    pub const WINDOW_WIDTH: f32 = 1440.0;
    /// Initial window height.
    pub const WINDOW_HEIGHT: f32 = 900.0;
    /// Smallest supported window width.
    pub const MIN_WINDOW_WIDTH: f32 = 390.0;
    /// Smallest supported window height.
    pub const MIN_WINDOW_HEIGHT: f32 = 560.0;
    /// Below this width the side panels and canvas are shown one at a time.
    pub const NARROW_BREAKPOINT: f32 = 840.0;

    /// Height of the header.
    pub const HEADER_HEIGHT: f32 = 48.0;
    /// Height of a panel's heading.
    pub const BAR_HEIGHT: f32 = 40.0;
    /// Thickness of the floating tool bar.
    pub const TOOLBAR: f32 = 44.0;
    /// Side of a tool in the floating tool bar.
    pub const TOOL: f32 = 32.0;
    /// Distance from the start of one tool to the next.
    pub const TOOL_PITCH: f32 = 36.0;
    /// Length of the handle that drags the tool bar.
    pub const TOOLBAR_HANDLE: f32 = 24.0;
    /// Free space between the canvas edge and what floats over it.
    pub const FLOAT_MARGIN: f32 = 16.0;
    /// Height of the page list.
    pub const PAGES_HEIGHT: f32 = 96.0;
    /// Width of the layers panel.
    pub const LAYERS_WIDTH: f32 = 248.0;
    /// Width of the inspector panel.
    pub const INSPECTOR_WIDTH: f32 = 272.0;
    /// Height of the expanded components panel, including its header.
    pub const COMPONENTS_HEIGHT: f32 = 260.0;
    /// Height of the expanded timeline, including its header.
    pub const TIMELINE_HEIGHT: f32 = 272.0;
    /// Height of a list row and of a control.
    pub const ROW_HEIGHT: f32 = 28.0;
    /// Indentation per tree level.
    pub const INDENT: f32 = 14.0;
    /// Side of a color swatch.
    pub const SWATCH: f32 = 16.0;
    /// Width kept for the zoom percentage so the tool bar does not shift.
    pub const ZOOM_LABEL_WIDTH: f32 = 56.0;
    /// Side of an interface icon.
    pub const ICON: f32 = 16.0;
    /// Side of an icon that marks a row, such as a layer's component role.
    pub const ICON_SMALL: f32 = 12.0;
    /// Width of a property label column.
    pub const LABEL_WIDTH: f32 = 84.0;

    /// Spacing scale.
    pub const SPACE_XS: f32 = 4.0;
    /// Spacing scale.
    pub const SPACE_S: f32 = 8.0;
    /// Spacing scale.
    pub const SPACE_M: f32 = 12.0;
    /// Spacing scale.
    pub const SPACE_L: f32 = 24.0;
    /// Spacing scale.
    pub const SPACE_XL: f32 = 32.0;

    /// Corner radius of fields.
    pub const RADIUS_FIELD: f32 = 5.0;
    /// Corner radius of controls.
    pub const RADIUS: f32 = 6.0;
    /// Corner radius of the floating tool bar.
    pub const RADIUS_L: f32 = 10.0;
    /// Corner radius of floating windows.
    pub const RADIUS_XL: f32 = 14.0;
    /// Vertical offset of the shadow under a raised surface.
    pub const SHADOW_OFFSET: f32 = 4.0;
    /// Blur of the shadow under a raised surface.
    pub const SHADOW_BLUR: f32 = 12.0;

    /// Type scale.
    pub const TEXT_S: f32 = 12.0;
    /// Fixed command status row, independent of message length.
    pub const STATUS_HEIGHT: f32 = 28.0;
    /// Type scale.
    pub const TEXT_M: f32 = 13.0;
    /// Type scale.
    pub const TEXT_L: f32 = 18.0;
    /// Type scale.
    pub const TEXT_XL: f32 = 26.0;

    /// Side of the logo in the header.
    pub const LOGO: f32 = 26.0;
    /// Side of the logo on the start screen.
    pub const SPLASH_LOGO: f32 = 240.0;
    /// Size of the name on the start screen.
    pub const SPLASH_NAME: f32 = 38.0;

    /// Free space kept around the page content when it is fitted to the
    /// canvas, in physical pixels.
    pub const CANVAS_MARGIN: f64 = 48.0;
}

/// How the workspace arranges its panels for a window width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutMode {
    /// Layers, canvas and inspector side by side.
    Wide,
    /// One of them at a time, chosen with a switcher.
    Narrow,
}

/// Choose the workspace layout for a window width in logical pixels.
pub fn layout_mode(window_width: f32) -> LayoutMode {
    if window_width < metrics::NARROW_BREAKPOINT {
        LayoutMode::Narrow
    } else {
        LayoutMode::Wide
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: u32, b: u32) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_meets_wcag_aa_on_every_surface_in_every_theme() {
        for (accent, mode, dark) in Accent::ALL.into_iter().flat_map(|accent| {
            Screen::ALL
                .into_iter()
                .flat_map(move |mode| [(accent, mode, false), (accent, mode, true)])
        }) {
            let palette = Palette::new(accent, mode, dark);
            let name = format!("{accent:?} {mode:?} dark={dark}");
            for (label, foreground, background) in [
                ("text on panel", palette.text, palette.panel),
                ("text on well", palette.text, palette.well),
                ("text on raised", palette.text, palette.raised),
                ("text on selected row", palette.text, palette.selected_soft),
                (
                    "muted on selected row",
                    palette.text_muted,
                    palette.selected_soft,
                ),
                ("muted on well", palette.text_muted, palette.well),
                ("muted on raised", palette.text_muted, palette.raised),
                ("text on app", palette.text, palette.app),
                ("text on hover", palette.text, palette.hover),
                ("muted on panel", palette.text_muted, palette.panel),
                ("muted on app", palette.text_muted, palette.app),
                ("text on row", palette.text, palette.row),
                ("selected", palette.selected_text, palette.selected),
                ("text on deep", palette.selected_text, palette.selected_deep),
                ("mode on its tab", palette.selected, 0xffffff),
                ("accent on panel", palette.accent, palette.panel),
                (
                    "accent on selected row",
                    palette.accent,
                    palette.selected_soft,
                ),
            ] {
                let ratio = contrast(foreground, background);
                assert!(ratio >= 4.5, "{name}: {label} contrast is {ratio:.2}");
            }
            // Non-text indicators need 3:1 against what surrounds them.
            for background in [palette.panel, palette.app, palette.well, palette.raised] {
                let ratio = contrast(palette.focus_ring, background);
                assert!(ratio >= 3.0, "{name}: focus ring contrast is {ratio:.2}");
            }
        }
    }

    #[test]
    fn mixing_reaches_both_ends() {
        assert_eq!(mix(0x123456, 0xfedcba, 0.0), 0x123456);
        assert_eq!(mix(0x123456, 0xfedcba, 1.0), 0xfedcba);
        assert_eq!(mix(0x000000, 0xffffff, 0.5), 0x808080);
    }

    #[test]
    fn narrow_layout_applies_at_phone_width_only() {
        assert_eq!(layout_mode(metrics::MIN_WINDOW_WIDTH), LayoutMode::Narrow);
        assert_eq!(layout_mode(metrics::NARROW_BREAKPOINT), LayoutMode::Wide);
        assert_eq!(layout_mode(metrics::WINDOW_WIDTH), LayoutMode::Wide);
    }

    #[test]
    fn side_panels_fit_beside_a_usable_canvas_in_wide_layout() {
        let canvas = metrics::NARROW_BREAKPOINT - metrics::LAYERS_WIDTH - metrics::INSPECTOR_WIDTH;
        assert!(canvas >= 300.0, "canvas would be {canvas} wide");
    }
}
