//! Shared document-space layout and measurement. Font discovery is lazy.
use designer_core::{LineHeight, TextAlign, TextStyle};
use parley::{FontContext, Layout, LayoutContext, StyleProperty};

/// Clear the layout cache before inserting entry 257. Font/shaping resources are reused.
pub const MAX_LAYOUT_ENTRIES: usize = 256;

#[derive(Default)]
pub(crate) struct TextContext {
    resources: Option<(FontContext, LayoutContext<()>)>,
    entries: Vec<(String, TextStyle, Option<f64>, Layout<()>)>,
}

impl TextContext {
    pub(crate) fn layout(
        &mut self,
        content: &str,
        style: &TextStyle,
        width: Option<f64>,
    ) -> &Layout<()> {
        if let Some(index) = self
            .entries
            .iter()
            .position(|(c, s, w, _)| c == content && s == style && *w == width)
        {
            return &self.entries[index].3;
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
        if self.entries.len() >= MAX_LAYOUT_ENTRIES {
            self.entries.clear();
        }
        self.entries
            .push((content.into(), style.clone(), width, layout));
        &self.entries.last().unwrap().3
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

/// System font family names for the picker, sorted and deduplicated.
pub fn system_font_families() -> Vec<String> {
    let mut fonts = FontContext::new();
    let mut names: Vec<_> = fonts.collection.family_names().map(str::to_owned).collect();
    names.sort();
    names.dedup();
    names
}

pub(crate) fn draw(
    scene: &mut vello::Scene,
    ctx: &mut crate::RenderContext,
    content: &str,
    style: &TextStyle,
    bounds: designer_core::Rect,
    transform: vello::kurbo::Affine,
    color: vello::peniko::Color,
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
                    .brush(color)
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

#[cfg(test)]
mod tests {
    use super::*;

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
    }
}
