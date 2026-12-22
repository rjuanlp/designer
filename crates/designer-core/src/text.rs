//! Text layout metadata. Measurement belongs to the engine.
use serde::{Deserialize, Serialize};

/// Line height, serialized as `{"unit":"percent","value":120}` or `{"unit":"auto"}`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "unit", content = "value", rename_all = "snake_case")]
pub enum LineHeight {
    /// Font's natural line height.
    #[default]
    Auto,
    /// Percentage of font size.
    Percent(f64),
    /// Document units.
    Pixels(f64),
}
/// Horizontal paragraph alignment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    /// Align left.
    #[default]
    Left,
    /// Center lines.
    Center,
    /// Align right.
    Right,
    /// Justify lines.
    Justify,
}
/// Which bounds follow text measurement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextSizing {
    /// Measure both dimensions without wrapping.
    #[default]
    AutoWidth,
    /// Wrap at the current width and measure height.
    AutoHeight,
    /// Keep the specified bounds.
    Fixed,
}
/// Style shared by the whole text layer; color comes from the node fill.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextStyle {
    /// Font family name.
    pub family: String,
    /// Font size in document units.
    pub size: f64,
    /// CSS weight from 1 through 1000.
    pub weight: u16,
    /// Italic face.
    pub italic: bool,
    /// Distance between baselines.
    pub line_height: LineHeight,
    /// Additional spacing in document units.
    pub letter_spacing: f64,
    /// Paragraph alignment.
    pub align: TextAlign,
    /// Automatic bounds policy.
    pub sizing: TextSizing,
}
impl Default for TextStyle {
    fn default() -> Self {
        Self {
            family: "Segoe UI".into(),
            size: 16.0,
            weight: 400,
            italic: false,
            line_height: LineHeight::Auto,
            letter_spacing: 0.0,
            align: TextAlign::Left,
            sizing: TextSizing::AutoWidth,
        }
    }
}
impl TextStyle {
    /// Whether all style fields are supported and finite.
    pub fn is_valid(&self) -> bool {
        !self.family.trim().is_empty()
            && self.family.chars().count() <= 200
            && (1.0..=1000.0).contains(&self.size)
            && (1..=1000).contains(&self.weight)
            && (-1000.0..=1000.0).contains(&self.letter_spacing)
            && match self.line_height {
                LineHeight::Auto => true,
                LineHeight::Percent(v) => (1.0..=1000.0).contains(&v),
                LineHeight::Pixels(v) => (1.0..=10000.0).contains(&v),
            }
    }
}
