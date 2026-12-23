//! Writes sheets as a PDF: shapes and letters as they are, and pictures only
//! for what PDF has no way to say, such as blurs.

use std::collections::{BTreeSet, HashMap};

use designer_core::{
    AssetId, Color, Gradient, GradientKind, ImageAsset, ImageFormat, Node, NodeId, NodeKind, Page,
    Placement, Rect,
};
use krilla::{
    Document, SerializeSettings,
    color::rgb,
    destination::XyzDestination,
    geom::{Path, PathBuilder, Point, Size, Transform},
    image::Image,
    metadata::Metadata,
    num::NormalizedF32,
    outline::{Outline, OutlineNode},
    page::PageSettings,
    paint::{
        Fill, FillRule, LineCap, LineJoin, LinearGradient, Paint, RadialGradient, SpreadMethod,
        Stop, Stroke,
    },
    surface::Surface,
    text::Font,
};
use vello::kurbo::{Affine, BezPath, PathEl};

use crate::{
    RenderContext,
    document::{Clip, DrawItem, ShadowPlace, Shape, outline, shape_rule, stroke_outline},
    effects::{common, painted, union},
    export::{Assets, Note, Subject},
    text::GlyphRun,
};

/// Longest side of a sheet, in points: readers take no more.
const MAX_SHEET: f64 = 14_400.0;
/// Pixels for each unit of what goes as a picture.
const PICTURE_SCALE: f64 = 3.0;
/// Longest side of what goes as a picture, in pixels.
const PICTURE_SIDE: u32 = 3_000;

/// A sheet of a PDF.
pub struct Sheet<'a> {
    /// Its name in the list of sheets.
    pub name: &'a str,
    /// What it shows.
    pub subject: &'a Subject,
}

/// Makes the PNG of a subject at a scale.
pub type Draw<'a> = dyn FnMut(&Subject, &Assets, f64) -> Result<Vec<u8>, String> + 'a;

/// The layers of a page as sheets.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheets {
    /// The frames that are straight on the page, as they are read: by rows,
    /// and from left to right.
    pub frames: Vec<NodeId>,
    /// The layers that are in none.
    pub loose: Vec<NodeId>,
}

impl Sheets {
    /// Sort out what is seen of a page.
    pub fn of(page: &Page) -> Self {
        let mut frames: Vec<&Node> = Vec::new();
        let mut loose = Vec::new();
        for node in (page.nodes.iter()).filter(|node| node.visible && node.opacity > 0.0) {
            if matches!(node.kind, NodeKind::Frame { .. }) {
                frames.push(node);
            } else {
                loose.push(node.id);
            }
        }
        let places = frames
            .iter()
            .map(|node| (node.id, Placement::PAGE.child(node).around()))
            .collect();
        Self {
            frames: as_read(places),
            loose,
        }
    }
}

/// Layers by rows, and from left to right in each one.
pub fn as_read(mut places: Vec<(NodeId, Rect)>) -> Vec<NodeId> {
    places.sort_by(|(_, a), (_, b)| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    let mut order = Vec::with_capacity(places.len());
    let mut rest = places.as_slice();
    while let [(_, first), ..] = rest {
        // A row takes what starts above the middle of its shortest one.
        let (top, mut shortest) = (first.y, first.height);
        let mut count = 0;
        for (_, place) in rest {
            if count > 0 && place.y >= top + shortest / 2.0 {
                break;
            }
            shortest = shortest.min(place.height);
            count += 1;
        }
        let mut row = rest[..count].to_vec();
        row.sort_by(|(_, a), (_, b)| a.x.total_cmp(&b.x));
        order.extend(row.into_iter().map(|(id, _)| id));
        rest = &rest[count..];
    }
    order
}

/// Write sheets as a PDF. `before` is told each sheet that begins, and stops
/// the work with `false`.
///
/// # Errors
///
/// When a picture cannot be drawn, or it was stopped.
pub fn write(
    title: &str,
    sheets: &[Sheet<'_>],
    assets: &Assets,
    outlined_text: bool,
    context: &mut RenderContext,
    draw: &mut Draw<'_>,
    before: &dyn Fn(usize) -> bool,
) -> Result<(Vec<u8>, Vec<Note>), String> {
    let mut file = Document::new_with(SerializeSettings::default());
    file.set_metadata(
        Metadata::new()
            .title(title.to_owned())
            .creator("Designer".into()),
    );
    let mut writer = Writer {
        assets,
        outlined_text,
        context,
        draw,
        shift: (0.0, 0.0),
        images: HashMap::new(),
        fonts: HashMap::new(),
        notes: BTreeSet::new(),
    };
    let mut names = Outline::new();
    for (index, sheet) in sheets.iter().enumerate() {
        if !before(index) {
            return Err("it was stopped".into());
        }
        let area = sheet.subject.area;
        let scale = (MAX_SHEET / area.width.max(area.height)).min(1.0);
        let settings =
            PageSettings::from_wh((area.width * scale) as f32, (area.height * scale) as f32)
                .ok_or("a sheet has no size")?;
        let mut page = file.start_page_with(settings);
        let mut surface = page.surface();
        surface.push_transform(&Transform::from_scale(scale as f32, scale as f32));
        writer.sheet(sheet.subject, &mut surface)?;
        surface.pop();
        surface.finish();
        page.finish();
        let place = XyzDestination::new(index, Point::from_xy(0.0, 0.0));
        names.push_child(OutlineNode::new(sheet.name.to_owned(), place));
    }
    file.set_outline(names);
    let notes = writer.notes.into_iter().collect();
    let bytes = file
        .finish()
        .map_err(|error| format!("write the PDF: {error:?}"))?;
    Ok((bytes, notes))
}

struct Writer<'a, 'b> {
    assets: &'a Assets,
    outlined_text: bool,
    context: &'a mut RenderContext,
    draw: &'a mut Draw<'b>,
    /// Coordinates start at the corner of the sheet.
    shift: (f64, f64),
    /// Pictures that were already read; `None` when they could not be.
    images: HashMap<AssetId, Option<Image>>,
    fonts: HashMap<FontKey, Option<Font>>,
    notes: BTreeSet<Note>,
}

/// A font file, one of the fonts in it, and how its shape is changed.
type FontKey = (u64, u32, Vec<([u8; 4], u32)>);

impl Writer<'_, '_> {
    fn sheet(&mut self, subject: &Subject, surface: &mut Surface<'_>) -> Result<(), String> {
        let area = subject.area;
        self.shift = (-area.x, -area.y);
        if let Some(background) = subject.background.filter(|color| color.a > 0) {
            let shape = Shape::Rectangle { corner_radius: 0.0 };
            self.fill(surface, &shape, area, paint(background));
        }
        let mut open: Vec<Clip> = Vec::new();
        for item in &subject.items {
            if painted(item).is_none_or(|place| common(place, area).is_none()) {
                continue;
            }
            let shared = open
                .iter()
                .zip(&item.clips)
                .take_while(|(a, b)| a == b)
                .count();
            for _ in open.drain(shared..) {
                surface.pop();
            }
            for clip in &item.clips[shared..] {
                self.clip(surface, &clip.outline(), FillRule::NonZero);
                open.push(*clip);
            }
            let soft = match &item.shape {
                Shape::BoxShadow { deviation, .. } => *deviation > 0.0,
                shape => matches!(shape, Shape::Effect { .. }),
            };
            // A picture of the item already has it turned.
            if soft || item.turn.is_none() {
                self.item(item, subject, surface)?;
                continue;
            }
            let turn = item.turn.translated(self.shift.0, self.shift.1);
            let [a, b, c, d, e, f] = turn.matrix().map(|value| value as f32);
            surface.push_transform(&Transform::from_row(a, b, c, d, e, f));
            self.item(item, subject, surface)?;
            surface.pop();
        }
        for _ in open {
            surface.pop();
        }
        Ok(())
    }

    // Small pieces.

    fn path(&self, path: &BezPath) -> Option<Path> {
        let place = |point: vello::kurbo::Point| {
            (
                (point.x + self.shift.0) as f32,
                (point.y + self.shift.1) as f32,
            )
        };
        let mut result = PathBuilder::new();
        for element in path.elements() {
            match *element {
                PathEl::MoveTo(to) => {
                    let (x, y) = place(to);
                    result.move_to(x, y);
                }
                PathEl::LineTo(to) => {
                    let (x, y) = place(to);
                    result.line_to(x, y);
                }
                PathEl::QuadTo(a, to) => {
                    let ((ax, ay), (x, y)) = (place(a), place(to));
                    result.quad_to(ax, ay, x, y);
                }
                PathEl::CurveTo(a, b, to) => {
                    let ((ax, ay), (bx, by), (x, y)) = (place(a), place(b), place(to));
                    result.cubic_to(ax, ay, bx, by, x, y);
                }
                PathEl::ClosePath => result.close(),
            }
        }
        result.finish()
    }

    /// Limit what follows; it is always open, so that it can be closed.
    fn clip(&self, surface: &mut Surface<'_>, path: &BezPath, rule: FillRule) {
        // What has no area lets nothing through.
        let nothing = || {
            self.path(&vello::kurbo::Shape::to_path(
                &vello::kurbo::Rect::ZERO,
                0.1,
            ))
        };
        match self.path(path).or_else(nothing) {
            Some(path) => surface.push_clip_path(&path, &rule),
            None => surface.push_transform(&Transform::from_scale(0.0, 0.0)),
        }
    }

    fn fill(&self, surface: &mut Surface<'_>, shape: &Shape, bounds: Rect, mut fill: Fill) {
        fill.rule = rule(shape);
        if let Some(path) = self.path(&outline(shape, bounds)) {
            surface.set_stroke(None);
            surface.set_fill(Some(fill));
            surface.draw_path(&path);
        }
    }

    /// Place a picture so that it fills some bounds.
    fn image(&self, surface: &mut Surface<'_>, image: Image, bounds: Rect) {
        if let Some(size) = Size::from_wh(bounds.width as f32, bounds.height as f32) {
            surface.push_transform(&Transform::from_translate(
                (bounds.x + self.shift.0) as f32,
                (bounds.y + self.shift.1) as f32,
            ));
            surface.draw_image(image, size);
            surface.pop();
        }
    }

    // What is painted.

    fn item(
        &mut self,
        item: &DrawItem,
        subject: &Subject,
        surface: &mut Surface<'_>,
    ) -> Result<(), String> {
        if let Some(width) = item.stroke_width {
            self.stroke(item, width, surface);
            return Ok(());
        }
        match &item.shape {
            Shape::BoxShadow { deviation, .. } if *deviation <= 0.0 => {
                self.hard_shadow(item, surface);
            }
            Shape::BoxShadow { .. } | Shape::Effect { .. } => {
                return self.picture(item, subject, surface);
            }
            Shape::Image {
                asset, scale_mode, ..
            } => {
                let Some(found) = self.assets.get(asset) else {
                    return Ok(());
                };
                let image = (self.images.entry(asset.clone()))
                    .or_insert_with(|| read(found))
                    .clone();
                let Some(image) = image else {
                    return Ok(());
                };
                let place =
                    crate::images::placement(item.bounds, found.width, found.height, *scale_mode);
                self.clip(
                    surface,
                    &outline(&item.shape, item.bounds),
                    FillRule::NonZero,
                );
                surface.push_opacity(part(item.fill.a));
                self.image(surface, image, place);
                surface.pop();
                surface.pop();
            }
            Shape::Text { content, style } => {
                let runs = crate::text::glyph_runs(self.context, content, style, item.bounds.width);
                self.text(item, content, &runs, surface);
            }
            shape => match self.fill_of(item) {
                Some(fill) => self.fill(surface, shape, item.bounds, fill),
                None => self.through(item, &outline(shape, item.bounds), rule(shape), surface),
            },
        }
        Ok(())
    }

    /// How an item is filled; `None` when only a picture can say it.
    fn fill_of(&self, item: &DrawItem) -> Option<Fill> {
        match &item.gradient {
            None => Some(paint(item.fill)),
            Some(gradient) => Some(Fill {
                paint: self.gradient(gradient, item.bounds)?,
                ..Fill::default()
            }),
        }
    }

    /// The picture of a gradient seen through a shape.
    fn through(
        &mut self,
        item: &DrawItem,
        shape: &BezPath,
        rule: FillRule,
        surface: &mut Surface<'_>,
    ) {
        let Some(gradient) = &item.gradient else {
            return;
        };
        let file = crate::svg::gradient_png(gradient, item.bounds);
        if let Ok(image) = Image::from_png(file.into(), true) {
            self.clip(surface, shape, rule);
            self.image(surface, image, item.bounds);
            surface.pop();
        }
    }

    fn gradient(&self, gradient: &Gradient, bounds: Rect) -> Option<Paint> {
        let (x, y) = (
            bounds.x + bounds.width / 2.0 + self.shift.0,
            bounds.y + bounds.height / 2.0 + self.shift.1,
        );
        let stops = (gradient.stops.iter())
            .map(|stop| Stop {
                offset: NormalizedF32::new((stop.position as f32).clamp(0.0, 1.0))
                    .unwrap_or(NormalizedF32::ONE),
                color: color(stop.color).into(),
                opacity: part(stop.color.a),
            })
            .collect();
        match gradient.kind {
            GradientKind::Linear => {
                let (sin, cos) = gradient.angle.to_radians().sin_cos();
                let half = (bounds.width / 2.0 * cos).abs() + (bounds.height / 2.0 * sin).abs();
                let line = LinearGradient {
                    x1: (x - cos * half) as f32,
                    y1: (y - sin * half) as f32,
                    x2: (x + cos * half) as f32,
                    y2: (y + sin * half) as f32,
                    transform: Transform::identity(),
                    spread_method: SpreadMethod::Pad,
                    stops,
                    anti_alias: true,
                };
                Some(line.into())
            }
            GradientKind::Radial => {
                let place = Affine::translate((x, y))
                    * Affine::scale_non_uniform(bounds.width / 2.0, bounds.height / 2.0);
                let [a, b, c, d, e, f] = place.as_coeffs().map(|value| value as f32);
                let circle = RadialGradient {
                    fx: 0.0,
                    fy: 0.0,
                    fr: 0.0,
                    cx: 0.0,
                    cy: 0.0,
                    cr: 1.0,
                    transform: Transform::from_row(a, b, c, d, e, f),
                    spread_method: SpreadMethod::Pad,
                    stops,
                    anti_alias: true,
                };
                Some(circle.into())
            }
            GradientKind::Angular | GradientKind::Free => None,
        }
    }

    fn stroke(&self, item: &DrawItem, width: f64, surface: &mut Surface<'_>) {
        let lines = stroke_outline(&item.shape, item.bounds, item.stroke_sides);
        let line_cap = match &item.shape {
            Shape::Path(path) if path.contours().any(|(.., closed)| !closed) => LineCap::Round,
            Shape::Rectangle { corner_radius } if *corner_radius == 0.0 => LineCap::Square,
            _ => LineCap::Butt,
        };
        let Some(path) = self.path(&lines) else {
            return;
        };
        surface.set_fill(None);
        surface.set_stroke(Some(Stroke {
            paint: color(item.fill).into(),
            width: width as f32,
            line_cap,
            line_join: LineJoin::Round,
            opacity: part(item.fill.a),
            ..Stroke::default()
        }));
        surface.draw_path(&path);
    }

    fn text(
        &mut self,
        item: &DrawItem,
        content: &str,
        runs: &[GlyphRun],
        surface: &mut Surface<'_>,
    ) {
        let Some(fill) = self.fill_of(item) else {
            // Letters as a window, which cannot be selected.
            if let Shape::Text { content, style } = &item.shape
                && let Some(path) = crate::text::outlines(self.context, content, style, item.bounds)
            {
                self.through(item, &path, FillRule::NonZero, surface);
            }
            return;
        };
        surface.set_stroke(None);
        surface.set_fill(Some(fill));
        for run in runs {
            let key = (run.file.id(), run.index, run.key());
            let font = (self.fonts.entry(key)).or_insert_with(|| run.font());
            let Some(font) = font.clone() else {
                continue;
            };
            let start = Point::from_xy(
                (item.bounds.x + self.shift.0) as f32 + run.x,
                (item.bounds.y + self.shift.1) as f32 + run.y,
            );
            surface.draw_glyphs(
                start,
                &run.glyphs,
                font,
                content,
                run.size,
                self.outlined_text,
            );
        }
    }

    /// The shadow of a box that is not blurred.
    fn hard_shadow(&self, item: &DrawItem, surface: &mut Surface<'_>) {
        let Shape::BoxShadow {
            corner_radius,
            caster,
            caster_radius,
            place,
            ..
        } = &item.shape
        else {
            return;
        };
        let shadow = Shape::Rectangle {
            corner_radius: *corner_radius,
        };
        let caster_shape = Shape::Rectangle {
            corner_radius: *caster_radius,
        };
        let around = crate::effects::union(item.bounds, *caster);
        let around = Rect::new(
            around.x - 1.0,
            around.y - 1.0,
            around.width + 2.0,
            around.height + 2.0,
        );
        let hole = |shape: &Shape, bounds: Rect| {
            let mut path = outline(&Shape::Rectangle { corner_radius: 0.0 }, around);
            if bounds.width > 0.0 && bounds.height > 0.0 {
                path.extend(outline(shape, bounds));
            }
            path
        };
        let fill = paint(item.fill);
        match place {
            ShadowPlace::Behind => self.fill(surface, &shadow, item.bounds, fill),
            ShadowPlace::Around => {
                self.clip(surface, &hole(&caster_shape, *caster), FillRule::EvenOdd);
                self.fill(surface, &shadow, item.bounds, fill);
                surface.pop();
            }
            ShadowPlace::Inside => {
                self.clip(surface, &outline(&caster_shape, *caster), FillRule::NonZero);
                if let Some(path) = self.path(&hole(&shadow, item.bounds)) {
                    surface.set_stroke(None);
                    surface.set_fill(Some(Fill {
                        rule: FillRule::EvenOdd,
                        ..fill
                    }));
                    surface.draw_path(&path);
                }
                surface.pop();
            }
        }
    }

    /// An item as a picture of it alone.
    fn picture(
        &mut self,
        item: &DrawItem,
        subject: &Subject,
        surface: &mut Surface<'_>,
    ) -> Result<(), String> {
        let Some(place) = painted(item).and_then(|place| common(place, subject.area)) else {
            return Ok(());
        };
        let alone = subject.only(item.clone(), place);
        let scale = alone.scale_within(PICTURE_SCALE, PICTURE_SIDE);
        let file = (self.draw)(&alone, self.assets, scale)?;
        let image = Image::from_png(file.into(), true)?;
        self.notes.insert(Note::SoftPictures);
        // The last pixel may be out of what was asked.
        let size = alone.pixels(scale);
        let place = Rect::new(
            place.x,
            place.y,
            f64::from(size.0) / scale,
            f64::from(size.1) / scale,
        );
        self.image(surface, image, place);
        Ok(())
    }
}

/// The union of what several layers take.
pub(crate) fn around(places: impl Iterator<Item = Rect>) -> Option<Rect> {
    places.reduce(union)
}

fn read(asset: &ImageAsset) -> Option<Image> {
    let data = || asset.data.to_vec().into();
    let image = match asset.format {
        ImageFormat::Png => Image::from_png(data(), true),
        ImageFormat::Jpeg => Image::from_jpeg(data(), true),
    };
    image.ok().or_else(|| {
        // Some kinds are only read by the program.
        let pixels = crate::images::pixels(asset)?.into_rgba8();
        let (width, height) = pixels.dimensions();
        Some(Image::from_rgba8(pixels.into_raw(), width, height))
    })
}

fn rule(shape: &Shape) -> FillRule {
    match shape_rule(shape) {
        vello::peniko::Fill::EvenOdd => FillRule::EvenOdd,
        vello::peniko::Fill::NonZero => FillRule::NonZero,
    }
}

fn color(color: Color) -> rgb::Color {
    rgb::Color::new(color.r, color.g, color.b)
}

fn part(alpha: u8) -> NormalizedF32 {
    NormalizedF32::new(f32::from(alpha) / 255.0).unwrap_or(NormalizedF32::ONE)
}

fn paint(plain: Color) -> Fill {
    Fill {
        paint: color(plain).into(),
        opacity: part(plain.a),
        rule: FillRule::NonZero,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_read_by_rows() {
        let place = |id: u64, x: f64, y: f64, width: f64, height: f64| {
            (NodeId(id), Rect::new(x, y, width, height))
        };
        let read = |places: &[(NodeId, Rect)]| -> Vec<u64> {
            (as_read(places.to_vec()).iter()).map(|id| id.0).collect()
        };
        // Two rows, not quite lined up and in no order.
        let rows = [
            place(4, 0.0, 700.0, 800.0, 560.0),
            place(3, 1200.0, 0.0, 300.0, 560.0),
            place(1, 0.0, 12.0, 800.0, 560.0),
            place(5, 900.0, 690.0, 270.0, 560.0),
            place(2, 860.0, -8.0, 270.0, 560.0),
        ];
        assert_eq!(read(&rows), [1, 2, 3, 4, 5]);
        // A tall one does not swallow the rows beside it.
        let tall = [
            place(1, 0.0, 0.0, 400.0, 4000.0),
            place(2, 500.0, 0.0, 400.0, 500.0),
            place(3, 500.0, 600.0, 400.0, 500.0),
            place(4, 1000.0, 600.0, 400.0, 500.0),
        ];
        assert_eq!(read(&tall), [1, 2, 3, 4]);
        assert!(read(&[]).is_empty());
    }
}
