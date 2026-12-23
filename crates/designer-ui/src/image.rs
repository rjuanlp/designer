//! Drawings that come with the program, and pictures.

use std::{borrow::Cow, rc::Rc, sync::Arc};

use anyhow::Result;
use vello::{
    Scene,
    kurbo::{Affine, BezPath, Cap, Join, Rect, Stroke},
    peniko::{Blob, Color, Fill, ImageAlphaType, ImageData, ImageFormat},
};

use crate::{
    App, Bounds, Element, ElementId, GlobalElementId, Hitbox, InspectorElementId,
    InteractiveElement, Interactivity, IntoElement, LayoutId, Pixels, Rgba, SharedString, Size,
    StyleRefinement, Styled, Window, size,
};

/// Gives the files that come with the program.
pub trait AssetSource: 'static {
    /// The content of a file, if there is one.
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>>;
    /// The files whose path starts like this.
    fn list(&self, path: &str) -> Result<Vec<SharedString>>;
}

struct Piece {
    path: BezPath,
    stroke: Option<Stroke>,
    rule: Fill,
    color: Color,
}

/// A vector drawing: plain fills and lines, which is all that the program
/// has. A gradient counts as its first color.
pub(crate) struct Drawing {
    size: (f64, f64),
    pieces: Vec<Piece>,
}

impl Drawing {
    pub(crate) fn read(svg: &[u8]) -> Result<Self> {
        let tree = usvg::Tree::from_data(svg, &usvg::Options::default())?;
        let mut drawing = Self {
            size: (
                f64::from(tree.size().width()),
                f64::from(tree.size().height()),
            ),
            pieces: Vec::new(),
        };
        drawing.add(tree.root(), 1.0);
        Ok(drawing)
    }

    fn add(&mut self, group: &usvg::Group, opacity: f32) {
        let opacity = opacity * group.opacity().get();
        for node in group.children() {
            match node {
                usvg::Node::Group(group) => self.add(group, opacity),
                usvg::Node::Path(path) if path.is_visible() => self.add_path(path, opacity),
                _ => {}
            }
        }
    }

    fn add_path(&mut self, path: &usvg::Path, opacity: f32) {
        use usvg::tiny_skia_path::PathSegment as Segment;
        let at = |p: usvg::tiny_skia_path::Point| (f64::from(p.x), f64::from(p.y));
        let mut shape = BezPath::new();
        for segment in path.data().segments() {
            match segment {
                Segment::MoveTo(to) => shape.move_to(at(to)),
                Segment::LineTo(to) => shape.line_to(at(to)),
                Segment::QuadTo(a, to) => shape.quad_to(at(a), at(to)),
                Segment::CubicTo(a, b, to) => shape.curve_to(at(a), at(b), at(to)),
                Segment::Close => shape.close_path(),
            }
        }
        let place = path.abs_transform();
        let place = Affine::new(
            [place.sx, place.ky, place.kx, place.sy, place.tx, place.ty].map(f64::from),
        );
        if let Some(fill) = path.fill() {
            self.pieces.push(Piece {
                path: place * shape.clone(),
                stroke: None,
                rule: match fill.rule() {
                    usvg::FillRule::NonZero => Fill::NonZero,
                    usvg::FillRule::EvenOdd => Fill::EvenOdd,
                },
                color: color(fill.paint(), fill.opacity().get() * opacity),
            });
        }
        if let Some(stroke) = path.stroke() {
            let width = f64::from(stroke.width().get()) * place.determinant().abs().sqrt();
            self.pieces.push(Piece {
                path: place * shape,
                stroke: Some(
                    Stroke::new(width)
                        .with_caps(match stroke.linecap() {
                            usvg::LineCap::Butt => Cap::Butt,
                            usvg::LineCap::Round => Cap::Round,
                            usvg::LineCap::Square => Cap::Square,
                        })
                        .with_join(match stroke.linejoin() {
                            usvg::LineJoin::Round => Join::Round,
                            usvg::LineJoin::Bevel => Join::Bevel,
                            _ => Join::Miter,
                        }),
                ),
                rule: Fill::NonZero,
                color: color(stroke.paint(), stroke.opacity().get() * opacity),
            });
        }
    }

    /// Draw it whole in the middle of an area, in its colors or in one.
    fn draw(&self, scene: &mut Scene, area: Rect, tint: Option<Color>, opacity: f32) {
        let (width, height) = self.size;
        let scale = (area.width() / width).min(area.height() / height);
        let place = Affine::translate((
            area.x0 + (area.width() - width * scale) / 2.0,
            area.y0 + (area.height() - height * scale) / 2.0,
        )) * Affine::scale(scale);
        for piece in &self.pieces {
            let color = match tint {
                Some(tint) => tint.multiply_alpha(piece.color.components[3]),
                None => piece.color,
            }
            .multiply_alpha(opacity);
            match &piece.stroke {
                Some(stroke) => scene.stroke(stroke, place, color, None, &piece.path),
                None => scene.fill(piece.rule, place, color, None, &piece.path),
            }
        }
    }
}

fn color(paint: &usvg::Paint, opacity: f32) -> Color {
    let (color, own) = match paint {
        usvg::Paint::Color(color) => (*color, 1.0),
        usvg::Paint::LinearGradient(gradient) => first(gradient.stops()),
        usvg::Paint::RadialGradient(gradient) => first(gradient.stops()),
        usvg::Paint::Pattern(_) => (usvg::Color::black(), 0.0),
    };
    Color::from_rgb8(color.red, color.green, color.blue).multiply_alpha(own * opacity)
}

fn first(stops: &[usvg::Stop]) -> (usvg::Color, f32) {
    let black = (usvg::Color::black(), 0.0);
    stops
        .first()
        .map_or(black, |stop| (stop.color(), stop.opacity().get()))
}

/// Where a picture comes from.
#[derive(Clone, Debug)]
pub enum Resource {
    /// A file that comes with the program.
    Embedded(SharedString),
}

/// What a picture shows.
#[derive(Clone, Debug)]
pub enum ImageSource {
    /// A file.
    Resource(Resource),
}

/// How a picture fits in its element.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ObjectFit {
    /// All of it shows, with its proportions.
    #[default]
    Contain,
}

/// A drawing that comes with the program.
pub struct Svg {
    interactivity: Interactivity,
    path: SharedString,
    /// Whether it is drawn in the color of the text.
    tinted: bool,
}

/// A drawing in its own colors.
pub type Img = Svg;

/// A drawing in the color of the text.
pub fn svg() -> Svg {
    Svg {
        interactivity: Interactivity::default(),
        path: SharedString::new_static(""),
        tinted: true,
    }
}

/// A drawing in its own colors.
pub fn img(source: ImageSource) -> Img {
    let ImageSource::Resource(Resource::Embedded(path)) = source;
    Svg {
        path,
        tinted: false,
        ..svg()
    }
}

impl Svg {
    /// The file of the drawing.
    pub fn path(mut self, path: impl Into<SharedString>) -> Self {
        self.path = path.into();
        self
    }
    /// How it fits.
    pub fn object_fit(self, _fit: ObjectFit) -> Self {
        self
    }
}

impl Styled for Svg {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.interactivity.style
    }
}
impl InteractiveElement for Svg {
    fn interactivity(&mut self) -> &mut Interactivity {
        &mut self.interactivity
    }
}
impl IntoElement for Svg {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Svg {
    type RequestLayoutState = ();
    type PrepaintState = Option<Hitbox>;
    fn id(&self) -> Option<ElementId> {
        self.interactivity.id.clone()
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, ()) {
        let layout = self.interactivity.style.layout.clone();
        (window.add_layout(layout, &[]), ())
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) -> Option<Hitbox> {
        self.interactivity.prepaint(bounds, window)
    }
    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Option<Hitbox>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (path, tinted) = (self.path.clone(), self.tinted);
        self.interactivity
            .paint(id, bounds, hitbox.as_ref(), window, cx, |window, cx| {
                if let Some(drawing) = cx.drawing(&path) {
                    let tint = tinted.then(|| Rgba::from(window.text_style().color).into());
                    window.paint_drawing(bounds, &drawing, tint);
                }
            });
    }
}

impl Window {
    fn paint_drawing(
        &mut self,
        bounds: Bounds<Pixels>,
        drawing: &Rc<Drawing>,
        tint: Option<Color>,
    ) {
        if self.opacity > 0.0 && !bounds.intersect(&self.content_mask()).is_empty() {
            let area = self.device_rect(bounds);
            drawing.draw(&mut self.scene, area, tint, self.opacity);
        }
    }

    /// Draw a picture over all of an area.
    pub fn paint_image(
        &mut self,
        bounds: Bounds<Pixels>,
        _corners: crate::Corners,
        image: Arc<RenderImage>,
        _frame: usize,
        _grayscale: bool,
    ) -> Result<()> {
        if self.opacity <= 0.0 || bounds.intersect(&self.content_mask()).is_empty() {
            return Ok(());
        }
        let (scale, data) = (f64::from(self.scale_factor()), &image.0);
        let place = Affine::translate((
            f64::from(bounds.origin.x.0) * scale,
            f64::from(bounds.origin.y.0) * scale,
        )) * Affine::scale_non_uniform(
            f64::from(bounds.size.width.0) * scale / f64::from(data.width.max(1)),
            f64::from(bounds.size.height.0) * scale / f64::from(data.height.max(1)),
        );
        let brush = vello::peniko::ImageBrush::new(data.clone()).multiply_alpha(self.opacity);
        self.scene.draw_image(&brush, place);
        Ok(())
    }
}

/// A side in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DevicePixels(pub i32);

/// A picture ready to be drawn. Its bytes go blue, green, red, opacity.
pub struct RenderImage(ImageData);

impl RenderImage {
    /// The first frame of a picture.
    pub fn new(frames: impl IntoIterator<Item = ::image::Frame>) -> Self {
        let buffer = (frames.into_iter().next())
            .map(::image::Frame::into_buffer)
            .unwrap_or_default();
        Self(ImageData {
            width: buffer.width(),
            height: buffer.height(),
            data: Blob::new(Arc::new(buffer.into_raw())),
            format: ImageFormat::Bgra8,
            alpha_type: ImageAlphaType::Alpha,
        })
    }
    /// Its size.
    pub fn size(&self, _frame: usize) -> Size<DevicePixels> {
        size(
            DevicePixels(self.0.width as i32),
            DevicePixels(self.0.height as i32),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawings_keep_lines_fills_and_opacity() {
        let drawing = Drawing::read(
            br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 8" fill="none">
            <path d="M1 1h4" stroke="#ff0000" stroke-width="2"/>
            <rect x="2" y="2" width="3" height="3" fill="#00ff00" fill-opacity="0.5"/></svg>"##,
        )
        .expect("a drawing");
        assert_eq!(drawing.size, (16.0, 8.0));
        let [line, area] = &drawing.pieces[..] else {
            panic!("{} pieces", drawing.pieces.len());
        };
        assert_eq!(line.stroke.as_ref().map(|s| s.width), Some(2.0));
        assert!(area.stroke.is_none() && (area.color.components[3] - 0.5).abs() < 0.01);
    }
}
