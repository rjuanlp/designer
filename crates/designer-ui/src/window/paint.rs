//! Everything that a window can draw.

use super::*;

/// A texture under what is drawn over it.
pub(crate) struct Layer {
    /// All of it, in physical pixels.
    pub place: Rect,
    /// The part that shows.
    pub visible: Rect,
    pub view: wgpu::TextureView,
}

/// The line of a border.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BorderStyle {
    /// Without gaps.
    #[default]
    Solid,
    /// In dashes.
    Dashed,
}

/// Radii of a curve inside another, at a distance.
pub(super) fn less(radii: RoundedRectRadii, by: f64) -> RoundedRectRadii {
    let radius = |radius: f64| (radius - by).max(0.0);
    RoundedRectRadii::new(
        radius(radii.top_left),
        radius(radii.top_right),
        radius(radii.bottom_right),
        radius(radii.bottom_left),
    )
}

/// A value for each side.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edges<T = Pixels> {
    /// Top.
    pub top: T,
    /// Right.
    pub right: T,
    /// Bottom.
    pub bottom: T,
    /// Left.
    pub left: T,
}

impl From<Pixels> for Edges {
    fn from(side: Pixels) -> Self {
        Self {
            top: side,
            right: side,
            bottom: side,
            left: side,
        }
    }
}

/// A box to draw.
#[derive(Clone, Debug)]
pub struct PaintQuad {
    bounds: Bounds<Pixels>,
    corners: Corners,
    background: Background,
    edges: Edges,
    border: Hsla,
    style: BorderStyle,
}

impl PaintQuad {
    /// The same box with round corners.
    pub fn corner_radii(self, corners: impl Into<Corners>) -> Self {
        Self {
            corners: corners.into(),
            ..self
        }
    }
}

/// A box with a border.
pub fn quad(
    bounds: Bounds<Pixels>,
    corners: impl Into<Corners>,
    background: impl Into<Background>,
    edges: impl Into<Edges>,
    border: impl Into<Hsla>,
    style: BorderStyle,
) -> PaintQuad {
    PaintQuad {
        bounds,
        corners: corners.into(),
        background: background.into(),
        edges: edges.into(),
        border: border.into(),
        style,
    }
}

/// A box without a border.
pub fn fill(bounds: Bounds<Pixels>, background: impl Into<Background>) -> PaintQuad {
    quad(
        bounds,
        px(0.0),
        background,
        Edges::default(),
        Hsla::default(),
        BorderStyle::Solid,
    )
}

impl Window {
    /// The part of the window that can be seen here.
    pub fn content_mask(&self) -> Bounds<Pixels> {
        self.mask
    }
    pub(crate) fn with_mask<R>(
        &mut self,
        mask: Option<Bounds<Pixels>>,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let outer = self.mask;
        if let Some(mask) = mask {
            self.mask = mask.intersect(&outer);
        }
        let result = f(self);
        self.mask = outer;
        result
    }
    /// Draw nothing outside an area.
    pub fn with_content_mask<R>(
        &mut self,
        mask: Option<ContentMask>,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        match mask {
            Some(mask) => self.with_clip(mask.bounds, Corners::default(), f),
            None => f(self),
        }
    }
    pub(crate) fn with_clip<R>(
        &mut self,
        bounds: Bounds<Pixels>,
        corners: Corners,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        // Without anything to cut there is no need for a layer.
        if corners == Corners::default() && bounds.intersect(&self.mask) == self.mask {
            return f(self);
        }
        let shape = self.rounded(bounds, &corners);
        self.open_clip(&shape);
        self.clips.push(shape);
        let result = self.with_mask(Some(bounds), f);
        self.clips.pop();
        self.scene.pop_layer();
        result
    }
    pub(super) fn open_clip(&mut self, shape: &RoundedRect) {
        let (rule, place) = (Fill::NonZero, Affine::IDENTITY);
        if shape.radii() == RoundedRectRadii::default() {
            self.scene.push_clip_layer(rule, place, &shape.rect());
        } else {
            self.scene.push_clip_layer(rule, place, shape);
        }
    }
    pub(super) fn rounded(&self, bounds: Bounds<Pixels>, corners: &Corners) -> RoundedRect {
        let rect = self.device_rect(bounds);
        let most = rect.width().min(rect.height()) / 2.0;
        RoundedRect::from_rect(rect, corners.radii(self.scale, most))
    }
    /// Everything drawn inside goes through a matrix, by columns, in logical
    /// pixels. The clips around it stay as they are. Nothing in it can be
    /// pressed, and textures cannot be shown there.
    pub fn with_matrix<R>(&mut self, matrix: [f64; 6], f: impl FnOnce(&mut Self) -> R) -> R {
        let scale = f64::from(self.scale);
        let [a, b, c, d, x, y] = matrix;
        let place = Affine::new([a, b, c, d, x * scale, y * scale]);
        // What is out of the window here can be in it once it is placed.
        let far = px(1e6);
        let all = Bounds::new(point(-far, -far), size(far * 2.0, far * 2.0));
        let outer = std::mem::take(&mut self.scene);
        let mask = std::mem::replace(&mut self.mask, all);
        let clips = std::mem::take(&mut self.clips);
        let result = f(self);
        let inside = std::mem::replace(&mut self.scene, outer);
        self.scene.append(&inside, Some(place));
        (self.mask, self.clips) = (mask, clips);
        result
    }
    /// Everything drawn inside takes part of its opacity from here.
    pub(crate) fn with_opacity<R>(&mut self, opacity: f32, f: impl FnOnce(&mut Self) -> R) -> R {
        let outer = self.opacity;
        self.opacity *= opacity.clamp(0.0, 1.0);
        let result = f(self);
        self.opacity = outer;
        result
    }

    /// A box in whole physical pixels, so that its sides are sharp.
    pub(crate) fn device_rect(&self, bounds: Bounds<Pixels>) -> Rect {
        let at = |value: Pixels| f64::from((value.0 * self.scale).round());
        Rect::new(
            at(bounds.left()),
            at(bounds.top()),
            at(bounds.right()),
            at(bounds.bottom()),
        )
    }

    /// Draw a box.
    pub fn paint_quad(&mut self, quad: PaintQuad) {
        if quad.bounds.intersect(&self.mask).is_empty() || self.opacity <= 0.0 {
            return;
        }
        let shape = self.rounded(quad.bounds, &quad.corners);
        let (rect, radii) = (shape.rect(), shape.radii());
        let place = Affine::IDENTITY;
        if let Some(brush) = quad.background.brush(rect, self.opacity) {
            if radii == RoundedRectRadii::default() {
                self.scene.fill(Fill::NonZero, place, &brush, None, &rect);
            } else {
                self.scene.fill(Fill::NonZero, place, &brush, None, &shape);
            }
        }
        // At least one physical pixel, and always a whole number.
        let side = |side: Pixels| match side.0 {
            0.0 => 0.0,
            side => f64::from((side * self.scale).round().max(1.0)),
        };
        let edges = &quad.edges;
        let inner = Rect::new(
            rect.x0 + side(edges.left),
            rect.y0 + side(edges.top),
            rect.x1 - side(edges.right),
            rect.y1 - side(edges.bottom),
        );
        if quad.border.a <= 0.0 || inner == rect {
            return;
        }
        let color = faded(quad.border, self.opacity);
        let thick = side(edges.left).max(side(edges.top));
        if quad.style == BorderStyle::Dashed {
            let line = rect.inset(-thick / 2.0);
            let line = RoundedRect::from_rect(line, less(radii, thick / 2.0));
            let stroke = Stroke::new(thick).with_dashes(0.0, [thick * 2.0, thick * 2.0]);
            self.scene.stroke(&stroke, place, color, None, &line);
            return;
        }
        let mut ring: BezPath = shape.to_path(0.01);
        if inner.width() > 0.0 && inner.height() > 0.0 {
            ring.extend(RoundedRect::from_rect(inner, less(radii, thick)).path_elements(0.01));
        }
        self.scene.fill(Fill::EvenOdd, place, color, None, &ring);
    }

    /// Draw a path.
    pub fn paint_path(&mut self, path: Path, paint: impl Into<Background>) {
        if self.opacity > 0.0 {
            let (scale, opacity) = (self.scale, self.opacity);
            crate::paint::draw(&mut self.scene, &path, &paint.into(), scale, opacity);
        }
    }

    /// Draw the shadows of a box, the first one on top.
    pub fn paint_shadows(
        &mut self,
        bounds: Bounds<Pixels>,
        corners: Corners,
        shadows: &[BoxShadow],
    ) {
        if self.opacity > 0.0 {
            for shadow in shadows.iter().rev().filter(|shadow| shadow.color.a > 0.0) {
                self.paint_shadow(bounds, corners.top_left, shadow);
            }
        }
    }

    pub(super) fn paint_shadow(
        &mut self,
        bounds: Bounds<Pixels>,
        radius: Pixels,
        shadow: &BoxShadow,
    ) {
        let scale = f64::from(self.scale);
        let spread = f64::from(shadow.spread_radius.0) * scale;
        let rect = self.device_rect(bounds).inflate(spread, spread)
            + vello::kurbo::Vec2::new(
                f64::from(shadow.offset.x.0) * scale,
                f64::from(shadow.offset.y.0) * scale,
            );
        self.scene.draw_blurred_rounded_rect(
            Affine::IDENTITY,
            rect,
            faded(shadow.color, self.opacity),
            f64::from(radius.0) * scale + spread,
            f64::from(shadow.blur_radius.0) * scale / 2.0,
        );
    }

    /// Draw a scene made in physical pixels inside a box. It becomes part of
    /// the window, without a texture of its own in between.
    pub fn paint_scene(&mut self, bounds: Bounds<Pixels>, scene: &Scene) {
        let rect = self.device_rect(bounds);
        self.with_clip(bounds, Corners::default(), |window| {
            window
                .scene
                .append(scene, Some(Affine::translate(rect.origin().to_vec2())));
        });
    }

    /// Show a texture as large as an area, in physical pixels. Unlike a
    /// scene it is not drawn again with each frame. It covers what was drawn
    /// before in its place, as it has no transparency.
    pub fn paint_texture(&mut self, bounds: Bounds<Pixels>, view: wgpu::TextureView) {
        let visible = self.device_rect(bounds.intersect(&self.mask));
        if visible.is_zero_area() {
            return;
        }
        // The texture goes under the scene, which needs a hole. A clip keeps
        // what is inside apart until it ends, so the hole has to be out of
        // them all.
        let clips = std::mem::take(&mut self.clips);
        for _ in &clips {
            self.scene.pop_layer();
        }
        // `Compose::Clear` would clear the tiles of the renderer that the area
        // only touches.
        let hole = BlendMode::new(Mix::Normal, Compose::DestOut);
        let (rule, place) = (Fill::NonZero, Affine::IDENTITY);
        self.scene.push_layer(rule, hole, 1.0, place, &visible);
        self.scene.fill(rule, place, Color::BLACK, None, &visible);
        self.scene.pop_layer();
        for clip in &clips {
            self.open_clip(clip);
        }
        self.clips = clips;
        self.layers.push(Layer {
            place: self.device_rect(bounds),
            visible,
            view,
        });
    }
}
