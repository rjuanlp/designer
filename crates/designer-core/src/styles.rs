//! Local styles: named colors and text styles that layers link to.
//!
//! A layer links its fill, stroke color or text style to a style through
//! [`StyleRefs`]. Every transaction copies each linked style's current value
//! into the layer, before components and layout are resolved, so editing a
//! style updates every layer (and instance) that uses it. Editing a linked
//! property directly unlinks it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Color, Effect, Gradient, Node, NodeKind, SharedNode, Stroke, TextStyle};

/// Most styles of each kind in a document.
pub const MAX_STYLES: usize = 512;
/// Longest style name.
pub const MAX_STYLE_NAME_CHARS: usize = 100;

/// Identifier of a style, unique among the document's styles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StyleId(pub u64);

/// A named color, or a named gradient.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorStyle {
    /// Name shown to the user, such as "Primario/500".
    pub name: String,
    /// The color: the first one of a gradient, which is what a stroke takes.
    pub color: Color,
    /// The gradient a fill takes instead of the color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gradient: Option<Gradient>,
}

/// How a layer looks, whatever its size and place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Look {
    /// Fill color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Color>,
    /// Gradient of the fill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gradient: Option<Gradient>,
    /// Outline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<Stroke>,
    /// Corner radius, from a layer that has corners.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_radius: Option<f64>,
    /// Shadows and blurs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<Effect>,
    /// Opacity, from 0 to 1.
    pub opacity: f64,
    /// Typography, from a text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<TextStyle>,
}

impl Look {
    /// How a layer looks now.
    pub fn of(node: &Node) -> Self {
        Self {
            fill: node.fill,
            gradient: node.gradient.clone(),
            stroke: node.stroke,
            corner_radius: node.kind.corner_radius(),
            effects: node.effects.clone(),
            opacity: node.opacity,
            text: match &node.kind {
                NodeKind::Text { style, .. } => Some(style.clone()),
                _ => None,
            },
        }
    }

    /// Whether every value is acceptable.
    pub fn is_valid(&self) -> bool {
        self.gradient
            .as_ref()
            .is_none_or(|gradient| gradient.is_valid() && self.fill.is_some())
            && self.stroke.is_none_or(|stroke| stroke.is_valid())
            && self
                .corner_radius
                .is_none_or(|radius| radius.is_finite() && radius >= 0.0)
            && self.effects.len() <= crate::MAX_EFFECTS
            && self.effects.iter().all(Effect::is_valid)
            && (0.0..=1.0).contains(&self.opacity)
            && self.text.as_ref().is_none_or(TextStyle::is_valid)
    }

    /// Give a layer this look, as far as its kind has the properties. The
    /// links to styles go, as the values no longer come from them.
    pub(crate) fn give(&self, node: &mut Node) {
        node.opacity = self.opacity;
        node.effects.clone_from(&self.effects);
        if !matches!(node.kind, NodeKind::Group) {
            node.stroke = self.stroke;
            node.styles.stroke = None;
        }
        if !matches!(node.kind, NodeKind::Group | NodeKind::Image { .. }) {
            node.fill = self.fill;
            node.gradient.clone_from(&self.gradient);
            node.styles.fill = None;
        }
        if let (Some(radius), Some(corner)) = (self.corner_radius, node.kind.corner_radius_mut()) {
            *corner = radius;
        }
        if let (Some(text), NodeKind::Text { style, .. }) = (&self.text, &mut node.kind) {
            // The text box mode belongs to the layer.
            let sizing = style.sizing;
            style.clone_from(text);
            style.sizing = sizing;
            node.styles.text = None;
        }
    }
}

/// A named look that can be given to any layer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    /// Name shown to the user.
    pub name: String,
    /// The look.
    pub look: Look,
}

/// A named text style.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextStyleDef {
    /// Name shown to the user, such as "Título/Grande".
    pub name: String,
    /// The typography.
    pub style: TextStyle,
}

/// The document's local styles.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Styles {
    /// Color styles.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub colors: BTreeMap<StyleId, ColorStyle>,
    /// Text styles.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub texts: BTreeMap<StyleId, TextStyleDef>,
    /// Presets.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub presets: BTreeMap<StyleId, Preset>,
}

impl Styles {
    /// Whether there are no styles.
    pub fn is_empty(&self) -> bool {
        self.colors.is_empty() && self.texts.is_empty() && self.presets.is_empty()
    }

    /// The next free identifier.
    pub fn next_id(&self) -> StyleId {
        let max = self
            .colors
            .keys()
            .chain(self.texts.keys())
            .chain(self.presets.keys())
            .map(|id| id.0)
            .max()
            .unwrap_or(0);
        StyleId(max + 1)
    }

    /// Whether names, values and counts are acceptable.
    pub fn is_valid(&self) -> bool {
        let name = |n: &str| !n.trim().is_empty() && n.chars().count() <= MAX_STYLE_NAME_CHARS;
        self.colors.len() <= MAX_STYLES
            && self.texts.len() <= MAX_STYLES
            && self.presets.len() <= MAX_STYLES
            && self
                .colors
                .values()
                .all(|s| name(&s.name) && s.gradient.as_ref().is_none_or(Gradient::is_valid))
            && self
                .presets
                .values()
                .all(|s| name(&s.name) && s.look.is_valid())
            && self
                .texts
                .values()
                .all(|s| name(&s.name) && s.style.is_valid())
            && !self.colors.keys().any(|id| self.texts.contains_key(id))
            && !self
                .presets
                .keys()
                .any(|id| self.colors.contains_key(id) || self.texts.contains_key(id))
    }
}

/// Which property of a layer a style link covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StyleSlot {
    /// Fill color (a color style).
    Fill,
    /// Stroke color (a color style).
    Stroke,
    /// Text style (a text style).
    Text,
}

/// The styles a layer is linked to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StyleRefs {
    /// Color style of the fill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<StyleId>,
    /// Color style of the stroke.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<StyleId>,
    /// Text style.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<StyleId>,
    /// The preset the layer got its look from, while it keeps it. Unlike the
    /// others, changing the preset does not change the layer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<StyleId>,
}

impl StyleRefs {
    /// Whether the layer links no style.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The link in one slot.
    pub fn get(&self, slot: StyleSlot) -> Option<StyleId> {
        match slot {
            StyleSlot::Fill => self.fill,
            StyleSlot::Stroke => self.stroke,
            StyleSlot::Text => self.text,
        }
    }

    /// Replace the link in one slot.
    pub fn set(&mut self, slot: StyleSlot, style: Option<StyleId>) {
        match slot {
            StyleSlot::Fill => self.fill = style,
            StyleSlot::Stroke => self.stroke = style,
            StyleSlot::Text => self.text = style,
        }
    }
}

/// Whether any layer of a tree links a style.
pub(crate) fn linked(nodes: &[SharedNode]) -> bool {
    nodes
        .iter()
        .any(|node| !node.styles.is_empty() || linked(&node.children))
}

/// Copy linked style values into every layer of a tree.
pub(crate) fn apply(nodes: &mut [SharedNode], styles: &Styles) {
    for node in nodes {
        // Only what has a link is written, so the rest stays shared.
        if !linked(std::slice::from_ref(node)) {
            continue;
        }
        let node = &mut **node;
        if let Some(style) = node.styles.fill.and_then(|id| styles.colors.get(&id)) {
            node.fill = Some(style.color);
            node.gradient.clone_from(&style.gradient);
        }
        if let (Some(style), Some(stroke)) = (
            node.styles.stroke.and_then(|id| styles.colors.get(&id)),
            node.stroke.as_mut(),
        ) {
            stroke.color = style.color;
        }
        if let (Some(def), NodeKind::Text { style, .. }) = (
            node.styles.text.and_then(|id| styles.texts.get(&id)),
            &mut node.kind,
        ) {
            // The text box mode belongs to the layer, not the style.
            let sizing = style.sizing;
            *style = def.style.clone();
            style.sizing = sizing;
        }
        apply(&mut node.children, styles);
    }
}

/// Remove links to a deleted style, keeping the layers' current values.
pub(crate) fn unlink(nodes: &mut [SharedNode], id: StyleId) {
    for node in nodes {
        if !linked(std::slice::from_ref(node)) {
            continue;
        }
        for slot in [StyleSlot::Fill, StyleSlot::Stroke, StyleSlot::Text] {
            if node.styles.get(slot) == Some(id) {
                node.styles.set(slot, None);
            }
        }
        if node.styles.preset == Some(id) {
            node.styles.preset = None;
        }
        unlink(&mut node.children, id);
    }
}

/// Whether every link points at a style of the right kind.
pub(crate) fn links_valid(nodes: &[SharedNode], styles: &Styles) -> bool {
    nodes.iter().all(|n| {
        n.styles
            .fill
            .is_none_or(|id| styles.colors.contains_key(&id))
            && n.styles
                .stroke
                .is_none_or(|id| styles.colors.contains_key(&id))
            && n.styles
                .text
                .is_none_or(|id| styles.texts.contains_key(&id))
            && n.styles
                .preset
                .is_none_or(|id| styles.presets.contains_key(&id))
            && links_valid(&n.children, styles)
    })
}

/// How many layers link to each style.
pub fn usage(nodes: &[SharedNode], counts: &mut BTreeMap<StyleId, usize>) {
    for node in nodes {
        for slot in [StyleSlot::Fill, StyleSlot::Stroke, StyleSlot::Text] {
            if let Some(id) = node.styles.get(slot) {
                *counts.entry(id).or_default() += 1;
            }
        }
        usage(&node.children, counts);
    }
}

/// The layers that keep the look a preset gave them, in every page. Layers
/// inside an instance are left out: they follow their main.
pub fn preset_users(
    document: &crate::Document,
    preset: StyleId,
) -> Vec<(crate::PageId, crate::NodeId)> {
    fn walk(
        page: crate::PageId,
        nodes: &[SharedNode],
        preset: StyleId,
        found: &mut Vec<(crate::PageId, crate::NodeId)>,
    ) {
        use crate::ComponentRole::{Copy, Instance};
        for node in nodes {
            if matches!(node.component, Some(Copy { .. } | Instance { .. })) {
                continue;
            }
            if node.styles.preset == Some(preset) {
                found.push((page, node.id));
            }
            walk(page, &node.children, preset, found);
        }
    }
    let mut found = Vec::new();
    for page in &document.pages {
        walk(page.id, &page.nodes, preset, &mut found);
    }
    found
}
