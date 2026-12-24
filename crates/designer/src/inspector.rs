//! Pure inspector values and transaction construction.
use designer_core::{
    Color, ComponentRole, Document, FillOverride, HorizontalConstraint, ImageScaleMode,
    LayoutAlign, LayoutDirection, LayoutJustify, LineHeight, Node, NodeId, NodeKind, NodeOverride,
    Operation, Padding, Page, PrototypeStateId, Rect, SharedNode, Stroke, StrokeOverride,
    TextAlign, TextSizing, TextStyle, VerticalConstraint,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Field {
    Name,
    X,
    Y,
    Width,
    Height,
    Radius,
    Opacity,
    Fill,
    Visible,
    Locked,
    Clips,
    StrokeColor,
    StrokeWidth,
    FontFamily,
    FontSize,
    FontWeight,
    Italic,
    LineHeight,
    LetterSpacing,
    Gap,
    Padding,
    Variants,
    /// Degrees, clockwise.
    Rotation,
}

impl Field {
    pub(crate) const ALL: [Self; 23] = [
        Self::Name,
        Self::X,
        Self::Y,
        Self::Width,
        Self::Height,
        Self::Radius,
        Self::Opacity,
        Self::Fill,
        Self::Visible,
        Self::Locked,
        Self::Clips,
        Self::StrokeColor,
        Self::StrokeWidth,
        Self::FontFamily,
        Self::FontSize,
        Self::FontWeight,
        Self::Italic,
        Self::LineHeight,
        Self::LetterSpacing,
        Self::Gap,
        Self::Padding,
        Self::Variants,
        Self::Rotation,
    ];
    pub(crate) fn available(self, node: &Node) -> bool {
        match self {
            // Text strokes are not rendered yet.
            Self::StrokeColor | Self::StrokeWidth => {
                !matches!(node.kind, NodeKind::Group | NodeKind::Text { .. })
            }
            Self::Radius => node.kind.corner_radius().is_some(),
            Self::Clips => matches!(node.kind, NodeKind::Frame { .. }),
            // Image nodes ignore their fill.
            Self::Fill => !matches!(node.kind, NodeKind::Image { .. }),
            Self::FontFamily
            | Self::FontSize
            | Self::FontWeight
            | Self::Italic
            | Self::LineHeight
            | Self::LetterSpacing => matches!(node.kind, NodeKind::Text { .. }),
            Self::Gap | Self::Padding => node.layout.auto.is_some(),
            Self::Variants => matches!(node.component, Some(ComponentRole::Main { .. })),
            _ => true,
        }
    }
    pub(crate) fn value(self, node: &Node) -> String {
        if let NodeKind::Text { style, .. } = &node.kind {
            match self {
                Self::FontFamily => return style.family.clone(),
                Self::FontSize => return number(style.size),
                Self::FontWeight => return weight_label(style.weight),
                Self::Italic => return style.italic.to_string(),
                Self::LineHeight => return line_height_label(style.line_height),
                Self::LetterSpacing => return number(style.letter_spacing),
                _ => {}
            }
        }
        match self {
            Self::FontFamily
            | Self::FontSize
            | Self::FontWeight
            | Self::Italic
            | Self::LineHeight
            | Self::LetterSpacing => String::new(),
            Self::Gap => node.layout.auto.map_or_else(String::new, |a| number(a.gap)),
            Self::Variants => match &node.component {
                Some(ComponentRole::Main { properties }) => variant_label(properties),
                _ => String::new(),
            },
            Self::Padding => node
                .layout
                .auto
                .map_or_else(String::new, |a| padding_label(a.padding)),
            Self::StrokeColor => node
                .stroke
                .map_or_else(String::new, |s| color_text(s.color)),
            Self::StrokeWidth => node.stroke.map_or_else(String::new, |s| number(s.width)),
            Self::Name => node.name.clone(),
            Self::X => number(node.bounds.x),
            Self::Y => number(node.bounds.y),
            Self::Width => number(node.bounds.width),
            Self::Height => number(node.bounds.height),
            Self::Radius => node.kind.corner_radius().map_or_else(String::new, number),
            Self::Opacity => number(node.opacity * 100.0),
            Self::Rotation => format!("{}°", number(node.rotation)),
            Self::Fill => match &node.gradient {
                Some(gradient) => crate::strings::gradient_name(gradient.kind).into(),
                None => node.fill.map_or_else(String::new, color_text),
            },
            Self::Visible => node.visible.to_string(),
            Self::Locked => node.locked.to_string(),
            Self::Clips => matches!(
                node.kind,
                NodeKind::Frame {
                    clips_content: true,
                    corner_radius: 0.0,
                }
            )
            .to_string(),
        }
    }
}

impl Field {
    /// Whether the field is an on/off toggle instead of a text field.
    pub(crate) fn is_toggle(self) -> bool {
        matches!(
            self,
            Self::Visible | Self::Locked | Self::Clips | Self::Italic
        )
    }

    /// Whether the field changes structure that a layer inside an instance
    /// takes from its main component, so it cannot be edited there.
    pub(crate) fn follows_main(self) -> bool {
        matches!(
            self,
            Self::Name
                | Self::X
                | Self::Y
                | Self::Width
                | Self::Height
                | Self::Rotation
                | Self::Radius
                | Self::Clips
                | Self::Gap
                | Self::Padding
                | Self::Variants
        )
    }

    /// Whether the field can be edited on this node: unlocked (except the
    /// lock itself) and, inside an instance, not structural.
    pub(crate) fn editable_on(self, node: &Node) -> bool {
        (!node.locked || self == Self::Locked) && !(is_copy(node) && self.follows_main())
    }

    /// Whether the field holds a number that can be adjusted by dragging or
    /// with the arrow keys.
    pub(crate) fn is_numeric(self) -> bool {
        matches!(
            self,
            Self::X
                | Self::Y
                | Self::Width
                | Self::Height
                | Self::Rotation
                | Self::Radius
                | Self::Opacity
                | Self::StrokeWidth
                | Self::FontSize
                | Self::FontWeight
                | Self::LineHeight
                | Self::LetterSpacing
                | Self::Gap
                | Self::Padding
        )
    }

    /// Whether a prototype state can override the field.
    pub(crate) fn overridable(self) -> bool {
        matches!(
            self,
            Self::X
                | Self::Y
                | Self::Width
                | Self::Height
                | Self::Rotation
                | Self::Fill
                | Self::StrokeColor
                | Self::StrokeWidth
                | Self::Radius
                | Self::Opacity
                | Self::Visible
        )
    }
}

/// Stroke given by the pen tool and by "add stroke". A mid gray stays
/// visible on both the dark canvas and light frames.
pub(crate) const DEFAULT_STROKE: Stroke = Stroke {
    color: Color::rgb(140, 140, 140),
    width: 2.0,
    align: designer_core::StrokeAlign::Center,
    sides: designer_core::StrokeSides::ALL,
};

/// [`DEFAULT_STROKE`] color as typed in the inspector.
pub(crate) const DEFAULT_STROKE_HEX: &str = "#8C8C8C";

pub(crate) const DEFAULT_FILL: &str = "#C4C4C4";

/// A number with at most two decimals and no useless fraction, as shown in a
/// field.
pub(crate) fn number(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    // Avoid showing "-0".
    format!("{}", if rounded == 0.0 { 0.0 } else { rounded })
}

/// Named CSS weights, in Spanish and English.
const WEIGHT_NAMES: [(u16, &str, &str); 9] = [
    (100, "Delgada", "Thin"),
    (200, "Extrafina", "Extra Light"),
    (300, "Fina", "Light"),
    (400, "Normal", "Regular"),
    (500, "Media", "Medium"),
    (600, "Seminegrita", "Semi Bold"),
    (700, "Negrita", "Bold"),
    (800, "Extranegrita", "Extra Bold"),
    (900, "Negra", "Black"),
];

/// "400 Normal" for named weights, the bare number otherwise.
pub(crate) fn weight_label(weight: u16) -> String {
    let name = WEIGHT_NAMES.iter().find(|(w, ..)| *w == weight);
    name.map_or_else(
        || weight.to_string(),
        |(w, spanish, english)| {
            format!("{w} {}", designer_engine::language::pick(spanish, english))
        },
    )
}

/// A weight typed as a number ("600"), a name ("negrita") or both.
pub(crate) fn parse_weight(input: &str) -> Option<u16> {
    let input = input.trim();
    let first = input.split_whitespace().next()?;
    if let Ok(weight) = first.parse::<f64>() {
        let weight = weight.round();
        return (1.0..=1000.0).contains(&weight).then_some(weight as u16);
    }
    let lower = input.to_lowercase();
    WEIGHT_NAMES
        .iter()
        .find(|(_, spanish, english)| {
            spanish.to_lowercase() == lower || english.to_lowercase() == lower
        })
        .map(|(w, ..)| *w)
}

/// "Auto", "120%" or "24".
pub(crate) fn line_height_label(line_height: LineHeight) -> String {
    match line_height {
        LineHeight::Auto => "Auto".into(),
        LineHeight::Percent(p) => format!("{}%", number(p)),
        LineHeight::Pixels(px) => number(px),
    }
}

/// Parse "auto", "120%" or a size in document units.
pub(crate) fn parse_line_height(input: &str) -> Option<LineHeight> {
    let input = input.trim();
    if input.is_empty() || input.eq_ignore_ascii_case("auto") {
        return Some(LineHeight::Auto);
    }
    let (digits, percent) = match input.strip_suffix('%') {
        Some(digits) => (digits.trim(), true),
        None => (input, false),
    };
    let value: f64 = digits.replace(',', ".").parse().ok()?;
    if percent {
        (1.0..=1000.0)
            .contains(&value)
            .then_some(LineHeight::Percent(value))
    } else {
        (1.0..=10000.0)
            .contains(&value)
            .then_some(LineHeight::Pixels(value))
    }
}

/// A color as typed in a field: the opacity only when it has some.
pub(crate) fn color_text(color: Color) -> String {
    if color.a == 255 {
        color.hex()
    } else {
        format!("{}{:02X}", color.hex(), color.a)
    }
}

/// A color typed as `#RRGGBB` or `#RRGGBBAA`; the `#` is optional.
pub(crate) fn parse_color(input: &str) -> Option<Color> {
    let input = input.trim();
    let hex = input.strip_prefix('#').unwrap_or(input);
    if !matches!(hex.len(), 6 | 8) || !hex.is_ascii() {
        return None;
    }
    let v = u32::from_str_radix(hex, 16).ok()?;
    let v = if hex.len() == 6 { (v << 8) | 255 } else { v };
    Some(Color {
        r: (v >> 24) as u8,
        g: (v >> 16) as u8,
        b: (v >> 8) as u8,
        a: v as u8,
    })
}

/// Variant properties as typed in the inspector: "Estado=Hover, Tamaño=L".
pub(crate) fn variant_label(properties: &std::collections::BTreeMap<String, String>) -> String {
    properties
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Parse "Name=Value, Name=Value"; an empty text clears the properties.
pub(crate) fn parse_variants(input: &str) -> Option<std::collections::BTreeMap<String, String>> {
    let mut properties = std::collections::BTreeMap::new();
    for pair in input.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (key, value) = pair.split_once('=')?;
        let (key, value) = (key.trim(), value.trim());
        if key.is_empty() || value.is_empty() || properties.contains_key(key) {
            return None;
        }
        properties.insert(key.to_owned(), value.to_owned());
    }
    designer_core::components::valid_properties(&properties).then_some(properties)
}

/// The variants of a component set: each main's id and properties.
pub(crate) fn variants(set: &Node) -> Vec<(NodeId, std::collections::BTreeMap<String, String>)> {
    set.children
        .iter()
        .filter_map(|n| match &n.component {
            Some(ComponentRole::Main { properties }) => Some((n.id, properties.clone())),
            _ => None,
        })
        .collect()
}

/// Every property of a set's variants and the values it takes, in order.
pub(crate) fn variant_axes(set: &Node) -> Vec<(String, Vec<String>)> {
    let mut axes: Vec<(String, Vec<String>)> = Vec::new();
    for (_, properties) in variants(set) {
        for (key, value) in properties {
            match axes.iter_mut().find(|(k, _)| *k == key) {
                Some((_, values)) => {
                    if !values.contains(&value) {
                        values.push(value);
                    }
                }
                None => axes.push((key, vec![value])),
            }
        }
    }
    axes
}

/// The variant to switch to when one property changes: the one with that
/// value that keeps most of the other current values.
pub(crate) fn pick_variant(set: &Node, current: NodeId, key: &str, value: &str) -> Option<NodeId> {
    let all = variants(set);
    let now = all.iter().find(|(id, _)| *id == current)?.1.clone();
    all.into_iter()
        .filter(|(_, p)| p.get(key).map(String::as_str) == Some(value))
        .max_by_key(|(id, p)| {
            let shared = p
                .iter()
                .filter(|(k, v)| k.as_str() != key && now.get(*k) == Some(v))
                .count();
            // Prefer more shared values, then document order.
            (shared, std::cmp::Reverse(id.0))
        })
        .map(|(id, _)| id)
}

/// "10" when every side is equal, "10 20" for vertical and horizontal, or
/// "top right bottom left".
pub(crate) fn padding_label(p: Padding) -> String {
    if p.top == p.right && p.top == p.bottom && p.top == p.left {
        number(p.top)
    } else if p.top == p.bottom && p.left == p.right {
        format!("{} {}", number(p.top), number(p.left))
    } else {
        format!(
            "{} {} {} {}",
            number(p.top),
            number(p.right),
            number(p.bottom),
            number(p.left)
        )
    }
}

/// Parse one, two or four non-negative numbers, as CSS padding.
pub(crate) fn parse_padding(input: &str) -> Option<Padding> {
    let values: Vec<f64> = input
        .split(|c: char| c.is_whitespace() || c == ';')
        .filter(|s| !s.is_empty())
        .map(|s| s.replace(',', ".").parse::<f64>().ok())
        .collect::<Option<_>>()?;
    if values.iter().any(|v| !v.is_finite() || *v < 0.0) {
        return None;
    }
    Some(match values[..] {
        [all] => Padding::all(all),
        [vertical, horizontal] => Padding {
            top: vertical,
            right: horizontal,
            bottom: vertical,
            left: horizontal,
        },
        [top, right, bottom, left] => Padding {
            top,
            right,
            bottom,
            left,
        },
        _ => return None,
    })
}

fn text_style(node: &Node) -> Option<&TextStyle> {
    match &node.kind {
        NodeKind::Text { style, .. } => Some(style),
        _ => None,
    }
}

pub(crate) fn operation(
    page: &Page,
    id: NodeId,
    field: Field,
    input: &str,
) -> Result<Operation, ()> {
    let n = page.node(id).ok_or(())?;
    if !field.available(n) || (n.locked && field != Field::Locked) {
        return Err(());
    }
    let input = input.trim();
    let number = || -> Result<f64, ()> {
        let v: f64 = input.replace(',', ".").parse().map_err(|_| ())?;
        if v.is_finite() { Ok(v) } else { Err(()) }
    };
    let boolean = || input.parse::<bool>().map_err(|_| ());
    let page = page.id;
    let node = id;
    Ok(match field {
        Field::Name => {
            if input.is_empty() || input.chars().count() > 256 {
                return Err(());
            }
            Operation::SetName {
                page,
                node,
                name: input.into(),
            }
        }
        Field::X | Field::Y | Field::Width | Field::Height => {
            let v = number()?;
            if matches!(field, Field::Width | Field::Height) && v < 0.0 {
                return Err(());
            }
            let mut bounds = n.bounds;
            match field {
                Field::X => bounds.x = v,
                Field::Y => bounds.y = v,
                Field::Width => bounds.width = v,
                _ => bounds.height = v,
            }
            if matches!(field, Field::Width | Field::Height) {
                bounds = designer_core::turn::resized(n.bounds, bounds, n.rotation);
            }
            Operation::SetBounds { page, node, bounds }
        }
        Field::Rotation => {
            let input = input.trim_end_matches('°').trim_end();
            let rotation: f64 = input.replace(',', ".").parse().map_err(|_| ())?;
            if !rotation.is_finite() || rotation.abs() > designer_core::MAX_ROTATION {
                return Err(());
            }
            Operation::SetRotation {
                page,
                node,
                rotation,
            }
        }
        Field::Radius => {
            let corner_radius = number()?;
            if corner_radius < 0.0 {
                return Err(());
            }
            Operation::SetCornerRadius {
                page,
                node,
                corner_radius,
            }
        }
        Field::Opacity => {
            let opacity = number()? / 100.0;
            if !(0.0..=1.0).contains(&opacity) {
                return Err(());
            }
            Operation::SetOpacity {
                page,
                node,
                opacity,
            }
        }
        // An empty width, like an empty color, means no stroke.
        Field::StrokeWidth if input.is_empty() => Operation::SetStroke {
            page,
            node,
            stroke: None,
        },
        Field::StrokeWidth => {
            let width = number()?;
            if width <= 0.0 || width > 1000.0 {
                return Err(());
            }
            Operation::SetStroke {
                page,
                node,
                stroke: Some(Stroke {
                    width,
                    ..n.stroke.unwrap_or(DEFAULT_STROKE)
                }),
            }
        }
        Field::Fill | Field::StrokeColor => {
            let fill = if input.is_empty() {
                None
            } else {
                Some(parse_color(input).ok_or(())?)
            };
            if field == Field::StrokeColor {
                Operation::SetStroke {
                    page,
                    node,
                    stroke: fill.map(|color| Stroke {
                        color,
                        ..n.stroke.unwrap_or(DEFAULT_STROKE)
                    }),
                }
            } else {
                Operation::SetFill { page, node, fill }
            }
        }
        Field::Visible => Operation::SetVisible {
            page,
            node,
            visible: boolean()?,
        },
        Field::Locked => Operation::SetLocked {
            page,
            node,
            locked: boolean()?,
        },
        Field::Clips => Operation::SetClipsContent {
            page,
            node,
            clips_content: boolean()?,
        },
        Field::FontFamily
        | Field::FontSize
        | Field::FontWeight
        | Field::Italic
        | Field::LineHeight
        | Field::LetterSpacing => {
            let mut style = text_style(n).ok_or(())?.clone();
            match field {
                Field::FontFamily => {
                    if input.is_empty() || input.chars().count() > 200 {
                        return Err(());
                    }
                    style.family = input.into();
                }
                Field::FontSize => style.size = number()?,
                Field::FontWeight => style.weight = parse_weight(input).ok_or(())?,
                Field::Italic => style.italic = boolean()?,
                Field::LineHeight => style.line_height = parse_line_height(input).ok_or(())?,
                _ => style.letter_spacing = number()?,
            }
            if !style.is_valid() {
                return Err(());
            }
            Operation::SetTextStyle { page, node, style }
        }
        Field::Variants => Operation::SetVariantProperties {
            page,
            node,
            properties: parse_variants(input).ok_or(())?,
        },
        Field::Gap | Field::Padding => {
            let mut layout = n.layout;
            let auto = layout.auto.as_mut().ok_or(())?;
            if field == Field::Gap {
                let gap = number()?;
                if gap.abs() > designer_core::layout::MAX_SPACING {
                    return Err(());
                }
                auto.gap = gap;
            } else {
                auto.padding = parse_padding(input).ok_or(())?;
            }
            Operation::SetLayout { page, node, layout }
        }
    })
}

/// Pointer travel, in logical pixels, before a press on a label becomes a
/// drag adjustment.
pub(crate) const SCRUB_THRESHOLD: f32 = 3.0;

/// The number a numeric field adjusts from, and whether it is a percentage
/// (line height). `None` when the field holds no number, such as an empty
/// stroke width or an automatic line height.
pub(crate) fn numeric_value(field: Field, node: &Node) -> Option<(f64, bool)> {
    if !field.is_numeric() || !field.available(node) {
        return None;
    }
    if field == Field::LineHeight {
        return match text_style(node)?.line_height {
            LineHeight::Auto => None,
            LineHeight::Percent(p) => Some((p, true)),
            LineHeight::Pixels(px) => Some((px, false)),
        };
    }
    let value = match field {
        Field::Opacity => node.opacity * 100.0,
        Field::Rotation => node.rotation,
        Field::StrokeWidth => node.stroke?.width,
        Field::FontWeight => f64::from(text_style(node)?.weight),
        Field::Padding => {
            let p = node.layout.auto?.padding;
            (p.top == p.right && p.top == p.bottom && p.top == p.left).then_some(p.top)?
        }
        _ => field.value(node).parse().ok()?,
    };
    value.is_finite().then_some((value, false))
}

/// How much each unit of a drag counts.
pub(crate) fn scrub_step(shift: bool, alt: bool) -> f64 {
    if shift {
        10.0
    } else if alt {
        0.1
    } else {
        1.0
    }
}

/// The number of a field after a step up or down, as it is written.
pub(crate) fn stepped(node: &Node, field: Field, by: f64) -> Option<String> {
    let (value, percent) = numeric_value(field, node)?;
    let next = adjusted_value(field, value, percent, by, false, false);
    Some(number(next))
}

/// The value after adjusting `start` by `delta` units: Shift multiplies the
/// step by 10 and Alt divides it by 10. The result is clamped to what the
/// field accepts and rounded to its precision.
pub(crate) fn adjusted_value(
    field: Field,
    start: f64,
    percent: bool,
    delta: f64,
    shift: bool,
    alt: bool,
) -> f64 {
    let value = start + delta * scrub_step(shift, alt);
    let (min, max) = match field {
        Field::Width | Field::Height | Field::Radius | Field::Padding => (0.0, f64::MAX),
        Field::Opacity => (0.0, 100.0),
        Field::Rotation => (-designer_core::MAX_ROTATION, designer_core::MAX_ROTATION),
        Field::StrokeWidth => (0.1, 1000.0),
        Field::FontSize | Field::FontWeight => (1.0, 1000.0),
        Field::LineHeight if percent => (1.0, 1000.0),
        Field::LineHeight => (1.0, 10000.0),
        Field::LetterSpacing => (-1000.0, 1000.0),
        _ => (f64::MIN, f64::MAX),
    };
    let value = value.clamp(min, max);
    if field == Field::FontWeight {
        value.round()
    } else {
        (value * 100.0).round() / 100.0
    }
}

/// The text each layer's field holds after adjusting them all by `delta`.
pub(crate) fn adjusted_texts(
    field: Field,
    starts: &[(NodeId, f64, bool)],
    delta: f64,
    shift: bool,
    alt: bool,
) -> Vec<(NodeId, String)> {
    starts
        .iter()
        .map(|(id, start, percent)| {
            let value = adjusted_value(field, *start, *percent, delta, shift, alt);
            (*id, numeric_text(field, value, *percent))
        })
        .collect()
}

/// The text a numeric field would hold for `value`.
pub(crate) fn numeric_text(field: Field, value: f64, percent: bool) -> String {
    if field == Field::LineHeight && percent {
        format!("{}%", number(value))
    } else if field == Field::Rotation {
        format!("{}°", number(value))
    } else {
        number(value)
    }
}

/// How a frame or auto layout child sizes along one axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SizeMode {
    /// Its own width or height.
    Fixed,
    /// An auto layout frame follows its content.
    Hug,
    /// A child of an auto layout frame takes the available space.
    Fill,
}

/// A one-click choice among a few buttons in the inspector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Choice {
    Align(TextAlign),
    Sizing(TextSizing),
    Scale(ImageScaleMode),
    Direction(LayoutDirection),
    CrossAlign(LayoutAlign),
    Justify(LayoutJustify),
    Width(SizeMode),
    Height(SizeMode),
    Absolute(bool),
    Horizontal(HorizontalConstraint),
    Vertical(VerticalConstraint),
}

/// Whether a node is a layer inside an instance, which follows its main.
pub(crate) fn is_copy(node: &Node) -> bool {
    matches!(node.component, Some(ComponentRole::Copy { .. }))
}

/// The node that contains `id`, if it is not top level.
pub(crate) fn parent_of(page: &Page, id: NodeId) -> Option<&Node> {
    fn find(nodes: &[SharedNode], id: NodeId) -> Option<&Node> {
        nodes.iter().find_map(|n| {
            if n.children.iter().any(|c| c.id == id) {
                Some(&**n)
            } else {
                find(&n.children, id)
            }
        })
    }
    find(&page.nodes, id)
}

fn in_auto_layout(parent: Option<&Node>) -> bool {
    parent.is_some_and(|p| p.layout.auto.is_some())
}

fn in_plain_frame(parent: Option<&Node>) -> bool {
    parent.is_some_and(|p| p.layout.auto.is_none() && matches!(p.kind, NodeKind::Frame { .. }))
}

impl Choice {
    pub(crate) const DIRECTIONS: [Self; 2] = [
        Self::Direction(LayoutDirection::Horizontal),
        Self::Direction(LayoutDirection::Vertical),
    ];
    pub(crate) const CROSS_ALIGNS: [Self; 3] = [
        Self::CrossAlign(LayoutAlign::Start),
        Self::CrossAlign(LayoutAlign::Center),
        Self::CrossAlign(LayoutAlign::End),
    ];
    pub(crate) const JUSTIFIES: [Self; 4] = [
        Self::Justify(LayoutJustify::Start),
        Self::Justify(LayoutJustify::Center),
        Self::Justify(LayoutJustify::End),
        Self::Justify(LayoutJustify::SpaceBetween),
    ];
    pub(crate) const WIDTHS: [Self; 3] = [
        Self::Width(SizeMode::Fixed),
        Self::Width(SizeMode::Hug),
        Self::Width(SizeMode::Fill),
    ];
    pub(crate) const HEIGHTS: [Self; 3] = [
        Self::Height(SizeMode::Fixed),
        Self::Height(SizeMode::Hug),
        Self::Height(SizeMode::Fill),
    ];
    pub(crate) const POSITIONS: [Self; 2] = [Self::Absolute(false), Self::Absolute(true)];
    pub(crate) const HORIZONTALS: [Self; 5] = [
        Self::Horizontal(HorizontalConstraint::Left),
        Self::Horizontal(HorizontalConstraint::Right),
        Self::Horizontal(HorizontalConstraint::LeftRight),
        Self::Horizontal(HorizontalConstraint::Center),
        Self::Horizontal(HorizontalConstraint::Scale),
    ];
    pub(crate) const VERTICALS: [Self; 5] = [
        Self::Vertical(VerticalConstraint::Top),
        Self::Vertical(VerticalConstraint::Bottom),
        Self::Vertical(VerticalConstraint::TopBottom),
        Self::Vertical(VerticalConstraint::Center),
        Self::Vertical(VerticalConstraint::Scale),
    ];

    /// Every choice, in accessibility order.
    pub(crate) fn all() -> Vec<Self> {
        [
            &Self::ALIGNS[..],
            &Self::SIZINGS,
            &Self::SCALES,
            &Self::DIRECTIONS,
            &Self::CROSS_ALIGNS,
            &Self::JUSTIFIES,
            &Self::WIDTHS,
            &Self::HEIGHTS,
            &Self::POSITIONS,
            &Self::HORIZONTALS,
            &Self::VERTICALS,
        ]
        .concat()
    }

    /// Whether the choice applies to the node inside `parent`.
    pub(crate) fn available_in(self, node: &Node, parent: Option<&Node>) -> bool {
        let auto = node.layout.auto.is_some();
        // Layout belongs to the main component inside an instance.
        if is_copy(node) && !matches!(self, Self::Align(_) | Self::Sizing(_) | Self::Scale(_)) {
            return false;
        }
        match self {
            Self::Width(mode) | Self::Height(mode) => match mode {
                SizeMode::Fixed => auto || in_auto_layout(parent),
                SizeMode::Hug => auto,
                SizeMode::Fill => in_auto_layout(parent) && !node.layout.absolute,
            },
            Self::Direction(_) | Self::CrossAlign(_) | Self::Justify(_) => auto,
            Self::Absolute(_) => in_auto_layout(parent),
            Self::Horizontal(_) | Self::Vertical(_) => {
                in_plain_frame(parent) || (in_auto_layout(parent) && node.layout.absolute)
            }
            _ => self.available(node),
        }
    }

    /// Whether the choice applies to the node, ignoring its parent.
    pub(crate) fn available(self, node: &Node) -> bool {
        match self {
            Self::Align(_) | Self::Sizing(_) => matches!(node.kind, NodeKind::Text { .. }),
            Self::Scale(_) => matches!(node.kind, NodeKind::Image { .. }),
            _ => false,
        }
    }

    /// Whether the node currently has this choice.
    pub(crate) fn active(self, node: &Node) -> bool {
        let l = &node.layout;
        let mode = |hug: bool, fill: bool| {
            if hug {
                SizeMode::Hug
            } else if fill {
                SizeMode::Fill
            } else {
                SizeMode::Fixed
            }
        };
        match (self, &node.kind) {
            (Self::Align(a), NodeKind::Text { style, .. }) => style.align == a,
            (Self::Sizing(s), NodeKind::Text { style, .. }) => style.sizing == s,
            (Self::Scale(s), NodeKind::Image { scale_mode, .. }) => *scale_mode == s,
            (Self::Direction(d), _) => l.auto.is_some_and(|a| a.direction == d),
            (Self::CrossAlign(a), _) => l.auto.is_some_and(|x| x.align == a),
            (Self::Justify(j), _) => l.auto.is_some_and(|x| x.justify == j),
            (Self::Width(m), _) => mode(l.auto.is_some_and(|a| a.hug_width), l.fill_width) == m,
            (Self::Height(m), _) => mode(l.auto.is_some_and(|a| a.hug_height), l.fill_height) == m,
            (Self::Absolute(a), _) => l.absolute == a,
            (Self::Horizontal(h), _) => l.horizontal == h,
            (Self::Vertical(v), _) => l.vertical == v,
            _ => false,
        }
    }

    /// The layout after applying a layout choice.
    fn layout(self, node: &Node) -> designer_core::NodeLayout {
        let mut l = node.layout;
        match self {
            Self::Direction(d) => {
                if let Some(a) = &mut l.auto {
                    a.direction = d;
                }
            }
            Self::CrossAlign(x) => {
                if let Some(a) = &mut l.auto {
                    a.align = x;
                }
            }
            Self::Justify(j) => {
                if let Some(a) = &mut l.auto {
                    a.justify = j;
                }
            }
            Self::Width(mode) => {
                if let Some(a) = &mut l.auto {
                    a.hug_width = mode == SizeMode::Hug;
                }
                l.fill_width = mode == SizeMode::Fill;
            }
            Self::Height(mode) => {
                if let Some(a) = &mut l.auto {
                    a.hug_height = mode == SizeMode::Hug;
                }
                l.fill_height = mode == SizeMode::Fill;
            }
            Self::Absolute(a) => {
                l.absolute = a;
                if a {
                    l.fill_width = false;
                    l.fill_height = false;
                }
            }
            Self::Horizontal(h) => l.horizontal = h,
            Self::Vertical(v) => l.vertical = v,
            Self::Align(_) | Self::Sizing(_) | Self::Scale(_) => {}
        }
        l
    }
}

/// Add auto layout to a frame (with the default settings) or remove it.
pub(crate) fn auto_layout_toggle(page: &Page, id: NodeId) -> Result<Operation, ()> {
    let n = page.node(id).ok_or(())?;
    if n.locked || !matches!(n.kind, NodeKind::Frame { .. }) {
        return Err(());
    }
    let mut layout = n.layout;
    layout.auto = match layout.auto {
        Some(_) => None,
        None => Some(designer_core::AutoLayout::default()),
    };
    Ok(Operation::SetLayout {
        page: page.id,
        node: id,
        layout,
    })
}

impl Choice {
    pub(crate) const ALIGNS: [Self; 4] = [
        Self::Align(TextAlign::Left),
        Self::Align(TextAlign::Center),
        Self::Align(TextAlign::Right),
        Self::Align(TextAlign::Justify),
    ];
    pub(crate) const SIZINGS: [Self; 3] = [
        Self::Sizing(TextSizing::AutoWidth),
        Self::Sizing(TextSizing::AutoHeight),
        Self::Sizing(TextSizing::Fixed),
    ];
    pub(crate) const SCALES: [Self; 3] = [
        Self::Scale(ImageScaleMode::Fill),
        Self::Scale(ImageScaleMode::Fit),
        Self::Scale(ImageScaleMode::Stretch),
    ];
    /// The transaction that applies the choice.
    pub(crate) fn operation(self, page: &Page, id: NodeId) -> Result<Operation, ()> {
        let n = page.node(id).ok_or(())?;
        if n.locked || !self.available_in(n, parent_of(page, id)) {
            return Err(());
        }
        let (page, node) = (page.id, id);
        Ok(match self {
            Self::Direction(_)
            | Self::CrossAlign(_)
            | Self::Justify(_)
            | Self::Width(_)
            | Self::Height(_)
            | Self::Absolute(_)
            | Self::Horizontal(_)
            | Self::Vertical(_) => Operation::SetLayout {
                page,
                node,
                layout: self.layout(n),
            },
            Self::Scale(scale_mode) => Operation::SetImageScaleMode {
                page,
                node,
                scale_mode,
            },
            Self::Align(align) => Operation::SetTextStyle {
                page,
                node,
                style: TextStyle {
                    align,
                    ..text_style(n).ok_or(())?.clone()
                },
            },
            Self::Sizing(sizing) => Operation::SetTextStyle {
                page,
                node,
                style: TextStyle {
                    sizing,
                    ..text_style(n).ok_or(())?.clone()
                },
            },
        })
    }
}

/// Resize an image node to its asset's pixel size, keeping its position.
pub(crate) fn original_size_operation(
    document: &Document,
    page: &Page,
    id: NodeId,
) -> Result<Operation, ()> {
    let n = page.node(id).ok_or(())?;
    let NodeKind::Image { asset, .. } = &n.kind else {
        return Err(());
    };
    if n.locked {
        return Err(());
    }
    let asset = document.assets.get(asset).ok_or(())?;
    Ok(Operation::SetBounds {
        page: page.id,
        node: id,
        bounds: Rect {
            width: f64::from(asset.width),
            height: f64::from(asset.height),
            ..n.bounds
        },
    })
}

pub(crate) fn effective_node(
    page: &Page,
    id: NodeId,
    state: Option<PrototypeStateId>,
) -> Option<Node> {
    let mut node = page.node(id)?.clone();
    if let Some(o) = state
        .and_then(|s| page.prototype.state(s))
        .and_then(|s| s.overrides.iter().find(|o| o.node == id))
    {
        o.give(&mut node);
    }
    Some(node)
}

pub(crate) fn edit_operation(
    page: &Page,
    id: NodeId,
    state: Option<PrototypeStateId>,
    field: Field,
    value: &str,
    reset: bool,
) -> Result<Vec<Operation>, ()> {
    let effective = effective_node(page, id, state).ok_or(())?;
    // What is given in parts starts from the ones seen.
    let shown = (state.filter(|_| matches!(field, Field::StrokeColor | Field::StrokeWidth)))
        .and_then(|state| page.in_prototype_state(state));
    let mut op = operation(shown.as_ref().unwrap_or(page), id, field, value)?;
    if let Operation::SetBounds { bounds, .. } = &mut op {
        let parsed = *bounds;
        *bounds = effective.bounds;
        match field {
            Field::X => bounds.x = parsed.x,
            Field::Y => bounds.y = parsed.y,
            Field::Width => bounds.width = parsed.width,
            Field::Height => bounds.height = parsed.height,
            _ => {}
        }
        *bounds = designer_core::turn::resized(effective.bounds, *bounds, effective.rotation);
        if matches!(field, Field::X | Field::Y) {
            (bounds.x, bounds.y) = match field {
                Field::X => (parsed.x, effective.bounds.y),
                _ => (effective.bounds.x, parsed.y),
            };
        }
    }
    if let Some(state) = state {
        return Ok(vec![state_operation(page, state, op, reset)?]);
    }
    Ok(match resize_sizing(page, id, field) {
        Some(style) => vec![style, op],
        None => vec![op],
    })
}

/// Typing a width makes auto-width text wrap (auto height); typing a height
/// fixes the text box. Returns the style change to commit with the resize.
pub(crate) fn resize_sizing(page: &Page, id: NodeId, field: Field) -> Option<Operation> {
    let style = text_style(page.node(id)?)?;
    let sizing = match (field, style.sizing) {
        (Field::Width, TextSizing::AutoWidth) => TextSizing::AutoHeight,
        (Field::Height, TextSizing::AutoWidth | TextSizing::AutoHeight) => TextSizing::Fixed,
        _ => return None,
    };
    Some(Operation::SetTextStyle {
        page: page.id,
        node: id,
        style: TextStyle {
            sizing,
            ..style.clone()
        },
    })
}

/// Convert supported edits to one state transaction; reset restores inheritance.
pub(crate) fn state_operation(
    page: &Page,
    state: PrototypeStateId,
    edit: Operation,
    reset: bool,
) -> Result<Operation, ()> {
    let mut prototype = page.prototype.clone();
    let target = prototype
        .states
        .iter_mut()
        .find(|s| s.id == state)
        .ok_or(())?;
    let id = match edit {
        Operation::SetBounds { node, .. }
        | Operation::SetFill { node, .. }
        | Operation::SetGradient { node, .. }
        | Operation::SetStroke { node, .. }
        | Operation::SetEffects { node, .. }
        | Operation::SetCornerRadius { node, .. }
        | Operation::SetOpacity { node, .. }
        | Operation::SetRotation { node, .. }
        | Operation::SetVisible { node, .. } => node,
        _ => return Ok(edit),
    };
    let index = target
        .overrides
        .iter()
        .position(|o| o.node == id)
        .unwrap_or_else(|| {
            target.overrides.push(NodeOverride::new(id));
            target.overrides.len() - 1
        });
    let o = &mut target.overrides[index];
    match edit {
        Operation::SetBounds { bounds, .. } => o.bounds = (!reset).then_some(bounds),
        Operation::SetFill { fill, .. } => {
            o.gradient = None;
            o.fill = (!reset).then_some(fill.map_or(FillOverride::Clear, FillOverride::Set))
        }
        Operation::SetGradient { gradient, .. } => {
            o.fill = (!reset).then_some(FillOverride::Set(gradient.first_color()));
            o.gradient = (!reset).then_some(gradient);
        }
        Operation::SetStroke { stroke, .. } => {
            o.stroke = (!reset).then_some(stroke.map_or(StrokeOverride::Clear, StrokeOverride::Set))
        }
        Operation::SetEffects { effects, .. } => o.effects = (!reset).then_some(effects),
        Operation::SetCornerRadius { corner_radius, .. } => {
            o.corner_radius = (!reset).then_some(corner_radius);
        }
        Operation::SetOpacity { opacity, .. } => o.opacity = (!reset).then_some(opacity),
        Operation::SetRotation { rotation, .. } => {
            o.rotation = (!reset).then_some(rotation);
        }
        Operation::SetVisible { visible, .. } => o.visible = (!reset).then_some(visible),
        _ => unreachable!(),
    }
    target.overrides.retain(|o| !o.is_empty());
    Ok(Operation::SetPrototype {
        page: page.id,
        prototype,
    })
}

/// Raising moves towards the end of paint order (the start of the layer list).
pub(crate) fn reorder(nodes: &[SharedNode], id: NodeId, raise: bool) -> Option<usize> {
    if let Some(i) = nodes.iter().position(|n| n.id == id) {
        return if raise {
            (i + 1 < nodes.len()).then_some(i + 1)
        } else {
            i.checked_sub(1)
        };
    }
    nodes.iter().find_map(|n| reorder(&n.children, id, raise))
}

/// Locked ancestors protect their descendants as well.
pub(crate) fn editable(nodes: &[SharedNode], id: NodeId) -> bool {
    nodes
        .iter()
        .any(|n| !n.locked && (n.id == id || editable(&n.children, id)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use designer_core::sample_document;
    use designer_engine::Session;
    #[test]
    fn stroke_parsing_and_operations() {
        let mut doc = sample_document();
        let page = &mut doc.pages[0];
        page.nodes[0].locked = false;
        let id = page.nodes[0].id;
        for input in ["123456", "#12345678", ""] {
            assert!(matches!(
                operation(page, id, Field::StrokeColor, input),
                Ok(Operation::SetStroke { .. })
            ));
        }
        for input in ["-1", "0", "NaN", "inf", "1001"] {
            assert!(operation(page, id, Field::StrokeWidth, input).is_err());
        }
        assert!(matches!(
            operation(page, id, Field::StrokeWidth, ""),
            Ok(Operation::SetStroke { stroke: None, .. })
        ));
        assert!(matches!(
            operation(page, id, Field::StrokeWidth, "2,5"),
            Ok(Operation::SetStroke {
                stroke: Some(Stroke { width: 2.5, .. }),
                ..
            })
        ));
        for input in ["xyzxyz", "#123", "#123456789"] {
            assert!(operation(page, id, Field::StrokeColor, input).is_err());
        }
        page.nodes[0].kind = NodeKind::Group;
        assert!(operation(page, id, Field::StrokeColor, "123456").is_err());
    }
    #[test]
    fn locks_protect_nodes_and_descendants_but_allow_unlock() {
        let mut doc = sample_document();
        let p = &mut doc.pages[0];
        let id = p.nodes[0].id;
        p.nodes[0].locked = true;
        assert!(!editable(&p.nodes, id));
        for field in Field::ALL {
            if field != Field::Locked {
                assert!(operation(p, id, field, "1").is_err());
            }
        }
        assert!(operation(p, id, Field::Locked, "false").is_ok());
        for child in &p.nodes[0].children {
            assert!(!editable(&p.nodes, child.id));
        }
    }
    #[test]
    fn fill_and_opacity_overrides_and_resets_are_atomic() {
        for (field, value) in [
            (Field::Fill, "#12345678"),
            (Field::Fill, ""),
            (Field::Opacity, "23,5"),
        ] {
            let doc = sample_document();
            let p = &doc.pages[0];
            let id = p.nodes[0].id;
            let edit = operation(p, id, field, value).unwrap();
            let op = state_operation(p, p.prototype.initial, edit.clone(), false).unwrap();
            let mut session = Session::new(doc.clone());
            session.apply(&[op]).unwrap();
            assert_eq!(session.document().pages[0].nodes, p.nodes);
            let reset = state_operation(
                &session.document().pages[0],
                p.prototype.initial,
                edit,
                true,
            )
            .unwrap();
            session.apply(&[reset]).unwrap();
            assert_eq!(session.document().pages[0].prototype, p.prototype);
            assert!(session.undo());
            assert!(session.undo());
            assert_eq!(session.document(), &doc);
            assert!(!session.undo());
        }
    }
    #[test]
    fn every_commit_is_one_undoable_transaction() {
        for field in Field::ALL {
            let mut doc = sample_document();
            let n = &mut doc.pages[0].nodes[0];
            n.locked = false;
            if matches!(field, Field::Gap | Field::Padding) {
                n.layout.auto = Some(designer_core::AutoLayout::default());
            }
            if field == Field::Variants {
                n.component = Some(ComponentRole::Main {
                    properties: [("Estado".to_owned(), "Normal".to_owned())].into(),
                });
            }
            n.kind = if matches!(
                field,
                Field::Clips | Field::Gap | Field::Padding | Field::Variants
            ) {
                NodeKind::Frame {
                    clips_content: true,
                    corner_radius: 0.0,
                }
            } else if field.available(&Node {
                kind: NodeKind::Text {
                    content: String::new(),
                    style: TextStyle::default(),
                },
                ..Node::clone(n)
            }) && !field.available(&Node {
                kind: NodeKind::Ellipse,
                ..Node::clone(n)
            }) {
                NodeKind::Text {
                    content: "Hola".into(),
                    style: TextStyle::default(),
                }
            } else {
                NodeKind::Rectangle { corner_radius: 0.0 }
            };
            let id = n.id;
            let value = field.value(n);
            let op = operation(&doc.pages[0], id, field, &value).unwrap();
            let mut session = Session::new(doc.clone());
            session.apply(&[op]).unwrap();
            assert!(session.undo());
            assert_eq!(session.document(), &doc);
            assert!(!session.undo());
        }
    }
    #[test]
    fn weights_and_line_heights_parse_and_display() {
        assert_eq!(weight_label(700), "700 Negrita");
        assert_eq!(weight_label(450), "450");
        assert_eq!(parse_weight("700 Negrita"), Some(700));
        assert_eq!(parse_weight("negrita"), Some(700));
        assert_eq!(parse_weight("SEMINEGRITA"), Some(600));
        assert_eq!(parse_weight("349.6"), Some(350));
        assert_eq!(parse_weight("0"), None);
        assert_eq!(parse_weight("gorda"), None);
        assert_eq!(parse_line_height("auto"), Some(LineHeight::Auto));
        assert_eq!(parse_line_height(""), Some(LineHeight::Auto));
        assert_eq!(parse_line_height("120 %"), Some(LineHeight::Percent(120.0)));
        assert_eq!(parse_line_height("24,5"), Some(LineHeight::Pixels(24.5)));
        assert_eq!(parse_line_height("0%"), None);
        assert_eq!(parse_line_height("x"), None);
        for value in [
            LineHeight::Auto,
            LineHeight::Percent(150.0),
            LineHeight::Pixels(18.0),
        ] {
            assert_eq!(parse_line_height(&line_height_label(value)), Some(value));
        }
    }

    fn text_page(sizing: TextSizing) -> Page {
        let mut doc = sample_document();
        let n = &mut doc.pages[0].nodes[0];
        n.locked = false;
        n.kind = NodeKind::Text {
            content: "Hola".into(),
            style: TextStyle {
                sizing,
                ..TextStyle::default()
            },
        };
        (*doc.pages[0]).clone()
    }

    #[test]
    fn resizing_text_switches_its_box_mode_in_the_same_transaction() {
        let page = text_page(TextSizing::AutoWidth);
        let id = page.nodes[0].id;
        let ops = edit_operation(&page, id, None, Field::Width, "200", false).unwrap();
        assert_eq!(ops.len(), 2);
        assert!(matches!(&ops[0], Operation::SetTextStyle { style, .. }
            if style.sizing == TextSizing::AutoHeight));
        assert!(matches!(&ops[1], Operation::SetBounds { bounds, .. } if bounds.width == 200.0));
        let ops = edit_operation(&page, id, None, Field::Height, "50", false).unwrap();
        assert!(matches!(&ops[0], Operation::SetTextStyle { style, .. }
            if style.sizing == TextSizing::Fixed));
        // Fixed text and position changes need no style change.
        let fixed = text_page(TextSizing::Fixed);
        assert_eq!(
            edit_operation(&fixed, id, None, Field::Width, "200", false)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            edit_operation(&page, id, None, Field::X, "5", false)
                .unwrap()
                .len(),
            1
        );
        let wide = text_page(TextSizing::AutoHeight);
        assert_eq!(
            edit_operation(&wide, id, None, Field::Width, "90", false)
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn dragging_adjusts_numbers_with_modifiers_and_limits() {
        let mut doc = sample_document();
        let n = &mut doc.pages[0].nodes[0];
        n.opacity = 0.5;
        assert_eq!(numeric_value(Field::Opacity, n), Some((50.0, false)));
        assert_eq!(numeric_value(Field::Name, n), None);
        // Right increases, left decreases.
        assert_eq!(
            adjusted_value(Field::X, 10.0, false, 5.0, false, false),
            15.0
        );
        assert_eq!(
            adjusted_value(Field::X, 10.0, false, -5.0, false, false),
            5.0
        );
        assert_eq!(
            adjusted_value(Field::X, 10.0, false, 2.0, true, false),
            30.0
        );
        assert_eq!(
            adjusted_value(Field::X, 10.0, false, 3.0, false, true),
            10.3
        );
        assert_eq!(
            adjusted_value(Field::Width, 3.0, false, -10.0, false, false),
            0.0
        );
        assert_eq!(
            adjusted_value(Field::Opacity, 95.0, false, 20.0, false, false),
            100.0
        );
        assert_eq!(
            adjusted_value(Field::FontSize, 2.0, false, -9.0, false, false),
            1.0
        );
        assert_eq!(
            adjusted_value(Field::FontWeight, 400.0, false, 2.0, false, true),
            400.0
        );
        assert_eq!(
            adjusted_value(Field::StrokeWidth, 1.0, false, -5.0, false, false),
            0.1
        );
        let page = text_page(TextSizing::Fixed);
        let mut text = page.nodes[0].clone();
        assert_eq!(numeric_value(Field::LineHeight, &text), None);
        if let NodeKind::Text { style, .. } = &mut text.kind {
            style.line_height = LineHeight::Percent(120.0);
        }
        assert_eq!(numeric_value(Field::LineHeight, &text), Some((120.0, true)));
        assert_eq!(numeric_text(Field::LineHeight, 121.0, true), "121%");
        assert_eq!(
            numeric_value(Field::FontWeight, &text),
            Some((400.0, false))
        );
        // The adjusted text parses back through the normal field path.
        let value = numeric_text(
            Field::FontSize,
            adjusted_value(Field::FontSize, 16.0, false, 4.0, false, false),
            false,
        );
        assert!(matches!(
            operation(&page, page.nodes[0].id, Field::FontSize, &value),
            Ok(Operation::SetTextStyle { style, .. }) if style.size == 20.0
        ));
    }

    #[test]
    fn variant_properties_parse_and_pick_the_closest_variant() {
        let props = parse_variants("Estado=Hover, Tamaño = Grande").unwrap();
        assert_eq!(props["Tamaño"], "Grande");
        assert_eq!(variant_label(&props), "Estado=Hover, Tamaño=Grande");
        assert_eq!(parse_variants("").unwrap().len(), 0);
        assert!(parse_variants("Estado").is_none());
        assert!(parse_variants("A=1, A=2").is_none());
        assert!(parse_variants("=x").is_none());
        let main = |id: u64, estado: &str, tam: &str| {
            Node {
                component: Some(ComponentRole::Main {
                    properties: [
                        ("Estado".to_owned(), estado.to_owned()),
                        ("Tamaño".to_owned(), tam.to_owned()),
                    ]
                    .into(),
                }),
                ..Node::clone(&sample_document().pages[0].nodes[0])
            }
            .with_id(id)
        };
        let mut set = sample_document().pages[0].nodes[0].clone();
        set.component = Some(ComponentRole::Set);
        set.children = vec![
            main(10, "Normal", "S").into(),
            main(11, "Hover", "S").into(),
            main(12, "Normal", "L").into(),
            main(13, "Hover", "L").into(),
        ];
        assert_eq!(
            variant_axes(&set),
            vec![
                (
                    "Estado".to_owned(),
                    vec!["Normal".to_owned(), "Hover".to_owned()]
                ),
                ("Tamaño".to_owned(), vec!["S".to_owned(), "L".to_owned()]),
            ]
        );
        // From Normal/L, choosing Hover keeps L.
        assert_eq!(
            pick_variant(&set, NodeId(12), "Estado", "Hover"),
            Some(NodeId(13))
        );
        assert_eq!(
            pick_variant(&set, NodeId(10), "Tamaño", "L"),
            Some(NodeId(12))
        );
        assert_eq!(pick_variant(&set, NodeId(10), "Tamaño", "XL"), None);
    }

    trait WithId {
        fn with_id(self, id: u64) -> Self;
    }

    impl WithId for Node {
        fn with_id(mut self, id: u64) -> Self {
            self.id = NodeId(id);
            self
        }
    }

    #[test]
    fn padding_parses_one_two_or_four_values() {
        assert_eq!(parse_padding("8"), Some(Padding::all(8.0)));
        let p = parse_padding("4 12").unwrap();
        assert_eq!((p.top, p.right, p.bottom, p.left), (4.0, 12.0, 4.0, 12.0));
        let p = parse_padding("1 2 3 4,5").unwrap();
        assert_eq!((p.top, p.right, p.bottom, p.left), (1.0, 2.0, 3.0, 4.5));
        assert_eq!(parse_padding("1 2 3"), None);
        assert_eq!(parse_padding("-1"), None);
        assert_eq!(parse_padding(""), None);
        for text in ["8", "4 12", "1 2 3 4"] {
            assert_eq!(padding_label(parse_padding(text).unwrap()), text);
        }
    }

    #[test]
    fn layout_choices_depend_on_the_node_and_its_parent() {
        let mut doc = sample_document();
        let page = &mut doc.pages[0];
        let frame = page
            .nodes
            .iter_mut()
            .find(|n| matches!(n.kind, NodeKind::Frame { .. }) && !n.children.is_empty())
            .expect("the sample has a frame with children");
        frame.locked = false;
        let frame_id = frame.id;
        let child_id = frame.children[0].id;
        frame.children[0].locked = false;
        // Without auto layout: the frame offers to add it; its children have
        // constraints, no fill or position.
        let op = auto_layout_toggle(page, frame_id).unwrap();
        let page_before = page.clone();
        let child = page.node(child_id).unwrap();
        let parent = parent_of(page, child_id);
        assert_eq!(parent.map(|p| p.id), Some(frame_id));
        assert!(Choice::Horizontal(HorizontalConstraint::Right).available_in(child, parent));
        assert!(!Choice::Width(SizeMode::Fill).available_in(child, parent));
        assert!(!Choice::Absolute(true).available_in(child, parent));
        // With auto layout the roles switch.
        let mut session = designer_engine::Session::new(doc.clone());
        session.apply(&[op]).unwrap();
        let page = &session.document().pages[0];
        let frame = page.node(frame_id).unwrap();
        assert!(Choice::Direction(LayoutDirection::Vertical).available_in(frame, None));
        assert!(Choice::Width(SizeMode::Hug).active(frame));
        let child = page.node(child_id).unwrap();
        let parent = parent_of(page, child_id);
        assert!(Choice::Width(SizeMode::Fill).available_in(child, parent));
        assert!(!Choice::Horizontal(HorizontalConstraint::Right).available_in(child, parent));
        let op = Choice::Direction(LayoutDirection::Vertical)
            .operation(page, frame_id)
            .unwrap();
        assert!(matches!(op, Operation::SetLayout { layout, .. }
            if layout.auto.unwrap().direction == LayoutDirection::Vertical));
        let op = Choice::Absolute(true).operation(page, child_id).unwrap();
        session.apply(&[op]).unwrap();
        let page = &session.document().pages[0];
        let child = page.node(child_id).unwrap();
        // An absolute child is placed by constraints again and cannot fill.
        assert!(!Choice::Width(SizeMode::Fill).available_in(child, parent_of(page, child_id)));
        assert!(
            Choice::Vertical(VerticalConstraint::Bottom)
                .available_in(child, parent_of(page, child_id))
        );
        // Gap and padding go through the normal field path.
        let op = operation(page, frame_id, Field::Padding, "4 8").unwrap();
        assert!(matches!(op, Operation::SetLayout { layout, .. }
            if layout.auto.unwrap().padding.left == 8.0));
        assert!(operation(&page_before, frame_id, Field::Gap, "5").is_err());
        // Removing auto layout keeps the resolved positions.
        let off = auto_layout_toggle(page, frame_id).unwrap();
        session.apply(&[off]).unwrap();
        assert!(
            session.document().pages[0]
                .node(frame_id)
                .unwrap()
                .layout
                .auto
                .is_none()
        );
    }

    #[test]
    fn choices_apply_only_where_they_belong() {
        let page = text_page(TextSizing::AutoWidth);
        let node = &page.nodes[0];
        let id = node.id;
        assert!(Choice::Align(TextAlign::Left).active(node));
        assert!(Choice::Sizing(TextSizing::AutoWidth).active(node));
        assert!(!Choice::Scale(ImageScaleMode::Fill).available(node));
        let op = Choice::Align(TextAlign::Center)
            .operation(&page, id)
            .unwrap();
        assert!(matches!(op, Operation::SetTextStyle { style, .. }
            if style.align == TextAlign::Center && style.sizing == TextSizing::AutoWidth));
        assert!(
            Choice::Scale(ImageScaleMode::Fit)
                .operation(&page, id)
                .is_err()
        );
        assert_eq!(Choice::all().len(), 37);
        let mut locked = page.clone();
        locked.nodes[0].locked = true;
        assert!(
            Choice::Align(TextAlign::Right)
                .operation(&locked, id)
                .is_err()
        );
    }

    #[test]
    fn original_size_uses_the_asset_pixels() {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(7, 3)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        let mut doc = sample_document();
        let (asset, data) = designer_core::images::inspect(bytes.get_ref()).unwrap();
        doc.assets.insert(asset.clone(), data);
        let n = &mut doc.pages[0].nodes[0];
        n.locked = false;
        n.kind = NodeKind::Image {
            asset,
            scale_mode: ImageScaleMode::Fill,
            corner_radius: 0.0,
        };
        let id = n.id;
        let original = n.bounds;
        let op = original_size_operation(&doc, &doc.pages[0], id).unwrap();
        assert!(matches!(op, Operation::SetBounds { bounds, .. }
            if bounds == Rect { width: 7.0, height: 3.0, ..original }));
        let text = text_page(TextSizing::Fixed);
        assert!(original_size_operation(&doc, &text, id).is_err());
    }

    #[test]
    fn numbers_drop_a_useless_fraction_and_keep_two_decimals() {
        assert_eq!(number(120.0), "120");
        assert_eq!(number(-0.5), "-0.5");
        assert_eq!(number(1.0 / 3.0), "0.33");
        assert_eq!(number(2.999), "3");
        assert_eq!(number(-0.001), "0");
    }
    #[test]
    fn opaque_fills_are_shown_without_alpha_and_parse_back() {
        let mut doc = sample_document();
        let node = &mut doc.pages[0].nodes[0];
        node.locked = false;
        node.fill = Some(Color::rgb(0x12, 0x34, 0x56));
        assert_eq!(Field::Fill.value(node), "#123456");
        node.fill = Some(Color {
            r: 0x12,
            g: 0x34,
            b: 0x56,
            a: 0x80,
        });
        assert_eq!(Field::Fill.value(node), "#12345680");
        let id = node.id;
        let shown = Field::Fill.value(node);
        let fill = doc.pages[0].nodes[0].fill;
        assert_eq!(
            operation(&doc.pages[0], id, Field::Fill, &shown),
            Ok(Operation::SetFill {
                page: doc.pages[0].id,
                node: id,
                fill,
            })
        );
        assert!(operation(&doc.pages[0], id, Field::Fill, DEFAULT_FILL).is_ok());
    }
    #[test]
    fn rejects_invalid_numbers_and_colors() {
        let doc = sample_document();
        let p = &doc.pages[0];
        let id = p.nodes[0].id;
        for f in [Field::X, Field::Width, Field::Opacity] {
            for v in ["NaN", "inf", "", "1,2.3"] {
                assert!(operation(p, id, f, v).is_err());
            }
        }
        assert!(operation(p, id, Field::Width, "-1").is_err());
        assert!(operation(p, id, Field::Opacity, "101").is_err());
        assert!(operation(p, id, Field::X, " -1,25 ").is_ok());
        for v in ["#123456", "#12345678", "123456", "3366ff80", ""] {
            assert!(operation(p, id, Field::Fill, v).is_ok());
        }
        for v in ["#xyzxyz", "12345", "#123", "##123456"] {
            assert!(operation(p, id, Field::Fill, v).is_err());
        }
    }
    #[test]
    fn overrides_preserve_base_and_reset_inheritance() {
        let doc = sample_document();
        let p = &doc.pages[0];
        let id = p.nodes[0].id;
        for (field, value) in [(Field::X, "23"), (Field::Visible, "false")] {
            let edit = operation(p, id, field, value).unwrap();
            let op = state_operation(p, p.prototype.initial, edit.clone(), false).unwrap();
            let (changed, _) = doc.transact(&[op]).unwrap();
            assert_eq!(changed.pages[0].nodes, p.nodes);
            assert_ne!(
                effective_node(&changed.pages[0], id, Some(p.prototype.initial)).as_ref(),
                p.node(id)
            );
            let reset =
                state_operation(&changed.pages[0], p.prototype.initial, edit, true).unwrap();
            let (reset, _) = changed.transact(&[reset]).unwrap();
            assert_eq!(reset.pages[0].prototype, p.prototype);
        }
    }
    #[test]
    fn reversed_order_maps_to_paint_indexes() {
        let doc = sample_document();
        let nodes = &doc.pages[0].nodes;
        assert_eq!(reorder(nodes, nodes[0].id, false), None);
        assert_eq!(reorder(nodes, nodes[0].id, true), Some(1));
        assert_eq!(reorder(nodes, nodes.last().unwrap().id, true), None);
    }
}
