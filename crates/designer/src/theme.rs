//! Interface design tokens. Components must take every color and dimension
//! from here; values authored by users are document data, not tokens.

/// Semantic colors of one theme, as `0xRRGGBB` (`shadow` is `0xRRGGBBAA`).
///
/// Surfaces come in tiers so the interface reads in depth rather than as
/// one flat gray: `app` is the recessed window and field wells, `chrome` the
/// bars along the top, `panel` the side panels, and `raised` anything that
/// floats above them, such as tooltips.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    /// Window background behind the panels.
    pub app: u32,
    /// Background of the navigation and tool bars.
    pub chrome: u32,
    /// Side panel and timeline background.
    pub panel: u32,
    /// Surfaces that float above the panels, and the active navigation tab.
    pub raised: u32,
    /// Shadow under raised surfaces, with alpha.
    pub shadow: u32,
    /// Lines between panels and around controls.
    pub border: u32,
    /// Primary text.
    pub text: u32,
    /// Secondary text and inactive labels.
    pub text_muted: u32,
    /// Background of a hovered control.
    pub hover: u32,
    /// Background of the active tool or command: the accent.
    pub selected: u32,
    /// Background of the selected row in a list, a quiet tint of the accent.
    pub selected_soft: u32,
    /// Text on a selected background.
    pub selected_text: u32,
    /// Keyboard focus ring.
    pub focus_ring: u32,
}

/// Dark theme.
pub const DARK: Palette = Palette {
    app: 0x111216,
    chrome: 0x17181c,
    panel: 0x1f2025,
    raised: 0x2c2e35,
    shadow: 0x0000_008c,
    border: 0x2f3138,
    text: 0xf2f4f8,
    text_muted: 0xa4aab6,
    hover: 0x2a2c33,
    selected: 0x4a3fc4,
    selected_soft: 0x342f63,
    selected_text: 0xffffff,
    focus_ring: 0x7fb4ff,
};

/// Light theme.
pub const LIGHT: Palette = Palette {
    app: 0xe2e5eb,
    chrome: 0xeef0f4,
    panel: 0xf9fafc,
    raised: 0xffffff,
    shadow: 0x1a1d_2b2e,
    border: 0xd2d6de,
    text: 0x18191d,
    text_muted: 0x565c69,
    hover: 0xe9ebf1,
    selected: 0x5646d6,
    selected_soft: 0xe3dffb,
    selected_text: 0xffffff,
    focus_ring: 0x0b5fd1,
};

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
    pub const NARROW_BREAKPOINT: f32 = 760.0;

    /// Height of the navigation bar and the tool bar.
    pub const BAR_HEIGHT: f32 = 40.0;
    /// Height of the page list.
    pub const PAGES_HEIGHT: f32 = 96.0;
    /// Width of the layers panel.
    pub const LAYERS_WIDTH: f32 = 248.0;
    /// Width of the inspector panel.
    pub const INSPECTOR_WIDTH: f32 = 264.0;
    /// Height of the expanded components panel, including its header.
    pub const COMPONENTS_HEIGHT: f32 = 260.0;
    /// Height of the expanded timeline, including its header.
    pub const TIMELINE_HEIGHT: f32 = 292.0;
    /// Maximum height for preview controls above the canvas in narrow layouts.
    pub const PREVIEW_CONTROLS_MAX_HEIGHT: f32 = 256.0;
    /// Maximum height of the layer list among the preview controls.
    pub const PREVIEW_LAYERS_MAX_HEIGHT: f32 = 224.0;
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

    /// Corner radius of controls.
    pub const RADIUS: f32 = 6.0;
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
    pub const TEXT_XL: f32 = 24.0;

    /// Side of the logo in the navigation bar.
    pub const LOGO: f32 = 20.0;
    /// Smallest side at which the logo keeps its details.
    pub const LOGO_DETAILED: f32 = 32.0;
    /// Side of the logo on the start screen.
    pub const SPLASH_LOGO: f32 = 104.0;
    /// Width of the start screen's progress bar.
    pub const SPLASH_BAR_WIDTH: f32 = 144.0;
    /// Height of the start screen's progress bar.
    pub const SPLASH_BAR_HEIGHT: f32 = 3.0;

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

    /// WCAG 2 relative luminance of an sRGB color.
    fn luminance(color: u32) -> f64 {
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

    fn contrast(a: u32, b: u32) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_meets_wcag_aa_on_every_surface_in_both_themes() {
        for (name, palette) in [("dark", DARK), ("light", LIGHT)] {
            for (label, foreground, background) in [
                ("text on panel", palette.text, palette.panel),
                ("text on chrome", palette.text, palette.chrome),
                ("text on raised", palette.text, palette.raised),
                ("text on selected row", palette.text, palette.selected_soft),
                (
                    "muted on selected row",
                    palette.text_muted,
                    palette.selected_soft,
                ),
                ("muted on chrome", palette.text_muted, palette.chrome),
                ("muted on raised", palette.text_muted, palette.raised),
                ("text on app", palette.text, palette.app),
                ("text on hover", palette.text, palette.hover),
                ("muted on panel", palette.text_muted, palette.panel),
                ("muted on app", palette.text_muted, palette.app),
                ("selected", palette.selected_text, palette.selected),
            ] {
                let ratio = contrast(foreground, background);
                assert!(ratio >= 4.5, "{name}: {label} contrast is {ratio:.2}");
            }
            // Non-text indicators need 3:1 against what surrounds them.
            for background in [palette.panel, palette.app, palette.chrome, palette.raised] {
                let ratio = contrast(palette.focus_ring, background);
                assert!(ratio >= 3.0, "{name}: focus ring contrast is {ratio:.2}");
            }
        }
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
        assert!(canvas >= 240.0, "canvas would be {canvas} wide");
    }
}
