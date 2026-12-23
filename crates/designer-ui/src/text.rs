//! Text: shaping, measuring and the element for plain strings.

use std::{
    cell::RefCell,
    collections::HashMap,
    ops::Deref,
    rc::Rc,
    sync::{Arc, Mutex},
};

use parley::{FontContext, FontFamilyName, GenericFamily, Layout, LayoutContext, StyleProperty};
use vello::{
    kurbo::{Affine, BezPath, Diagonal2, Rect, Stroke},
    peniko::Fill,
};

use crate::{
    App, Bounds, Element, ElementId, GlobalElementId, Hsla, InspectorElementId, IntoElement,
    LayoutId, Pixels, Point, Window, px, size,
    style::{Font, FontStyle, TextAlign, TextStyle},
};

/// A text that is cheap to copy.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SharedString(Shared);

#[derive(Clone, Debug)]
enum Shared {
    Static(&'static str),
    Counted(Arc<str>),
}

impl PartialEq for Shared {
    fn eq(&self, other: &Self) -> bool {
        self.text() == other.text()
    }
}
impl Eq for Shared {}
impl std::hash::Hash for Shared {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.text().hash(state);
    }
}
impl Shared {
    fn text(&self) -> &str {
        match self {
            Self::Static(text) => text,
            Self::Counted(text) => text,
        }
    }
}

impl SharedString {
    /// A text written in the program.
    pub const fn new_static(text: &'static str) -> Self {
        Self(Shared::Static(text))
    }
}
impl Deref for SharedString {
    type Target = str;
    fn deref(&self) -> &str {
        self.0.text()
    }
}
impl Default for SharedString {
    fn default() -> Self {
        Self::new_static("")
    }
}
impl AsRef<str> for SharedString {
    fn as_ref(&self) -> &str {
        self
    }
}
impl From<&'static str> for SharedString {
    fn from(text: &'static str) -> Self {
        Self::new_static(text)
    }
}
impl From<String> for SharedString {
    fn from(text: String) -> Self {
        Self(Shared::Counted(text.into()))
    }
}

/// A line under a text.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UnderlineStyle {
    /// How thick it is.
    pub thickness: Pixels,
    /// Its color, if it is not that of the text.
    pub color: Option<Hsla>,
    /// Whether it goes up and down, as under a word with mistakes.
    pub wavy: bool,
}
/// A line through a text.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StrikethroughStyle {
    /// How thick it is.
    pub thickness: Pixels,
    /// Its color, if it is not that of the text.
    pub color: Option<Hsla>,
}

/// A stretch of text with one look.
#[derive(Clone, Debug, PartialEq)]
pub struct TextRun {
    /// Its length in bytes.
    pub len: usize,
    /// Its font.
    pub font: Font,
    /// Its color.
    pub color: Hsla,
    /// Color behind it.
    pub background_color: Option<Hsla>,
    /// Line under it.
    pub underline: Option<UnderlineStyle>,
    /// Line through it.
    pub strikethrough: Option<StrikethroughStyle>,
}

/// What changes the shape of the letters.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Face {
    family: SharedString,
    weight: u32,
    style: FontStyle,
}

impl From<&Font> for Face {
    fn from(font: &Font) -> Self {
        Self {
            family: font.family.clone(),
            weight: font.weight.0.to_bits(),
            style: font.style,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    text: SharedString,
    face: Face,
    /// The runs after the first one, with the byte where each begins.
    more: Vec<(usize, Face)>,
    size: u32,
    width: Option<u32>,
}

/// How a run is drawn. It does not change the shape of its letters.
#[derive(Clone, Copy, Debug)]
struct Look {
    color: Hsla,
    background: Option<Hsla>,
    underline: Option<UnderlineStyle>,
    strikethrough: Option<StrikethroughStyle>,
}

impl Look {
    fn plain(color: Hsla) -> Self {
        Self {
            color,
            background: None,
            underline: None,
            strikethrough: None,
        }
    }
}

/// The number of a run, which goes with its letters through the layout.
type RunIndex = u32;

/// A text ready to be drawn.
pub(crate) struct Shaped {
    layout: Layout<RunIndex>,
    width: f32,
    /// Where each character begins in the first line, and its end.
    stops: Vec<(usize, f32)>,
}

impl Shaped {
    fn lines(&self) -> usize {
        self.layout.len().max(1)
    }
}

/// Font files added at run time, for all the windows, in the order they came.
static ADDED: Mutex<Vec<(String, Arc<[u8]>)>> = Mutex::new(Vec::new());

/// Make a font file available to the texts of every window, under a family
/// name. The first file of a name stays.
pub fn register_font(family: &str, data: Arc<[u8]>) {
    let mut added = ADDED.lock().unwrap_or_else(|p| p.into_inner());
    if !added.iter().any(|(known, _)| known == family) {
        added.push((family.to_owned(), data));
    }
}

#[derive(Default)]
struct Shaper {
    fonts: FontContext,
    /// How many of [`ADDED`] are in `fonts`.
    added: usize,
    layouts: LayoutContext<RunIndex>,
    /// Texts of this frame and of the one before.
    current: HashMap<Key, Rc<Shaped>>,
    previous: HashMap<Key, Rc<Shaped>>,
}

/// Shapes texts and remembers those in use.
#[derive(Clone, Default)]
pub struct TextSystem(Rc<RefCell<Shaper>>);

impl TextSystem {
    /// Forget the texts that the last frame did not show.
    pub(crate) fn finish_frame(&self) {
        let shaper = &mut *self.0.borrow_mut();
        shaper.previous = std::mem::take(&mut shaper.current);
    }

    pub(crate) fn shape(
        &self,
        text: &SharedString,
        font: &Font,
        size: Pixels,
        width: Option<f32>,
    ) -> Rc<Shaped> {
        self.shape_key(Key {
            text: text.clone(),
            face: font.into(),
            more: Vec::new(),
            size: size.0.to_bits(),
            width: width.map(f32::to_bits),
        })
    }

    fn shape_key(&self, key: Key) -> Rc<Shaped> {
        let shaper = &mut *self.0.borrow_mut();
        if let Some(known) = shaper.current.get(&key) {
            return known.clone();
        }
        let shaped = match shaper.previous.remove(&key) {
            Some(known) => known,
            None => Rc::new(shaper.build(&key)),
        };
        shaper.current.insert(key, shaped.clone());
        shaped
    }

    /// Prepare a text that breaks into lines, with the look of each run.
    pub fn shape_text(
        &self,
        text: SharedString,
        size: Pixels,
        runs: &[TextRun],
        wrap: Option<Pixels>,
        _most_lines: Option<usize>,
    ) -> anyhow::Result<Vec<WrappedLine>> {
        let (shaped, looks) = self.shape_runs(&text, size, runs, wrap);
        Ok(vec![WrappedLine { shaped, looks }])
    }

    /// Prepare a line, with the look of each run.
    pub fn shape_line(
        &self,
        text: SharedString,
        size: Pixels,
        runs: &[TextRun],
        _force_width: Option<Pixels>,
    ) -> ShapedLine {
        let (shaped, looks) = self.shape_runs(&text, size, runs, None);
        ShapedLine {
            shaped,
            text,
            looks,
        }
    }

    fn shape_runs(
        &self,
        text: &SharedString,
        size: Pixels,
        runs: &[TextRun],
        width: Option<Pixels>,
    ) -> (Rc<Shaped>, Rc<[Look]>) {
        let Some(first) = runs.first() else {
            let plain = TextStyle::default();
            let shaped = self.shape(text, &plain.font(), size, width.map(|width| width.0));
            return (shaped, Rc::new([Look::plain(plain.color)]));
        };
        let mut start = first.len;
        let more = runs[1..].iter().map(|run| {
            let from = text.floor_char_boundary(start);
            start += run.len;
            (from, Face::from(&run.font))
        });
        let shaped = self.shape_key(Key {
            text: text.clone(),
            face: (&first.font).into(),
            more: more.collect(),
            size: size.0.to_bits(),
            width: width.map(|width| width.0.to_bits()),
        });
        let looks = runs.iter().map(|run| Look {
            color: run.color,
            background: run.background_color,
            underline: run.underline,
            strikethrough: run.strikethrough,
        });
        (shaped, looks.collect())
    }
}

impl Shaper {
    /// Take the fonts added since the last text was shaped.
    fn take_fonts(&mut self) {
        let added = ADDED.lock().unwrap_or_else(|p| p.into_inner());
        for (family, data) in &added[self.added..] {
            let named = parley::fontique::FontInfoOverride {
                family_name: Some(family),
                ..Default::default()
            };
            let blob = parley::fontique::Blob::new(Arc::new(data.clone()));
            self.fonts.collection.register_fonts(blob, Some(named));
        }
        self.added = added.len();
    }

    fn build(&mut self, key: &Key) -> Shaped {
        self.take_fonts();
        let text = &*key.text;
        let mut builder = self
            .layouts
            .ranged_builder(&mut self.fonts, text, 1.0, false);
        let families = |face: &Face| {
            let own = FontFamilyName::named(&face.family).into_owned();
            [own, FontFamilyName::Generic(GenericFamily::SansSerif)]
        };
        let slant = |style| match style {
            FontStyle::Italic => parley::FontStyle::Italic,
            _ => parley::FontStyle::Normal,
        };
        let weight = |bits| parley::FontWeight::new(f32::from_bits(bits));
        let first = families(&key.face);
        builder.push_default(StyleProperty::FontFamily(first.as_slice().into()));
        builder.push_default(StyleProperty::FontSize(f32::from_bits(key.size)));
        builder.push_default(StyleProperty::FontWeight(weight(key.face.weight)));
        builder.push_default(StyleProperty::FontStyle(slant(key.face.style)));
        for (index, (start, face)) in key.more.iter().enumerate() {
            let end = key.more.get(index + 1).map_or(text.len(), |next| next.0);
            if *start >= end {
                continue;
            }
            let range = *start..end;
            let names = families(face);
            builder.push(
                StyleProperty::FontFamily(names.as_slice().into()),
                range.clone(),
            );
            builder.push(
                StyleProperty::FontWeight(weight(face.weight)),
                range.clone(),
            );
            builder.push(StyleProperty::FontStyle(slant(face.style)), range.clone());
            builder.push(StyleProperty::Brush(index as RunIndex + 1), range);
        }
        let width = key.width.map(f32::from_bits);
        let mut layout = builder.build(text);
        layout.break_all_lines(width);
        let mut stops = Vec::new();
        let mut x = 0.0;
        if let Some(line) = layout.get(0) {
            for run in line.runs() {
                for cluster in run.visual_clusters() {
                    stops.push((cluster.text_range().start, x));
                    x += cluster.advance();
                }
            }
        }
        stops.push((text.len(), x));
        Shaped {
            width: layout.full_width(),
            layout,
            stops,
        }
    }
}

/// A line of text ready to be drawn.
#[derive(Clone)]
pub struct ShapedLine {
    shaped: Rc<Shaped>,
    text: SharedString,
    looks: Rc<[Look]>,
}

impl ShapedLine {
    /// Its text.
    pub fn text(&self) -> &str {
        &self.text
    }
    /// Its width.
    pub fn width(&self) -> Pixels {
        px(self.shaped.width)
    }
    /// Where the character at a byte begins.
    pub fn x_for_index(&self, index: usize) -> Pixels {
        let stops = &self.shaped.stops;
        let at = stops.partition_point(|(byte, _)| *byte < index);
        px(stops[at.min(stops.len() - 1)].1)
    }
    /// The byte whose character begins closest to a place.
    pub fn closest_index_for_x(&self, x: Pixels) -> usize {
        self.shaped
            .stops
            .iter()
            .min_by(|a, b| (a.1 - x.0).abs().total_cmp(&(b.1 - x.0).abs()))
            .map_or(0, |stop| stop.0)
    }
    /// Draw it in the middle of a line that starts at a point.
    pub fn paint(
        &self,
        origin: Point<Pixels>,
        line_height: Pixels,
        window: &mut Window,
        _cx: &mut App,
    ) -> anyhow::Result<()> {
        let room = (TextAlign::Left, 0.0);
        paint(&self.shaped, origin, line_height, &self.looks, room, window);
        Ok(())
    }
}

/// A text with its lines ready to be drawn.
#[derive(Clone)]
pub struct WrappedLine {
    shaped: Rc<Shaped>,
    looks: Rc<[Look]>,
}

impl WrappedLine {
    /// The room it takes with lines of some height.
    pub fn size(&self, line_height: Pixels) -> crate::Size<Pixels> {
        size(
            px(self.shaped.width),
            line_height * self.shaped.lines() as f32,
        )
    }
    /// Draw it from a point, with its lines at a side of an area.
    pub fn paint(
        &self,
        origin: Point<Pixels>,
        line_height: Pixels,
        align: TextAlign,
        bounds: Option<Bounds<Pixels>>,
        window: &mut Window,
        _cx: &mut App,
    ) -> anyhow::Result<()> {
        let width = bounds.map_or(self.shaped.width, |bounds| bounds.size.width.0);
        let room = (align, width);
        paint(&self.shaped, origin, line_height, &self.looks, room, window);
        Ok(())
    }
}

fn paint(
    shaped: &Shaped,
    origin: Point<Pixels>,
    line_height: Pixels,
    looks: &[Look],
    (align, room): (TextAlign, f32),
    window: &mut Window,
) {
    if window.opacity <= 0.0 {
        return;
    }
    let scale = f64::from(window.scale_factor());
    let opacity = window.opacity;
    // The box of the text starts on a whole pixel, as those around it do.
    let start = (origin.y.0 * window.scale_factor()).round() / window.scale_factor();
    for (index, line) in shaped.layout.lines().enumerate() {
        let metrics = line.metrics();
        // The layout only has these in whole pixels.
        let (ascent, descent) = line.runs().fold((0.0_f32, 0.0_f32), |(up, down), run| {
            let metrics = run.font_metrics();
            (up.max(metrics.ascent), down.max(metrics.descent))
        });
        let top = start + index as f32 * line_height.0;
        let baseline = top + (line_height.0 + ascent - descent) / 2.0;
        // Baselines on whole pixels, or the letters of a line would blur.
        let baseline = (f64::from(baseline) * scale).floor();
        let free = room - metrics.advance;
        let left = origin.x.0
            + match align {
                TextAlign::Left => 0.0,
                TextAlign::Center => free / 2.0,
                TextAlign::Right => free,
            };
        let place = Affine::translate((f64::from(left) * scale, baseline)) * Affine::scale(scale);
        let runs = || {
            line.items().filter_map(|item| {
                let parley::PositionedLayoutItem::GlyphRun(glyphs) = item else {
                    return None;
                };
                let look = looks.get(glyphs.style().brush as usize)?;
                Some((glyphs, look))
            })
        };
        // What is behind goes first, or it would cover the end of the letters
        // before it.
        let up = f64::from(top) - baseline / scale;
        for (glyphs, look) in runs() {
            if let Some(color) = look.background {
                let from = f64::from(glyphs.offset());
                let to = from + f64::from(glyphs.advance());
                let area = Rect::new(from, up, to, up + f64::from(line_height.0));
                let brush = crate::paint::faded(color, opacity);
                (window.scene).fill(Fill::NonZero, place, brush, None, &area);
            }
        }
        for (glyphs, look) in runs() {
            let brush = crate::paint::faded(look.color, opacity);
            // Light letters on a dark background look thinner than they are,
            // and small ones thinner than the system draws them. This makes up
            // for it, always by the same part of a pixel.
            let more = (0.07 + 0.07 * f64::from(look.color.l)) / scale;
            let bold = vello::FontEmbolden::new(Diagonal2::new(more, more * 0.7));
            let (run, line_baseline) = (glyphs.run(), glyphs.baseline());
            let coords: Vec<_> = run
                .normalized_coords()
                .iter()
                .map(|c| c.to_bits())
                .collect();
            window
                .scene
                .draw_glyphs(run.font())
                .font_size(run.font_size())
                .normalized_coords(&coords)
                .hint(true)
                .font_embolden(bold)
                .transform(place)
                .brush(brush)
                .draw(
                    Fill::NonZero,
                    glyphs.positioned_glyphs().map(|glyph| vello::Glyph {
                        id: glyph.id,
                        x: glyph.x,
                        y: glyph.y - line_baseline,
                    }),
                );
            let metrics = glyphs.run().font_metrics();
            let mut rule = |offset: f32, thickness: Pixels, color: Option<Hsla>, wavy| {
                let from = f64::from(glyphs.offset());
                let to = from + f64::from(glyphs.advance());
                let brush = crate::paint::faded(color.unwrap_or(look.color), opacity);
                // Never thinner than a pixel, and on whole ones.
                let thick = (f64::from(thickness.0) * scale).round().max(1.0) / scale;
                let y = (f64::from(-offset) * scale).round() / scale;
                if wavy {
                    let path = wave(from, to, y + thick, thick);
                    (window.scene).stroke(&Stroke::new(thick), place, brush, None, &path);
                } else {
                    let line = Rect::new(from, y, to, y + thick);
                    (window.scene).fill(Fill::NonZero, place, brush, None, &line);
                }
            };
            if let Some(line) = look.underline {
                rule(
                    metrics.underline_offset,
                    line.thickness,
                    line.color,
                    line.wavy,
                );
            }
            if let Some(line) = look.strikethrough {
                rule(
                    metrics.strikethrough_offset,
                    line.thickness,
                    line.color,
                    false,
                );
            }
        }
    }
}

/// A line that goes up and down between two places. Its waves are where they
/// would be if it began at zero, so those of two runs join.
fn wave(from: f64, to: f64, y: f64, thick: f64) -> BezPath {
    let step = thick * 2.0;
    let height = |x: f64| {
        let turn = (x / step).rem_euclid(2.0);
        y + thick * (1.0 - 2.0 * (turn - 1.0).abs())
    };
    let mut path = BezPath::new();
    path.move_to((from, height(from)));
    let mut x = ((from / step).floor() + 1.0) * step;
    while x < to {
        path.line_to((x, height(x)));
        x += step;
    }
    path.line_to((to, height(to)));
    path
}

/// The element for a string.
pub struct TextElement(SharedString);

impl IntoElement for SharedString {
    type Element = TextElement;
    fn into_element(self) -> TextElement {
        TextElement(self)
    }
}
impl IntoElement for &'static str {
    type Element = TextElement;
    fn into_element(self) -> TextElement {
        TextElement(self.into())
    }
}
impl IntoElement for String {
    type Element = TextElement;
    fn into_element(self) -> TextElement {
        TextElement(self.into())
    }
}
impl IntoElement for TextElement {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

/// The start of a text that fits in a width with an ellipsis after it.
fn shortened(text: &str, shaped: &Shaped, width: f32, ellipsis: f32) -> SharedString {
    let room = (width - ellipsis).max(0.0);
    let end = shaped
        .stops
        .iter()
        .take_while(|(_, x)| *x <= room)
        .last()
        .map_or(0, |stop| stop.0);
    format!("{}…", text[..end].trim_end()).into()
}

impl Element for TextElement {
    type RequestLayoutState = TextStyle;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, TextStyle) {
        let style = window.text_style();
        let (text, system) = (self.0.clone(), window.text_system().clone());
        let (font, font_size, line, wraps) = (
            style.font(),
            style.font_size,
            style.text_line_height().0,
            style.wraps,
        );
        let layout = window.request_measured_layout(move |known, available| {
            let limit = known.width.or(match available.width {
                taffy::AvailableSpace::Definite(width) => Some(width),
                // A text breaks when its container is narrow, but does not
                // make it narrower.
                _ => None,
            });
            let natural = system.shape(&text, &font, font_size, None);
            let shaped = match limit {
                Some(limit) if wraps && natural.width > limit => {
                    system.shape(&text, &font, font_size, Some(limit))
                }
                _ => natural,
            };
            size(shaped.width.ceil(), shaped.lines() as f32 * line)
        });
        (layout, style)
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut TextStyle,
        _: &mut Window,
        _: &mut App,
    ) {
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        style: &mut TextStyle,
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) {
        if bounds.intersect(&window.content_mask()).is_empty() {
            return;
        }
        let system = window.text_system().clone();
        let (font, width) = (style.font(), bounds.size.width.0);
        let shape = |text: &SharedString, width| system.shape(text, &font, style.font_size, width);
        let mut shaped = shape(&self.0, None);
        // Measured widths are whole pixels, so there is always this much.
        if shaped.width > width + 0.5 {
            if style.wraps {
                shaped = shape(&self.0, Some(width));
            } else if style.ellipsis {
                let dots = shape(&SharedString::new_static("…"), None).width;
                shaped = shape(&shortened(&self.0, &shaped, width, dots), None);
            }
        }
        // The color may have changed since the layout, with the pointer.
        let color = window.text_style().color;
        let room = (style.text_align, width);
        paint(
            &shaped,
            bounds.origin,
            style.text_line_height(),
            &[Look::plain(color)],
            room,
            window,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(system: &TextSystem, text: &str) -> ShapedLine {
        system.shape_line(text.to_owned().into(), px(13.0), &[], None)
    }

    #[test]
    fn places_and_bytes_match_in_accented_text() {
        let system = TextSystem::default();
        let line = line(&system, "añó");
        for index in [0, 1, 3, 5] {
            assert_eq!(line.closest_index_for_x(line.x_for_index(index)), index);
        }
        assert_eq!(line.closest_index_for_x(px(-10.0)), 0);
        assert_eq!(line.closest_index_for_x(px(1000.0)), 5);
        assert_eq!(line.x_for_index(99), line.x_for_index(5));
    }

    #[test]
    fn a_text_that_does_not_fit_ends_with_an_ellipsis_and_fits() {
        let system = TextSystem::default();
        let full = line(&system, "Diseño de una tarjeta muy larga");
        let dots = line(&system, "…").width().0;
        for room in [30.0, 60.0, 120.0] {
            let short = shortened(full.text(), &full.shaped, room, dots);
            assert!(short.ends_with('…'));
            assert!(line(&system, &short).width().0 <= room + 0.5, "{room}");
        }
    }

    #[test]
    fn texts_are_kept_only_while_they_are_shown() {
        let system = TextSystem::default();
        let first = line(&system, "uno");
        system.finish_frame();
        let second = line(&system, "uno");
        assert!(Rc::ptr_eq(&first.shaped, &second.shaped));
        system.finish_frame();
        system.finish_frame();
        assert!(!Rc::ptr_eq(&first.shaped, &line(&system, "uno").shaped));
    }

    fn run(len: usize, weight: f32) -> TextRun {
        let plain = TextStyle::default();
        TextRun {
            len,
            font: Font {
                weight: crate::FontWeight(weight),
                ..plain.font()
            },
            color: plain.color,
            background_color: None,
            underline: None,
            strikethrough: None,
        }
    }

    #[test]
    fn each_run_of_a_line_has_its_own_letters() {
        let system = TextSystem::default();
        let text = SharedString::from("milímetro milímetro");
        let half = text.find(' ').unwrap();
        let shape = |runs: &[TextRun]| system.shape_line(text.clone(), px(20.0), runs, None);
        let light = shape(&[run(text.len(), 400.0)]);
        let heavy = shape(&[run(text.len(), 700.0)]);
        let both = shape(&[run(half, 400.0), run(text.len() - half, 700.0)]);
        assert!(light.width() < both.width() && both.width() < heavy.width());
        assert_eq!(both.x_for_index(half), light.x_for_index(half));
        // Lengths that are too long, or that end inside a letter, are not a
        // reason to stop.
        shape(&[run(4, 400.0), run(900, 700.0), run(3, 400.0)]);
        shape(&[run(0, 400.0), run(4, 700.0)]);
    }

    #[test]
    fn the_same_text_with_other_colors_is_shaped_once() {
        let system = TextSystem::default();
        let shape = |color| {
            let runs = [
                run(1, 400.0),
                TextRun {
                    color,
                    ..run(2, 400.0)
                },
            ];
            system.shape_line("uno".into(), px(13.0), &runs, None)
        };
        let [red, blue] = [0xff0000, 0x0000ff].map(|color| shape(crate::rgb(color).into()));
        assert!(Rc::ptr_eq(&red.shaped, &blue.shaped));
        assert!(red.looks[1].color != blue.looks[1].color);
    }

    #[test]
    fn lines_and_backgrounds_are_drawn_only_where_they_go() {
        let (app, _) = &mut (App::new_app(crate::task::Tasks::new(|| ()).0), ());
        let mut shapes = |change: &dyn Fn(&mut TextRun)| {
            let mut window = Window::new(size(px(200.0), px(100.0)), 1.0);
            let mut runs = [run(3, 400.0), run(4, 400.0)];
            change(&mut runs[1]);
            let system = window.text_system().clone();
            let line = system.shape_line("uno dos".into(), px(13.0), &runs, None);
            let origin = crate::point(px(0.0), px(0.0));
            line.paint(origin, px(20.0), &mut window, app).unwrap();
            window.scene.encoding().n_paths
        };
        let plain = shapes(&|_| ());
        let thickness = px(1.0);
        for wavy in [false, true] {
            let line = UnderlineStyle {
                thickness,
                wavy,
                color: None,
            };
            assert_eq!(shapes(&|run| run.underline = Some(line)), plain + 1);
        }
        let line = StrikethroughStyle {
            thickness,
            color: None,
        };
        assert_eq!(shapes(&|run| run.strikethrough = Some(line)), plain + 1);
        assert_eq!(
            shapes(&|run| run.background_color = Some(run.color)),
            plain + 1
        );
    }

    #[test]
    fn a_wave_covers_its_line_and_stays_near_it() {
        use vello::kurbo::Shape as _;
        let area = wave(3.0, 50.0, 10.0, 1.0).bounding_box();
        assert_eq!((area.x0, area.x1), (3.0, 50.0));
        assert!(area.y0 >= 9.0 && area.y1 <= 11.0);
        assert!(!wave(3.0, 3.0, 10.0, 1.0).is_empty());
    }
}
