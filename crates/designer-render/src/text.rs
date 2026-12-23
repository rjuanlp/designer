//! Shared document-space layout and measurement. Font discovery is lazy.
use designer_core::{LineHeight, TextAlign, TextStyle};
use parley::{FontContext, Layout, LayoutContext, StyleProperty};

/// The layout cache is cleared when it holds this many. A page may show
/// thousands of texts, and laying them out again on each frame is slow.
pub const MAX_LAYOUT_ENTRIES: usize = 4096;

/// Font files added at run time (downloaded or embedded in a document), in
/// the order they were added. Every text context registers them before its
/// next layout, so canvas, measurement and editing see the same families.
static EXTRA_FONTS: std::sync::Mutex<Vec<ExtraFont>> = std::sync::Mutex::new(Vec::new());

struct ExtraFont {
    id: String,
    family: String,
    data: std::sync::Arc<[u8]>,
}

/// Make a font file available to text layout. `id` identifies the file
/// (its content hash); adding the same id again does nothing. Text styles find
/// it as `family`, whatever name the file has inside.
pub fn register_font(id: &str, family: &str, data: std::sync::Arc<[u8]>) {
    let mut fonts = EXTRA_FONTS.lock().unwrap_or_else(|p| p.into_inner());
    if !fonts.iter().any(|known| known.id == id) {
        fonts.push(ExtraFont {
            id: id.to_owned(),
            family: family.to_owned(),
            data,
        });
    }
}

/// A layout and what it was made from.
type Entry = (String, TextStyle, Option<f64>, Layout<()>);

#[derive(Default)]
pub(crate) struct TextContext {
    resources: Option<(FontContext, LayoutContext<()>)>,
    /// Layouts by the hash of their content, size and width.
    entries: std::collections::HashMap<u64, Vec<Entry>>,
    kept: usize,
    /// How many of [`EXTRA_FONTS`] the font context has registered.
    registered: usize,
}

impl TextContext {
    /// Register fonts added since the last layout and forget layouts that
    /// may have used a fallback for them.
    fn sync_fonts(&mut self) {
        let fonts = EXTRA_FONTS.lock().unwrap_or_else(|p| p.into_inner());
        if fonts.len() == self.registered {
            return;
        }
        if let Some((context, _)) = &mut self.resources {
            for font in &fonts[self.registered..] {
                let blob = parley::fontique::Blob::new(std::sync::Arc::new(font.data.clone()));
                let named = parley::fontique::FontInfoOverride {
                    family_name: Some(&font.family),
                    ..Default::default()
                };
                context.collection.register_fonts(blob, Some(named));
            }
            self.entries.clear();
            self.kept = 0;
        }
        self.registered = fonts.len();
    }

    pub(crate) fn layout(
        &mut self,
        content: &str,
        style: &TextStyle,
        width: Option<f64>,
    ) -> &Layout<()> {
        if self.resources.is_none() {
            self.resources = Some((FontContext::new(), LayoutContext::new()));
            self.registered = 0;
        }
        self.sync_fonts();
        let key = {
            use std::hash::BuildHasher;
            let parts = (content, style.size.to_bits(), width.map(f64::to_bits));
            self.entries.hasher().hash_one(parts)
        };
        let known = self.entries.get(&key).and_then(|same| {
            same.iter()
                .position(|(c, s, w, _)| c == content && s == style && *w == width)
        });
        if let Some(index) = known {
            return &self.entries[&key][index].3;
        }
        let (fonts, layouts) = self
            .resources
            .get_or_insert_with(|| (FontContext::new(), LayoutContext::new()));
        let mut builder = layouts.ranged_builder(fonts, content, 1.0, false);
        let families = [
            parley::FontFamilyName::named(&style.family),
            parley::FontFamilyName::Generic(parley::GenericFamily::SansSerif),
        ];
        builder.push_default(StyleProperty::FontFamily(families.as_slice().into()));
        builder.push_default(StyleProperty::FontSize(style.size as f32));
        builder.push_default(StyleProperty::FontWeight(parley::FontWeight::new(
            f32::from(style.weight),
        )));
        builder.push_default(StyleProperty::FontStyle(if style.italic {
            parley::FontStyle::Italic
        } else {
            parley::FontStyle::Normal
        }));
        builder.push_default(StyleProperty::LetterSpacing(style.letter_spacing as f32));
        builder.push_default(StyleProperty::LineHeight(match style.line_height {
            LineHeight::Auto => parley::LineHeight::MetricsRelative(1.0),
            LineHeight::Percent(p) => parley::LineHeight::Absolute((style.size * p / 100.0) as f32),
            LineHeight::Pixels(px) => parley::LineHeight::Absolute(px as f32),
        }));
        let mut layout = builder.build(content);
        layout.set_alignment(
            match style.align {
                TextAlign::Left => parley::Alignment::Left,
                TextAlign::Center => parley::Alignment::Center,
                TextAlign::Right => parley::Alignment::Right,
                TextAlign::Justify => parley::Alignment::Justify,
            },
            Default::default(),
        );
        layout.break_all_lines(width.map(|w| w as f32));
        if self.kept >= MAX_LAYOUT_ENTRIES {
            self.entries.clear();
            self.kept = 0;
        }
        self.kept += 1;
        let same = self.entries.entry(key).or_default();
        same.push((content.into(), style.clone(), width, layout));
        &same[same.len() - 1].3
    }
}

/// Measure using precisely the renderer's layout, with a minimum clickable width of one.
/// An empty string retains the font metrics of one empty line.
pub fn measure(
    ctx: &mut crate::RenderContext,
    content: &str,
    style: &TextStyle,
    max_width: Option<f64>,
) -> (f64, f64) {
    let layout = ctx.text.layout(content, style, max_width);
    (
        f64::from(layout.width()).max(1.0),
        f64::from(layout.height()),
    )
}

/// The wrapping width the renderer uses for a text node with these bounds.
pub fn layout_width(style: &TextStyle, bounds_width: f64) -> Option<f64> {
    (style.sizing != designer_core::TextSizing::AutoWidth).then_some(bounds_width)
}

fn bounding_rect(b: parley::BoundingBox) -> designer_core::Rect {
    designer_core::Rect::new(b.x0, b.y0, (b.x1 - b.x0).max(0.0), (b.y1 - b.y0).max(0.0))
}

/// Caret rectangle before byte `index`, relative to the text box origin.
/// `width` is the wrapping width from [`layout_width`].
pub fn caret(
    ctx: &mut crate::RenderContext,
    content: &str,
    style: &TextStyle,
    width: Option<f64>,
    index: usize,
    caret_width: f64,
) -> designer_core::Rect {
    let layout = ctx.text.layout(content, style, width);
    let affinity = if index > 0 && content[..index.min(content.len())].ends_with('\n') {
        parley::Affinity::Downstream
    } else {
        parley::Affinity::Upstream
    };
    let cursor = parley::Cursor::from_byte_index(layout, index.min(content.len()), affinity);
    bounding_rect(cursor.geometry(layout, caret_width as f32))
}

/// Byte index closest to a point relative to the text box origin.
pub fn index_at(
    ctx: &mut crate::RenderContext,
    content: &str,
    style: &TextStyle,
    width: Option<f64>,
    x: f64,
    y: f64,
) -> usize {
    let layout = ctx.text.layout(content, style, width);
    parley::Cursor::from_point(layout, x as f32, y as f32)
        .index()
        .min(content.len())
}

/// Rectangles covering the selected byte range, relative to the box origin.
pub fn selection(
    ctx: &mut crate::RenderContext,
    content: &str,
    style: &TextStyle,
    width: Option<f64>,
    range: std::ops::Range<usize>,
) -> Vec<designer_core::Rect> {
    if range.is_empty() {
        return Vec::new();
    }
    let layout = ctx.text.layout(content, style, width);
    let anchor = parley::Cursor::from_byte_index(
        layout,
        range.start.min(content.len()),
        parley::Affinity::Downstream,
    );
    let focus = parley::Cursor::from_byte_index(
        layout,
        range.end.min(content.len()),
        parley::Affinity::Upstream,
    );
    parley::Selection::new(anchor, focus)
        .geometry(layout)
        .into_iter()
        .map(|(b, _)| bounding_rect(b))
        .collect()
}

/// Which file of a family to write a text with: the one closest to regular
/// upright letters, if it has all of them.
pub fn plainest(files: &[Vec<u8>], text: &str) -> Option<usize> {
    use skrifa::MetadataProvider;
    let far = |data: &[u8]| -> Option<f32> {
        let font = skrifa::FontRef::from_index(data, 0).ok()?;
        let letters = font.charmap();
        let has = |letter: char| letter.is_whitespace() || letters.map(letter).is_some();
        if letters.is_symbol() || !text.chars().all(has) {
            return None;
        }
        let looks = font.attributes();
        let slanted = looks.style != skrifa::attribute::Style::Normal;
        let leaning = if slanted { 1000.0 } else { 0.0 };
        Some((looks.weight.value() - 400.0).abs() + leaning)
    };
    (files.iter().enumerate())
        .filter_map(|(index, data)| Some((index, far(data)?)))
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(index, _)| index)
}

/// The family that is used in place of one that is not there.
pub fn fallback_family() -> Option<String> {
    let mut fonts = FontContext::new();
    let family = (fonts.collection)
        .generic_families(parley::GenericFamily::SansSerif)
        .next()?;
    fonts.collection.family_name(family).map(str::to_owned)
}

/// System font family names for the picker, sorted and deduplicated.
pub fn system_font_families() -> Vec<String> {
    let mut fonts = FontContext::new();
    let mut names: Vec<_> = fonts.collection.family_names().map(str::to_owned).collect();
    names.sort();
    names.dedup();
    names
}

/// The families whose letters are pictures, such as Wingdings: a name written
/// with them cannot be read. It opens every font, so not on the interface thread.
pub fn symbol_families(families: &[String]) -> std::collections::HashSet<String> {
    use skrifa::MetadataProvider;
    let mut fonts = FontContext::new();
    let mut symbols = |name: &str| -> Option<bool> {
        let family = fonts.collection.family_by_name(name)?;
        let font = family.default_font()?;
        let data = font.load(None)?;
        let font = skrifa::FontRef::from_index(data.as_ref(), font.index()).ok()?;
        Some(font.charmap().is_symbol())
    };
    let found = families.iter().filter(|name| symbols(name) == Some(true));
    found.cloned().collect()
}

pub(crate) fn draw(
    scene: &mut vello::Scene,
    ctx: &mut crate::RenderContext,
    content: &str,
    style: &TextStyle,
    bounds: designer_core::Rect,
    transform: vello::kurbo::Affine,
    (brush, brush_transform): (&vello::peniko::Brush, Option<vello::kurbo::Affine>),
) {
    let width = (style.sizing != designer_core::TextSizing::AutoWidth).then_some(bounds.width);
    let layout = ctx.text.layout(content, style, width);
    for line in layout.lines() {
        for item in line.items() {
            if let parley::PositionedLayoutItem::GlyphRun(glyphs) = item {
                let run = glyphs.run();
                let coords: Vec<_> = run
                    .normalized_coords()
                    .iter()
                    .map(|c| c.to_bits())
                    .collect();
                scene
                    .draw_glyphs(run.font())
                    .font_size(run.font_size())
                    .normalized_coords(&coords)
                    .hint(false)
                    .transform(transform * vello::kurbo::Affine::translate((bounds.x, bounds.y)))
                    .brush(brush)
                    .brush_transform(brush_transform)
                    .draw(
                        vello::peniko::Fill::NonZero,
                        glyphs.positioned_glyphs().map(|g| vello::Glyph {
                            id: g.id,
                            x: g.x,
                            y: g.y,
                        }),
                    );
            }
        }
    }
}

/// A line of a text as it was laid out, from the corner of its box.
pub(crate) struct Line {
    /// What it says, without the spaces and breaks at its end.
    pub text: String,
    /// Where it starts.
    pub x: f64,
    /// Where its letters stand.
    pub baseline: f64,
    /// How wide it is, when it was stretched to fill the box.
    pub stretched: Option<f64>,
}

/// The lines of a text, for programs that lay out their own.
pub(crate) fn lines(
    ctx: &mut crate::RenderContext,
    content: &str,
    style: &TextStyle,
    bounds_width: f64,
) -> Vec<Line> {
    let width = layout_width(style, bounds_width);
    let layout = ctx.text.layout(content, style, width);
    layout
        .lines()
        .filter_map(|line| {
            let mut runs = line.items().filter_map(|item| match item {
                parley::PositionedLayoutItem::GlyphRun(run) => Some(run),
                _ => None,
            });
            let first = runs.next()?;
            let (start, mut end) = (first.offset(), first.offset() + first.advance());
            for run in runs {
                end = end.max(run.offset() + run.advance());
            }
            let metrics = line.metrics();
            let natural = metrics.advance - metrics.hanging_advance;
            let across = end - start - metrics.hanging_advance;
            let text = content.get(line.text_range())?.trim_end().to_owned();
            (!text.is_empty()).then(|| Line {
                text,
                x: f64::from(start),
                baseline: f64::from(first.baseline()),
                stretched: (style.align == TextAlign::Justify && across > natural + 0.5)
                    .then(|| f64::from(across)),
            })
        })
        .collect()
}

/// Letters of one font on a line, for files that place each letter.
pub(crate) struct GlyphRun {
    /// The file of the font.
    pub file: parley::fontique::Blob<u8>,
    /// Which font of the file.
    pub index: u32,
    /// How the shape of a variable font is changed.
    pub variations: Vec<([u8; 4], f32)>,
    /// Size of the letters.
    pub size: f32,
    /// Where the first one starts, from the corner of the box.
    pub x: f32,
    /// Where they stand.
    pub y: f32,
    /// The letters, and which part of the text each one says.
    pub glyphs: Vec<krilla::text::KrillaGlyph>,
}

impl GlyphRun {
    /// The variations, to tell fonts apart.
    pub fn key(&self) -> Vec<([u8; 4], u32)> {
        let bits = self.variations.iter();
        bits.map(|(tag, value)| (*tag, value.to_bits())).collect()
    }

    pub fn font(&self) -> Option<krilla::text::Font> {
        let file: std::sync::Arc<dyn AsRef<[u8]> + Send + Sync> =
            std::sync::Arc::new(self.file.clone());
        let variations: Vec<_> = (self.variations.iter())
            .map(|(tag, value)| (krilla::text::Tag::new(tag), *value))
            .collect();
        krilla::text::Font::new_variable(file.into(), self.index, &variations)
    }
}

/// Every letter of a text in its place.
pub(crate) fn glyph_runs(
    ctx: &mut crate::RenderContext,
    content: &str,
    style: &TextStyle,
    bounds_width: f64,
) -> Vec<GlyphRun> {
    let layout = (ctx.text).layout(content, style, layout_width(style, bounds_width));
    let mut runs = Vec::new();
    for item in layout.lines().flat_map(|line| line.items()) {
        let parley::PositionedLayoutItem::GlyphRun(letters) = item else {
            continue;
        };
        let run = letters.run();
        let size = run.font_size();
        // The text has one style, so these are the letters of the whole run.
        let said = run.visual_clusters().flat_map(|cluster| {
            let range = cluster.text_range();
            cluster.glyphs().map(move |_| range.clone())
        });
        let placed: Vec<_> = letters.positioned_glyphs().zip(said).collect();
        let Some((first, _)) = placed.first() else {
            continue;
        };
        let (start, baseline) = (first.x, letters.baseline());
        let glyphs = (placed.iter().enumerate())
            .map(|(index, (glyph, range))| {
                let next = (placed.get(index + 1)).map_or(glyph.x + glyph.advance, |(n, _)| n.x);
                krilla::text::KrillaGlyph {
                    glyph_id: krilla::text::GlyphId::new(glyph.id),
                    text_range: range.clone(),
                    x_advance: (next - glyph.x) / size,
                    x_offset: 0.0,
                    // Letters grow upwards.
                    y_offset: (baseline - glyph.y) / size,
                    y_advance: 0.0,
                    location: None,
                }
            })
            .collect();
        let data = run.font();
        let synthesis = run.synthesis();
        runs.push(GlyphRun {
            file: data.data.clone(),
            index: data.index,
            variations: (synthesis.variation_settings().iter())
                .map(|(tag, value)| (tag.to_be_bytes(), *value))
                .collect(),
            size,
            x: start,
            y: baseline,
            glyphs,
        });
    }
    runs
}

/// Turns the outline of a letter into a path. Letters grow upwards; pages,
/// downwards.
struct Pen {
    path: vello::kurbo::BezPath,
    x: f64,
    y: f64,
}

impl Pen {
    fn at(&self, x: f32, y: f32) -> (f64, f64) {
        (self.x + f64::from(x), self.y - f64::from(y))
    }
}

impl skrifa::outline::OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(self.at(x, y));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(self.at(x, y));
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.path.quad_to(self.at(cx, cy), self.at(x, y));
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        let (a, b) = (self.at(ax, ay), self.at(bx, by));
        self.path.curve_to(a, b, self.at(x, y));
    }

    fn close(&mut self) {
        self.path.close_path();
    }
}

/// The outlines of the letters of a text in its place. `None` when some have
/// their own colors, as emoji do, and are more than an outline.
pub(crate) fn outlines(
    ctx: &mut crate::RenderContext,
    content: &str,
    style: &TextStyle,
    bounds: designer_core::Rect,
) -> Option<vello::kurbo::BezPath> {
    use skrifa::{FontRef, GlyphId, MetadataProvider, instance, outline::DrawSettings};
    let width = layout_width(style, bounds.width);
    let layout = ctx.text.layout(content, style, width);
    let mut pen = Pen {
        path: vello::kurbo::BezPath::new(),
        x: 0.0,
        y: 0.0,
    };
    for line in layout.lines() {
        for item in line.items() {
            let parley::PositionedLayoutItem::GlyphRun(glyphs) = item else {
                continue;
            };
            let run = glyphs.run();
            let data = run.font();
            let font = FontRef::from_index(data.data.as_ref(), data.index).ok()?;
            let coords: Vec<_> = run
                .normalized_coords()
                .iter()
                .map(|coord| instance::NormalizedCoord::from_bits(coord.to_bits()))
                .collect();
            let size = instance::Size::new(run.font_size());
            let (letters, colored) = (font.outline_glyphs(), font.color_glyphs());
            let pictures = font.bitmap_strikes();
            for glyph in glyphs.positioned_glyphs() {
                let id = GlyphId::new(glyph.id);
                if colored.get(id).is_some() || pictures.glyph_for_size(size, id).is_some() {
                    return None;
                }
                pen.x = bounds.x + f64::from(glyph.x);
                pen.y = bounds.y + f64::from(glyph.y);
                if let Some(letter) = letters.get(id) {
                    let place = instance::LocationRef::new(&coords);
                    letter
                        .draw(DrawSettings::unhinted(size, place), &mut pen)
                        .ok()?;
                }
            }
        }
    }
    Some(pen.path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_written_with_the_plainest_file() {
        let files: Vec<Vec<u8>> = ["segoeuii.ttf", "segoeuib.ttf", "segoeui.ttf"]
            .iter()
            .filter_map(|file| std::fs::read(format!("C:/Windows/Fonts/{file}")).ok())
            .collect();
        // Only where Windows has the font.
        if files.len() == 3 {
            assert_eq!(plainest(&files, "Segoe UI"), Some(2));
            assert_eq!(plainest(&files[..2], "Segoe UI"), Some(1));
            assert_eq!(plainest(&files, "\u{10ffff}"), None);
        }
        assert_eq!(plainest(&[b"no".to_vec()], "a"), None);
    }

    #[test]
    fn measurement_and_cache_contract() {
        let mut ctx = crate::RenderContext::default();
        assert!(ctx.text.resources.is_none());
        let mut style = TextStyle::default();
        let short = measure(&mut ctx, "Hello", &style, None);
        assert!(short.0 > 1.0 && short.1 > 0.0);
        assert_eq!(short, measure(&mut ctx, "Hello", &style, None));
        assert_eq!(ctx.text.entries.len(), 1);
        let long = measure(&mut ctx, "Hello world hello world", &style, None);
        assert!(long.0 > short.0);
        assert!(measure(&mut ctx, "Hello world hello world", &style, Some(50.0)).1 > long.1);
        style.size *= 2.0;
        let big = measure(&mut ctx, "Hello", &style, None);
        assert!(big.0 > short.0 && big.1 > short.1);
        style.family = "Nonexistent Designer Test Family".into();
        assert!(measure(&mut ctx, "Fallback", &style, None).0 > 1.0);
        let empty = measure(&mut ctx, "", &style, None);
        assert_eq!(empty.0, 1.0);
        assert!(empty.1 > 0.0);
        for i in 0..=MAX_LAYOUT_ENTRIES {
            measure(&mut ctx, &i.to_string(), &style, None);
        }
        assert!(ctx.text.entries.len() <= MAX_LAYOUT_ENTRIES);
    }

    #[test]
    fn caret_selection_and_hit_testing_follow_the_layout() {
        let mut ctx = crate::RenderContext::default();
        let style = TextStyle {
            line_height: LineHeight::Pixels(20.0),
            ..Default::default()
        };
        let text = "ab\ncd";
        let start = caret(&mut ctx, text, &style, None, 0, 1.0);
        let after_b = caret(&mut ctx, text, &style, None, 2, 1.0);
        let second_line = caret(&mut ctx, text, &style, None, 3, 1.0);
        assert!(after_b.x > start.x);
        assert!((second_line.y - start.y - 20.0).abs() < 0.5);
        assert!((second_line.x - start.x).abs() < 0.5);
        assert_eq!(index_at(&mut ctx, text, &style, None, -5.0, 25.0), 3);
        assert_eq!(index_at(&mut ctx, text, &style, None, 500.0, 5.0), 2);
        let rects = selection(&mut ctx, text, &style, None, 1..4);
        assert_eq!(rects.len(), 2);
        assert!(selection(&mut ctx, text, &style, None, 2..2).is_empty());
        // An empty text still has a caret one font line tall.
        assert!(caret(&mut ctx, "", &style, None, 0, 1.0).height > 10.0);
        assert_eq!(layout_width(&style, 50.0), None);
    }

    #[test]
    fn explicit_line_height_and_spacing() {
        let mut ctx = crate::RenderContext::default();
        let mut style = TextStyle {
            line_height: LineHeight::Pixels(40.0),
            ..Default::default()
        };
        assert_eq!(measure(&mut ctx, "", &style, None).1, 40.0);
        let first = measure(&mut ctx, "Hello", &style, None);
        style.line_height = LineHeight::Percent(250.0);
        assert_eq!(measure(&mut ctx, "", &style, None).1, 40.0);
        style.letter_spacing = 3.0;
        assert!(measure(&mut ctx, "Hello", &style, None).0 > first.0);
        let names = system_font_families();
        assert!(names.windows(2).all(|pair| pair[0] < pair[1]));
        let symbols = symbol_families(&names);
        assert!(symbols.len() < names.len());
        #[cfg(windows)]
        for (name, picture) in [("Wingdings", true), ("Segoe UI", false), ("Arial", false)] {
            if names.iter().any(|known| known == name) {
                assert_eq!(symbols.contains(name), picture, "{name}");
            }
        }
    }
}
