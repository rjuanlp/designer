//! Shadows and blurs of a layer.
use serde::{Deserialize, Serialize};

use crate::{Color, Rect};

/// Most effects a layer may have.
pub const MAX_EFFECTS: usize = 8;
/// Largest blur radius, in document units.
pub const MAX_BLUR: f64 = 1000.0;
/// Farthest a shadow may be moved or grown, in document units.
pub const MAX_SHADOW_REACH: f64 = 10_000.0;

/// What an effect does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectKind {
    /// A shadow behind the layer.
    #[default]
    DropShadow,
    /// A shadow over the layer, cast by its own edges.
    InnerShadow,
    /// The layer and what it holds, out of focus.
    LayerBlur,
    /// What is behind the layer, out of focus.
    BackgroundBlur,
}

impl EffectKind {
    /// Whether it has a color, an offset and a spread.
    pub fn is_shadow(self) -> bool {
        matches!(self, Self::DropShadow | Self::InnerShadow)
    }
}

/// A shadow or a blur.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Effect {
    /// What it does.
    pub kind: EffectKind,
    /// Hidden effects are kept but not drawn.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub visible: bool,
    /// Blur radius, 0 to 1000; the deviation is half of it.
    pub blur: f64,
    /// Color of a shadow.
    #[serde(default = "shade")]
    pub color: Color,
    /// How far right a shadow is moved.
    #[serde(default)]
    pub x: f64,
    /// How far down a shadow is moved.
    #[serde(default)]
    pub y: f64,
    /// How much a shadow grows on every side. Only frames, rectangles and
    /// ellipses use it.
    #[serde(default)]
    pub spread: f64,
}

fn yes() -> bool {
    true
}

fn is_yes(value: &bool) -> bool {
    *value
}

fn shade() -> Color {
    Color {
        r: 0,
        g: 0,
        b: 0,
        a: 64,
    }
}

impl Effect {
    /// An effect with the values it starts with.
    pub fn new(kind: EffectKind) -> Self {
        let shadow = kind.is_shadow();
        Self {
            kind,
            visible: true,
            blur: if shadow { 12.0 } else { 8.0 },
            color: shade(),
            x: 0.0,
            y: if shadow { 4.0 } else { 0.0 },
            spread: 0.0,
        }
    }

    /// Whether its numbers are supported.
    pub fn is_valid(&self) -> bool {
        (0.0..=MAX_BLUR).contains(&self.blur)
            && [self.x, self.y, self.spread]
                .iter()
                .all(|value| value.abs() <= MAX_SHADOW_REACH)
    }

    /// Standard deviation of the blur.
    pub fn deviation(&self) -> f64 {
        self.blur / 2.0
    }

    /// Whether it changes what is drawn.
    pub fn shows(&self) -> bool {
        self.visible
            && if self.kind.is_shadow() {
                self.color.a != 0
            } else {
                self.blur > 0.0
            }
    }

    /// Everything it may paint for a layer with these bounds.
    pub fn area(&self, bounds: Rect) -> Rect {
        let reach = self.deviation() * 3.0;
        match self.kind {
            EffectKind::DropShadow => {
                grown(bounds, reach + self.spread.max(0.0)).translated(self.x, self.y)
            }
            EffectKind::LayerBlur => grown(bounds, reach),
            EffectKind::InnerShadow | EffectKind::BackgroundBlur => bounds,
        }
    }
}

/// A rectangle with every side moved out.
pub fn grown(bounds: Rect, by: f64) -> Rect {
    Rect::new(
        bounds.x - by,
        bounds.y - by,
        (bounds.width + 2.0 * by).max(0.0),
        (bounds.height + 2.0 * by).max(0.0),
    )
}

/// The effects on the way between two lists. Those of the same kind in the
/// same place blend; the others appear and disappear.
pub(crate) fn between(from: &[Effect], to: &[Effect], t: f64) -> Vec<Effect> {
    if t <= 0.0 || from == to {
        return from.to_vec();
    }
    if t >= 1.0 {
        return to.to_vec();
    }
    let gone = |effect: &Effect| Effect {
        blur: if effect.kind.is_shadow() {
            effect.blur
        } else {
            0.0
        },
        color: Color {
            a: 0,
            ..effect.color
        },
        ..*effect
    };
    let shown = |list: &[Effect]| -> Vec<Effect> {
        list.iter()
            .filter(|effect| effect.visible)
            .copied()
            .collect()
    };
    let (from, to) = (shown(from), shown(to));
    let mut result = Vec::new();
    for index in 0..from.len().max(to.len()) {
        let mut blend = |a: Effect, b: Effect| {
            let mix = |a: f64, b: f64| a + (b - a) * t;
            result.push(Effect {
                blur: mix(a.blur, b.blur),
                color: crate::gradient::mix(a.color, b.color, t),
                x: mix(a.x, b.x),
                y: mix(a.y, b.y),
                spread: mix(a.spread, b.spread),
                ..a
            });
        };
        match (from.get(index), to.get(index)) {
            (Some(a), Some(b)) if a.kind == b.kind => blend(*a, *b),
            (a, b) => {
                if let Some(a) = a {
                    blend(*a, gone(a));
                }
                if let Some(b) = b {
                    blend(gone(b), *b);
                }
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_blend_or_fade() {
        let shadow = Effect::new(EffectKind::DropShadow);
        let far = Effect { y: 20.0, ..shadow };
        let blur = Effect::new(EffectKind::LayerBlur);
        assert_eq!(between(&[shadow], &[far], 0.5)[0].y, 12.0);
        assert_eq!(between(&[], &[shadow], 0.5)[0].color.a, 32);
        let crossed = between(&[shadow], &[blur], 0.5);
        assert_eq!((crossed[0].color.a, crossed[1].blur), (32, 4.0));
        assert_eq!(between(&[shadow], &[blur], 1.0), [blur]);
    }

    #[test]
    fn stored_effects_leave_out_what_is_usual() {
        let text = r#"{"kind":"layer_blur","blur":4}"#;
        let effect: Effect = serde_json::from_str(text).expect("valid");
        assert!(effect.visible && effect.is_valid());
        assert!(
            !Effect {
                blur: -1.0,
                ..effect
            }
            .is_valid()
        );
        assert!(
            !Effect {
                x: f64::NAN,
                ..effect
            }
            .is_valid()
        );
    }
}
