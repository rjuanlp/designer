//! How elements look and where they go.

use taffy::{
    AlignItems, Dimension, Display, FlexDirection, JustifyContent, LengthPercentage,
    LengthPercentageAuto, Overflow,
};

pub use taffy::Position;

use crate::{
    App, Background, BorderStyle, Corners, Edges, Hsla, Length, Pixels, Point, SharedString, Size,
    Window, element::LayoutId, px,
};

/// Thickness of letters, from 100 to 900.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontWeight(pub f32);

impl FontWeight {
    /// Regular text.
    pub const NORMAL: Self = Self(400.0);
    /// A little stronger than regular.
    pub const MEDIUM: Self = Self(500.0);
    /// Between medium and bold.
    pub const SEMIBOLD: Self = Self(600.0);
    /// Bold.
    pub const BOLD: Self = Self(700.0);
}

/// A font.
#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    /// Family name.
    pub family: SharedString,
    /// Optional shapes of its letters.
    pub features: FontFeatures,
    /// Families for what it does not have.
    pub fallbacks: Option<FontFallbacks>,
    /// Thickness.
    pub weight: FontWeight,
    /// Whether it leans.
    pub style: FontStyle,
}

/// Whether letters lean.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FontStyle {
    /// Straight.
    #[default]
    Normal,
    /// Leaning.
    Italic,
}

/// Optional shapes of letters. Only here to keep the shape of [`Font`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FontFeatures(());

/// Families for missing letters. The system already chooses them, so this is
/// only here to keep the shape of [`Font`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FontFallbacks(());

/// The side of a line where its text goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    /// Left.
    #[default]
    Left,
    /// In the middle.
    Center,
    /// Right.
    Right,
}

/// How a text looks.
#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    /// Its color.
    pub color: Hsla,
    /// Its family.
    pub font_family: SharedString,
    /// Its size.
    pub font_size: Pixels,
    /// Its thickness.
    pub font_weight: FontWeight,
    /// The side where it goes.
    pub text_align: TextAlign,
    /// Whether it breaks into lines.
    pub wraps: bool,
    /// Whether a line that does not fit ends with an ellipsis.
    pub ellipsis: bool,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            color: Hsla {
                a: 1.0,
                ..Hsla::default()
            },
            font_family: SharedString::new_static("Segoe UI"),
            font_size: px(16.0),
            font_weight: FontWeight::NORMAL,
            text_align: TextAlign::Left,
            wraps: true,
            ellipsis: false,
        }
    }
}

impl TextStyle {
    /// Its font.
    pub fn font(&self) -> Font {
        Font {
            family: self.font_family.clone(),
            features: FontFeatures::default(),
            fallbacks: None,
            weight: self.font_weight,
            style: FontStyle::Normal,
        }
    }
    /// Distance between its lines.
    pub fn line_height(&self) -> Pixels {
        // The golden ratio, rounded so that lines start on whole pixels.
        px(self.text_line_height().0.round())
    }
    /// Height of a line in the element for a text.
    pub(crate) fn text_line_height(&self) -> Pixels {
        px(self.font_size.0 * std::f32::consts::GOLDEN_RATIO)
    }
    pub(crate) fn refine(&mut self, with: &TextRefinement) {
        if let Some(color) = with.color {
            self.color = color;
        }
        if let Some(family) = &with.family {
            self.font_family = family.clone();
        }
        if let Some(size) = with.size {
            self.font_size = size;
        }
        if let Some(weight) = with.weight {
            self.font_weight = weight;
        }
        if let Some(align) = with.align {
            self.text_align = align;
        }
        if let Some(wraps) = with.wraps {
            self.wraps = wraps;
        }
        if let Some(ellipsis) = with.ellipsis {
            self.ellipsis = ellipsis;
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TextRefinement {
    pub color: Option<Hsla>,
    pub family: Option<SharedString>,
    pub size: Option<Pixels>,
    pub weight: Option<FontWeight>,
    pub align: Option<TextAlign>,
    pub wraps: Option<bool>,
    pub ellipsis: Option<bool>,
}

impl TextRefinement {
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// A shadow around a box.
#[derive(Clone, Debug, PartialEq)]
pub struct BoxShadow {
    /// Its color.
    pub color: Hsla,
    /// How far it is moved.
    pub offset: Point<Pixels>,
    /// How soft it is.
    pub blur_radius: Pixels,
    /// How much larger than the box it is.
    pub spread_radius: Pixels,
}

/// The parts of a style that were set.
#[derive(Clone, Debug)]
pub struct StyleRefinement {
    pub(crate) layout: taffy::Style,
    pub(crate) background: Option<Background>,
    pub(crate) border_color: Option<Hsla>,
    pub(crate) border_style: BorderStyle,
    pub(crate) radius: Option<Pixels>,
    pub(crate) shadows: Vec<BoxShadow>,
    pub(crate) opacity: Option<f32>,
    pub(crate) cursor: Option<CursorStyle>,
    pub(crate) text: TextRefinement,
}

impl Default for StyleRefinement {
    fn default() -> Self {
        Self {
            layout: taffy::Style {
                display: Display::Block,
                ..taffy::Style::default()
            },
            background: None,
            border_color: None,
            border_style: BorderStyle::Solid,
            radius: None,
            shadows: Vec::new(),
            opacity: None,
            cursor: None,
            text: TextRefinement::default(),
        }
    }
}

impl StyleRefinement {
    /// The radii of its corners.
    pub(crate) fn corners(&self) -> Corners {
        Corners::all(self.radius.unwrap_or_default())
    }
    /// Add what another style sets, except for the layout: an element does
    /// not move because the pointer is over it.
    pub(crate) fn paint_over(&mut self, with: &Self) {
        self.background = with.background.or(self.background);
        self.border_color = with.border_color.or(self.border_color);
        self.radius = with.radius.or(self.radius);
        self.opacity = with.opacity.or(self.opacity);
        if !with.shadows.is_empty() {
            self.shadows.clone_from(&with.shadows);
        }
        let (text, over) = (&mut self.text, &with.text);
        text.color = over.color.or(text.color);
        text.weight = over.weight.or(text.weight);
    }
    pub(crate) fn clips(&self) -> bool {
        let overflow = self.layout.overflow;
        overflow.x != Overflow::Visible || overflow.y != Overflow::Visible
    }
}

/// The pointer over an element.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorStyle {
    /// The arrow.
    #[default]
    Arrow,
    /// A hand, over what can be pressed.
    PointingHand,
    /// A bar, over text that can be edited.
    IBeam,
    /// A cross.
    Crosshair,
    /// An open hand, over what can be dragged.
    OpenHand,
    /// A closed hand, while something is dragged.
    ClosedHand,
    /// Two arrows to the sides.
    ResizeLeftRight,
    /// Two arrows up and down.
    ResizeUpDown,
    /// Two arrows along the diagonal that goes down.
    ResizeUpLeftDownRight,
    /// Two arrows along the diagonal that goes up.
    ResizeUpRightDownLeft,
    /// An arc with two arrows, over what can be turned. It says where it
    /// faces, in steps of [`Self::TURN_STEP`] from the right, clockwise.
    Turn(u8),
}

impl CursorStyle {
    /// Degrees between two directions of [`Self::Turn`].
    pub const TURN_STEP: f64 = 15.0;
}

/// Where an element made by hand goes, and its size.
#[derive(Clone, Debug, Default)]
pub struct Style {
    /// Beside its siblings or apart from them.
    pub position: Position,
    /// Its size.
    pub size: Size<Length>,
    /// Its distance from each side of the container.
    pub inset: Edges<Length>,
}

impl Window {
    /// Ask for room for an element made by hand.
    pub fn request_layout(
        &mut self,
        style: Style,
        children: impl IntoIterator<Item = LayoutId>,
        _cx: &mut App,
    ) -> LayoutId {
        let children: Vec<_> = children.into_iter().collect();
        let layout = taffy::Style {
            display: Display::Block,
            position: style.position,
            size: taffy::Size {
                width: dimension(style.size.width),
                height: dimension(style.size.height),
            },
            inset: taffy::Rect {
                left: percentage_auto(style.inset.left),
                right: percentage_auto(style.inset.right),
                top: percentage_auto(style.inset.top),
                bottom: percentage_auto(style.inset.bottom),
            },
            ..taffy::Style::default()
        };
        self.add_layout(layout, &children)
    }
}

fn percentage(length: Length) -> LengthPercentage {
    match length {
        Length::Pixels(value) => LengthPercentage::length(value.0),
        Length::Fraction(part) => LengthPercentage::percent(part),
        Length::Auto => LengthPercentage::length(0.0),
    }
}

fn percentage_auto(length: Length) -> LengthPercentageAuto {
    match length {
        Length::Pixels(value) => LengthPercentageAuto::length(value.0),
        Length::Fraction(part) => LengthPercentageAuto::percent(part),
        Length::Auto => LengthPercentageAuto::auto(),
    }
}

fn dimension(length: Length) -> Dimension {
    match length {
        Length::Pixels(value) => Dimension::length(value.0),
        Length::Fraction(part) => Dimension::percent(part),
        Length::Auto => Dimension::auto(),
    }
}

/// Setters that take a length.
macro_rules! lengths {
    ($($(#[$doc:meta])* $name:ident($convert:ident): $($($field:ident).+),+;)+) => {$(
        $(#[$doc])*
        fn $name(mut self, length: impl Into<Length>) -> Self {
            let length = length.into();
            let layout = &mut self.style().layout;
            $(layout.$($field).+ = $convert(length);)+
            self
        }
    )+};
}

/// Setters without a value.
macro_rules! layouts {
    ($($(#[$doc:meta])* $name:ident: $($($field:ident).+ = $value:expr),+;)+) => {$(
        $(#[$doc])*
        fn $name(mut self) -> Self {
            let layout = &mut self.style().layout;
            $(layout.$($field).+ = $value;)+
            self
        }
    )+};
}

/// Elements with a style.
pub trait Styled: Sized {
    /// The style to change.
    fn style(&mut self) -> &mut StyleRefinement;

    lengths! {
        /// Width.
        w(dimension): size.width;
        /// Height.
        h(dimension): size.height;
        /// Smallest width.
        min_w(dimension): min_size.width;
        /// Smallest height.
        min_h(dimension): min_size.height;
        /// Largest width.
        max_w(dimension): max_size.width;
        /// Largest height.
        max_h(dimension): max_size.height;
        /// Room inside, on every side.
        p(percentage): padding.left, padding.right, padding.top, padding.bottom;
        /// Room inside, at the left and right.
        px(percentage): padding.left, padding.right;
        /// Room inside, at the top and bottom.
        py(percentage): padding.top, padding.bottom;
        /// Room inside, at the left.
        pl(percentage): padding.left;
        /// Room inside, at the right.
        pr(percentage): padding.right;
        /// Room inside, at the top.
        pt(percentage): padding.top;
        /// Room inside, at the bottom.
        pb(percentage): padding.bottom;
        /// Width and height.
        size(dimension): size.width, size.height;
        /// Room outside, on every side.
        m(percentage_auto): margin.left, margin.right, margin.top, margin.bottom;
        /// Room outside, at the left and right.
        mx(percentage_auto): margin.left, margin.right;
        /// Room outside, at the top and bottom.
        my(percentage_auto): margin.top, margin.bottom;
        /// Room outside, at the right.
        mr(percentage_auto): margin.right;
        /// Room outside, at the bottom.
        mb(percentage_auto): margin.bottom;
        /// Room between columns.
        gap_x(percentage): gap.width;
        /// Room between rows.
        gap_y(percentage): gap.height;
        /// Distance from every side of the container.
        inset(percentage_auto): inset.left, inset.right, inset.top, inset.bottom;
        /// Room outside, at the left.
        ml(percentage_auto): margin.left;
        /// Room outside, at the top.
        mt(percentage_auto): margin.top;
        /// Distance from the top of the container.
        top(percentage_auto): inset.top;
        /// Distance from the bottom of the container.
        bottom(percentage_auto): inset.bottom;
        /// Distance from the left of the container.
        left(percentage_auto): inset.left;
        /// Distance from the right of the container.
        right(percentage_auto): inset.right;
        /// Room between children.
        gap(percentage): gap.width, gap.height;
    }

    layouts! {
        /// Put the children in a row or column.
        flex: display = Display::Flex;
        /// Put the children in a column.
        flex_col: flex_direction = FlexDirection::Column;
        /// Take the room that is left, whatever the content.
        flex_1: flex_grow = 1.0, flex_shrink = 1.0, flex_basis = Dimension::percent(0.0);
        /// Put the children in a row.
        flex_row: flex_direction = FlexDirection::Row;
        /// Go on in another row when one is full.
        flex_wrap: flex_wrap = taffy::FlexWrap::Wrap;
        /// Take the room that is left.
        flex_grow: flex_grow = 1.0;
        /// Shrink when there is no room.
        flex_shrink: flex_shrink = 1.0;
        /// Keep its size even without room.
        flex_shrink_0: flex_shrink = 0.0;
        /// Put the children at the start, across the row or column.
        items_start: align_items = Some(AlignItems::FlexStart);
        /// Put the children at the end, across the row or column.
        items_end: align_items = Some(AlignItems::FlexEnd);
        /// Put the children at the start of the row or column.
        justify_start: justify_content = Some(JustifyContent::FlexStart);
        /// Put the children at the end of the row or column.
        justify_end: justify_content = Some(JustifyContent::FlexEnd);
        /// Neither grow nor shrink.
        flex_none: flex_grow = 0.0, flex_shrink = 0.0;
        /// Center the children across the row or column.
        items_center: align_items = Some(AlignItems::Center);
        /// Center the children along the row or column.
        justify_center: justify_content = Some(JustifyContent::Center);
        /// Leave the free room between the children.
        justify_between: justify_content = Some(JustifyContent::SpaceBetween);
        /// Place it from the sides of its container, apart from its siblings.
        absolute: position = Position::Absolute;
        /// Place it after its siblings.
        relative: position = Position::Relative;
        /// Fill the container.
        size_full: size.width = Dimension::percent(1.0), size.height = Dimension::percent(1.0);
        /// Take no room.
        size_0: size.width = Dimension::length(0.0), size.height = Dimension::length(0.0);
        /// At the top of the container.
        top_0: inset.top = LengthPercentageAuto::length(0.0);
        /// At the bottom of the container.
        bottom_0: inset.bottom = LengthPercentageAuto::length(0.0);
        /// At the left of the container.
        left_0: inset.left = LengthPercentageAuto::length(0.0);
        /// At the right of the container.
        right_0: inset.right = LengthPercentageAuto::length(0.0);
        /// From side to side of the container.
        inset_0: inset.left = LengthPercentageAuto::length(0.0),
            inset.right = LengthPercentageAuto::length(0.0),
            inset.top = LengthPercentageAuto::length(0.0),
            inset.bottom = LengthPercentageAuto::length(0.0);
        /// As wide as the container.
        w_full: size.width = Dimension::percent(1.0);
        /// As high as the container.
        h_full: size.height = Dimension::percent(1.0);
        /// Allow any smaller width.
        min_w_0: min_size.width = Dimension::length(0.0);
        /// Allow any smaller height.
        min_h_0: min_size.height = Dimension::length(0.0);
        /// Cut what does not fit.
        overflow_hidden: overflow.x = Overflow::Hidden, overflow.y = Overflow::Hidden;
        /// A border of one pixel.
        border_1: border.left = LengthPercentage::length(1.0),
            border.right = LengthPercentage::length(1.0),
            border.top = LengthPercentage::length(1.0),
            border.bottom = LengthPercentage::length(1.0);
        /// A border of two pixels.
        border_2: border.left = LengthPercentage::length(2.0),
            border.right = LengthPercentage::length(2.0),
            border.top = LengthPercentage::length(2.0),
            border.bottom = LengthPercentage::length(2.0);
        /// A border of one pixel at the top.
        border_t_1: border.top = LengthPercentage::length(1.0);
        /// A border of one pixel at the left.
        border_l_1: border.left = LengthPercentage::length(1.0);
        /// A border of one pixel at the top and bottom.
        border_y_1: border.top = LengthPercentage::length(1.0),
            border.bottom = LengthPercentage::length(1.0);
        /// A border of one pixel at the bottom.
        border_b_1: border.bottom = LengthPercentage::length(1.0);
        /// A border of one pixel at the right.
        border_r_1: border.right = LengthPercentage::length(1.0);
    }

    /// Color behind the content.
    fn bg(mut self, color: impl Into<Background>) -> Self {
        self.style().background = Some(color.into());
        self
    }
    /// Color of the border.
    fn border_color(mut self, color: impl Into<Hsla>) -> Self {
        self.style().border_color = Some(color.into());
        self
    }
    /// Draw the border in dashes.
    fn border_dashed(mut self) -> Self {
        self.style().border_style = BorderStyle::Dashed;
        self
    }
    /// As round as its size allows.
    fn rounded_full(self) -> Self {
        self.rounded(px(9999.0))
    }
    /// Radius of the corners.
    fn rounded(mut self, radius: impl Into<Pixels>) -> Self {
        self.style().radius = Some(radius.into());
        self
    }
    /// Shadows, the first one on top.
    fn shadow(mut self, shadows: Vec<BoxShadow>) -> Self {
        self.style().shadows = shadows;
        self
    }
    /// Opacity of the element with its content.
    fn opacity(mut self, opacity: f32) -> Self {
        self.style().opacity = Some(opacity);
        self
    }
    /// The pointer over it.
    fn cursor(mut self, cursor: CursorStyle) -> Self {
        self.style().cursor = Some(cursor);
        self
    }
    /// Two arrows up and down over it.
    fn cursor_row_resize(self) -> Self {
        self.cursor(CursorStyle::ResizeUpDown)
    }
    /// Two arrows to the sides over it.
    fn cursor_col_resize(self) -> Self {
        self.cursor(CursorStyle::ResizeLeftRight)
    }
    /// A hand over it.
    fn cursor_pointer(self) -> Self {
        self.cursor(CursorStyle::PointingHand)
    }
    /// Color of the text in it.
    fn text_color(mut self, color: impl Into<Hsla>) -> Self {
        self.style().text.color = Some(color.into());
        self
    }
    /// Size of the text in it.
    fn text_size(mut self, size: impl Into<Pixels>) -> Self {
        self.style().text.size = Some(size.into());
        self
    }
    /// Family of the text in it. A family that is not there gives the usual one.
    fn font_family(mut self, family: impl Into<SharedString>) -> Self {
        self.style().text.family = Some(family.into());
        self
    }
    /// Thickness of the text in it.
    fn font_weight(mut self, weight: FontWeight) -> Self {
        self.style().text.weight = Some(weight);
        self
    }
    /// Put the text in the middle.
    fn text_center(mut self) -> Self {
        self.style().text.align = Some(TextAlign::Center);
        self
    }
    /// Keep the text in one line that ends with an ellipsis if it is cut.
    fn truncate(mut self) -> Self {
        let text = &mut self.style().text;
        (text.wraps, text.ellipsis) = (Some(false), Some(true));
        self.overflow_hidden()
    }
}

impl Styled for StyleRefinement {
    fn style(&mut self) -> &mut StyleRefinement {
        self
    }
}
