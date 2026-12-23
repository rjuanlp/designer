//! Shadows and blurs.
//!
//! The shadow of a box is something Vello draws on its own. Every other one
//! becomes a small picture: the items it comes from are drawn apart, blurred
//! by a compute shader and kept until they change, so a page at rest costs
//! no more than before. A picture does not depend on where its layer is, and
//! moving the layer does not make it again. The stronger the blur, the fewer
//! pixels it needs.
use std::sync::Arc;

use designer_core::{
    Color, Effect, EffectKind, Node, NodeKind, Placement, Rect, Turn, effects::grown,
};
use vello::{AaConfig, RenderParams, Renderer, peniko, wgpu};

use crate::document::{
    Clip, DrawItem, ShadowPlace, Shape, ViewTransform, collect, items_scene, paint_with_opacity,
    shape_of,
};
use crate::images::ImageCache;

/// Deviation, in pixels, that blurred pictures are drawn for.
const DEVIATION: f64 = 6.0;
/// Deviation, in pixels, of a finished picture. It is stretched to the screen
/// with straight lines between pixels, and with fewer the pixels would show.
const FINISHED_DEVIATION: f64 = 24.0;
/// Longest side of a picture, in pixels.
const MAX_SIDE: f64 = 2048.0;
/// Most see-through layers that blur each other, one over another.
const MAX_DEPTH: usize = 3;
/// Pixels of the pictures kept although they are not in view.
const MAX_IDLE_PIXELS: u64 = 8 * 1024 * 1024;
/// Pictures kept although they are not in view.
const MAX_IDLE: usize = 64;

/// What is done with the blurred items.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Finish {
    /// Shown as they are.
    Plain,
    /// Their silhouette in a color, moved. It may leave out what the items
    /// themselves cover.
    Shadow {
        color: Color,
        offset: (f64, f64),
        around: bool,
    },
    /// The opposite of the moved silhouette, only over the items unless
    /// something else limits it to them.
    Inside {
        color: Color,
        offset: (f64, f64),
        masked: bool,
    },
}

/// A picture made by blurring items. Its coordinates start at the corner of
/// the layer it belongs to.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub(crate) items: Vec<DrawItem>,
    /// Color behind the items.
    pub(crate) base: Option<Color>,
    pub(crate) deviation: f64,
    pub(crate) finish: Finish,
    /// What has to be drawn to blur it.
    pub(crate) source: Rect,
    /// What the picture shows.
    pub(crate) area: Rect,
    /// How many pictures of what is behind are inside one another.
    depth: usize,
}

impl Picture {
    /// Whether it needs the edges of the items as they are.
    fn is_sharp(&self) -> bool {
        matches!(
            self.finish,
            Finish::Inside { masked: true, .. } | Finish::Shadow { around: true, .. }
        )
    }

    /// Pixels per unit of the blurred items and of the picture, for a view
    /// with this many.
    fn scales(&self, view: f64) -> (f64, f64) {
        // Zooming a little does not make it again.
        let view = view.clamp(1.0 / 64.0, 64.0).log2().ceil().exp2();
        let longest = |area: Rect| area.width.max(area.height).max(1.0);
        let sharp = view.min(MAX_SIDE / longest(self.area));
        let up_to = |deviation: f64| deviation / self.deviation.max(1e-6);
        let blurred = view
            .min(MAX_SIDE / longest(self.source))
            .min(up_to(DEVIATION));
        let finished = if self.is_sharp() {
            sharp
        } else {
            sharp.min(up_to(FINISHED_DEVIATION))
        };
        (blurred, finished)
    }
}

/// The part of the page an item paints.
pub(crate) fn painted(item: &DrawItem) -> Option<Rect> {
    let extra = match &item.shape {
        // Letters may stick out of their box.
        Shape::Text { style, .. } => style.size / 2.0,
        Shape::BoxShadow {
            place: ShadowPlace::Inside,
            caster,
            ..
        } => return clipped(item.turn.around(*caster), &item.clips),
        Shape::BoxShadow { deviation, .. } => deviation * 3.0,
        _ => item.stroke_width.unwrap_or(0.0) / 2.0,
    };
    clipped(item.turn.around(grown(item.bounds, extra)), &item.clips)
}

pub(crate) fn clipped(area: Rect, clips: &[Clip]) -> Option<Rect> {
    clips
        .iter()
        .try_fold(area, |area, clip| common(area, clip.around()))
}

pub(crate) fn common(a: Rect, b: Rect) -> Option<Rect> {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    let right = (a.x + a.width).min(b.x + b.width);
    let bottom = (a.y + a.height).min(b.y + b.height);
    (right > x && bottom > y).then(|| Rect::new(x, y, right - x, bottom - y))
}

pub(crate) fn union(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    Rect::new(
        x,
        y,
        (a.x + a.width).max(b.x + b.width) - x,
        (a.y + a.height).max(b.y + b.height) - y,
    )
}

fn depth(items: &[DrawItem]) -> usize {
    items
        .iter()
        .filter_map(|item| match &item.shape {
            Shape::Effect { picture, .. } => Some(picture.depth),
            _ => None,
        })
        .max()
        .unwrap_or(0)
}

/// The shadows and blurs of a node, ready to be added to a display list.
pub(crate) struct Effects<'a> {
    node: &'a Node,
    bounds: Rect,
    turn: Turn,
    opacity: f64,
    /// The corner radius and opacity of a node that is a painted box.
    solid: Option<(f64, f64)>,
}

impl<'a> Effects<'a> {
    pub(crate) fn new(node: &'a Node, bounds: Rect, turn: Turn, opacity: f64) -> Self {
        let radius = match node.kind {
            NodeKind::Frame { corner_radius, .. } | NodeKind::Rectangle { corner_radius } => {
                Some(corner_radius.min(bounds.width.min(bounds.height) / 2.0))
            }
            NodeKind::Ellipse if (bounds.width - bounds.height).abs() < 0.01 => {
                Some(bounds.width / 2.0)
            }
            _ => None,
        };
        let paint = || {
            let (color, gradient) = paint_with_opacity(node, 1.0)?;
            let alpha = match gradient {
                // The faintest part tells whether something shows through.
                Some(gradient) => gradient.stops.iter().map(|stop| stop.color.a).min()?.max(1),
                None => color.a,
            };
            Some(f64::from(alpha) / 255.0)
        };
        Self {
            node,
            bounds,
            turn,
            opacity,
            solid: radius.and_then(|radius| Some((radius, paint()?))),
        }
    }

    fn shown(&self, kind: EffectKind) -> impl Iterator<Item = &'a Effect> {
        self.node
            .effects
            .iter()
            .filter(move |effect| effect.kind == kind && effect.shows())
    }

    fn item(&self, clips: &[Clip], bounds: Rect, shape: Shape, fill: Color) -> DrawItem {
        DrawItem {
            clips: clips.to_vec(),
            node: self.node.id,
            bounds,
            turn: self.turn,
            shape,
            fill,
            gradient: None,
            stroke_width: None,
            stroke_sides: Default::default(),
        }
    }

    /// A picture where it belongs, or nothing when it would show nothing.
    fn picture(
        &self,
        clips: &[Clip],
        picture: Picture,
        within: Option<Box<(Shape, Rect)>>,
    ) -> Option<DrawItem> {
        let place = picture.area.translated(self.bounds.x, self.bounds.y);
        let shape = Shape::Effect {
            picture: Arc::new(picture),
            within,
        };
        let fill = Color {
            a: (self.opacity * 255.0).round() as u8,
            ..Color::rgb(255, 255, 255)
        };
        (fill.a != 0).then(|| self.item(clips, place, shape, fill))
    }

    /// The node and what it holds, without some of its effects and as if it
    /// were alone, and the area they paint.
    fn alone(&self, keep: impl Fn(EffectKind) -> bool) -> Option<(Vec<DrawItem>, Rect)> {
        let mut node = self.node.clone();
        node.effects.retain(|effect| keep(effect.kind));
        node.opacity = 1.0;
        node.visible = true;
        node.rotation = 0.0;
        node.bounds = Rect::new(0.0, 0.0, node.bounds.width, node.bounds.height);
        let mut items = Vec::new();
        let clips = &mut Vec::new();
        collect(&node, Placement::PAGE, 1.0, None, None, clips, &mut items);
        let area = items.iter().filter_map(painted).reduce(union)?;
        Some((items, area))
    }

    /// The whole node out of focus, when it has a layer blur.
    pub(crate) fn blurred(&self, clips: &[Clip]) -> Option<DrawItem> {
        // Several blurs add up like their squares.
        let deviation = self
            .shown(EffectKind::LayerBlur)
            .map(|effect| effect.deviation().powi(2))
            .sum::<f64>()
            .sqrt();
        if deviation <= 0.0 {
            return None;
        }
        let (items, area) = self.alone(|kind| kind != EffectKind::LayerBlur)?;
        let area = grown(area, deviation * 3.0);
        let picture = Picture {
            depth: depth(&items),
            items,
            base: None,
            deviation,
            finish: Finish::Plain,
            source: area,
            area,
        };
        self.picture(clips, picture, None)
    }

    /// Add what goes under the node: what is behind it out of focus, and its
    /// shadows.
    pub(crate) fn behind(&self, base: Option<Color>, clips: &[Clip], items: &mut Vec<DrawItem>) {
        if let Some(blur) = self.shown(EffectKind::BackgroundBlur).next()
            && let Some(shape) = shape_of(self.node)
            && !matches!(shape, Shape::Text { .. })
        {
            items.extend(self.backdrop(blur, shape, base, clips, items));
        }
        for shadow in self.shown(EffectKind::DropShadow) {
            if let Some((radius, alpha)) = self.solid {
                let bounds = grown(self.bounds, shadow.spread).translated(shadow.x, shadow.y);
                if bounds.width <= 0.0 || bounds.height <= 0.0 {
                    continue;
                }
                let shape = Shape::BoxShadow {
                    corner_radius: spread_radius(radius, shadow.spread),
                    deviation: shadow.deviation(),
                    caster: self.bounds,
                    caster_radius: radius,
                    place: if alpha * self.opacity < 1.0 {
                        ShadowPlace::Around
                    } else {
                        ShadowPlace::Behind
                    },
                };
                let fill = faded(shadow.color, self.opacity * alpha);
                if fill.a != 0 {
                    items.push(self.item(clips, bounds, shape, fill));
                }
                continue;
            }
            let Some((mut made_of, area)) = self.alone(|_| false) else {
                continue;
            };
            let mut area = area;
            if matches!(self.node.kind, NodeKind::Ellipse) && shadow.spread != 0.0 {
                for item in &mut made_of {
                    item.bounds = grown(item.bounds, shadow.spread);
                }
                area = grown(area, shadow.spread);
            }
            let see_through = self.opacity < 1.0
                || made_of
                    .iter()
                    .any(|item| item.fill.a < 255 && !matches!(item.shape, Shape::Image { .. }));
            let offset = (shadow.x, shadow.y);
            let source = grown(area, shadow.deviation() * 3.0);
            let picture = Picture {
                depth: depth(&made_of),
                items: made_of,
                base: None,
                deviation: shadow.deviation(),
                finish: Finish::Shadow {
                    color: shadow.color,
                    offset,
                    around: see_through,
                },
                source,
                area: source.translated(offset.0, offset.1),
            };
            items.extend(self.picture(clips, picture, None));
        }
    }

    fn backdrop(
        &self,
        blur: &Effect,
        shape: Shape,
        base: Option<Color>,
        clips: &[Clip],
        below: &[DrawItem],
    ) -> Option<DrawItem> {
        let b = self.bounds;
        if b.width <= 0.0 || b.height <= 0.0 {
            return None;
        }
        let seen = grown(b, blur.deviation() * 3.0);
        // The picture is straight, and turns with the layer.
        let (shown, straight) = (self.turn.around(seen), self.turn.undo());
        let items: Vec<DrawItem> = below
            .iter()
            .filter(|item| painted(item).is_some_and(|area| common(area, shown).is_some()))
            .filter(|item| {
                !matches!(&item.shape, Shape::Effect { picture, .. } if picture.depth >= MAX_DEPTH)
            })
            .map(|item| item.clone().turned(&straight).translated(-b.x, -b.y))
            .collect();
        let picture = Picture {
            depth: depth(&items) + 1,
            items,
            base,
            deviation: blur.deviation(),
            finish: Finish::Plain,
            source: seen.translated(-b.x, -b.y),
            area: Rect::new(0.0, 0.0, b.width, b.height),
        };
        self.picture(clips, picture, Some(Box::new((shape, b))))
    }

    /// Add the inner shadows: those of a box go under what it holds; the
    /// others, over everything.
    pub(crate) fn over(&self, boxes: bool, clips: &[Clip], items: &mut Vec<DrawItem>) {
        if self.solid.is_some() != boxes {
            return;
        }
        for shadow in self.shown(EffectKind::InnerShadow) {
            if let Some((radius, alpha)) = self.solid {
                let light = grown(self.bounds, -shadow.spread).translated(shadow.x, shadow.y);
                let shape = Shape::BoxShadow {
                    corner_radius: spread_radius(radius, -shadow.spread),
                    deviation: shadow.deviation(),
                    caster: self.bounds,
                    caster_radius: radius,
                    place: ShadowPlace::Inside,
                };
                let fill = faded(shadow.color, self.opacity * alpha);
                if fill.a != 0 {
                    items.push(self.item(clips, light, shape, fill));
                }
                continue;
            }
            let Some((made_of, area)) = self.alone(|_| false) else {
                continue;
            };
            // A single opaque shape limits it better than its pixels.
            let within = match made_of.as_slice() {
                [item]
                    if item.stroke_width.is_none()
                        && !matches!(item.shape, Shape::Text { .. } | Shape::Effect { .. })
                        && item.fill.a == 255
                        && item
                            .gradient
                            .as_ref()
                            .is_none_or(|g| g.stops.iter().all(|stop| stop.color.a == 255)) =>
                {
                    Some(Box::new((item.shape.clone(), self.bounds)))
                }
                _ => None,
            };
            let picture = Picture {
                depth: depth(&made_of),
                items: made_of,
                base: None,
                deviation: shadow.deviation(),
                finish: Finish::Inside {
                    color: shadow.color,
                    offset: (shadow.x, shadow.y),
                    masked: within.is_none(),
                },
                source: grown(area, shadow.deviation() * 3.0 + 1.0),
                area,
            };
            items.extend(self.picture(clips, picture, within));
        }
    }
}

fn faded(color: Color, opacity: f64) -> Color {
    Color {
        a: (f64::from(color.a) * opacity).round() as u8,
        ..color
    }
}

/// Square corners stay square.
fn spread_radius(radius: f64, spread: f64) -> f64 {
    if radius > 0.0 {
        (radius + spread).max(0.0)
    } else {
        0.0
    }
}

/// The items without what needs the GPU: blurred layers are in focus, and
/// only boxes have shadows.
pub fn plain(items: &[DrawItem]) -> Vec<DrawItem> {
    let mut result = Vec::with_capacity(items.len());
    for item in items {
        let Shape::Effect { picture, .. } = &item.shape else {
            result.push(item.clone());
            continue;
        };
        if picture.finish != Finish::Plain || picture.base.is_some() {
            continue;
        }
        let (x, y) = (
            item.bounds.x - picture.area.x,
            item.bounds.y - picture.area.y,
        );
        let opacity = f64::from(item.fill.a) / 255.0;
        result.extend(plain(&picture.items).into_iter().map(|inner| {
            let mut inner = inner.translated(x, y).turned(&item.turn);
            inner.clips.splice(0..0, item.clips.iter().copied());
            inner.fill = faded(inner.fill, opacity);
            inner.gradient = inner
                .gradient
                .map(|gradient| gradient.map_colors(|color| faded(color, opacity)));
            inner
        }));
    }
    result
}

/// A finished picture.
struct Finished {
    picture: Arc<Picture>,
    scale: f64,
    image: peniko::ImageData,
    /// The last frame that needed it.
    used: u64,
    /// It was made without all the pixels of the pictures in it.
    waits: Option<u64>,
}

/// The pictures of the effects seen lately.
#[derive(Default)]
pub(crate) struct EffectCache {
    finished: Vec<Finished>,
    frame: u64,
}

impl EffectCache {
    fn position(&self, picture: &Arc<Picture>) -> Option<usize> {
        self.finished
            .iter()
            .position(|known| Arc::ptr_eq(&known.picture, picture))
            .or_else(|| {
                self.finished
                    .iter()
                    .position(|known| known.picture == *picture)
            })
    }

    /// The image of a picture and its pixels per unit.
    pub(crate) fn image(&self, picture: &Arc<Picture>) -> Option<(peniko::ImageData, f64)> {
        let known = &self.finished[self.position(picture)?];
        Some((known.image.clone(), known.scale))
    }
}

const SHADER: &str = r"
struct Job {
    // Added to a pixel of the output, once scaled, to find it in the input.
    shift: vec2<f32>,
    scale: vec2<f32>,
    color: vec4<f32>,
    deviation: f32,
    // 0: as it is, 1: silhouette, 2: silhouette around, 3: inside,
    // 4: inside without a mask.
    finish: u32,
    direction: vec2<i32>,
}
@group(0) @binding(0) var<uniform> job: Job;
@group(0) @binding(1) var source: texture_2d<f32>;
@group(0) @binding(2) var mask: texture_2d<f32>;
@group(0) @binding(3) var smooth_sampler: sampler;
@group(0) @binding(4) var blurred: texture_storage_2d<rgba16float, write>;
@group(0) @binding(5) var finished: texture_storage_2d<rgba8unorm, write>;

// One direction of the blur. Vello gives straight alpha; the first direction
// also multiplies it.
@compute @workgroup_size(8, 8)
fn blur(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = vec2<i32>(textureDimensions(blurred));
    let at = vec2<i32>(id.xy);
    if at.x >= size.x || at.y >= size.y {
        return;
    }
    let reach = i32(ceil(job.deviation * 3.0));
    var sum = vec4<f32>(0.0);
    var total = 0.0;
    for (var i = -reach; i <= reach; i++) {
        let place = clamp(at + job.direction * i, vec2<i32>(0), size - 1);
        var color = textureLoad(source, place, 0);
        if job.direction.x != 0 {
            color = vec4<f32>(color.rgb * color.a, color.a);
        }
        let far = f32(i) / max(job.deviation, 0.001);
        let weight = exp(-0.5 * far * far);
        sum += color * weight;
        total += weight;
    }
    textureStore(blurred, at, sum / total);
}

// The input at a place, following a curve between its pixels when they are
// larger than those of the output.
fn curved(place: vec2<f32>) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(source));
    if job.scale.x * size.x > 0.75 {
        return textureSampleLevel(source, smooth_sampler, place, 0.0);
    }
    let at = place * size - 0.5;
    let base = floor(at);
    let t = at - base;
    let s = 1.0 - t;
    // Weights of a cubic B-spline, two by two, as the sampler blends pairs.
    let w0 = s * s * s / 6.0;
    let w1 = (4.0 - 6.0 * t * t + 3.0 * t * t * t) / 6.0;
    let w3 = t * t * t / 6.0;
    let w2 = 1.0 - w0 - w1 - w3;
    let low = w0 + w1;
    let high = w2 + w3;
    let a = (base - 0.5 + w1 / low) / size;
    let b = (base + 1.5 + w3 / high) / size;
    return low.y * (low.x * textureSampleLevel(source, smooth_sampler, a, 0.0)
            + high.x * textureSampleLevel(source, smooth_sampler, vec2<f32>(b.x, a.y), 0.0))
        + high.y * (low.x * textureSampleLevel(source, smooth_sampler, vec2<f32>(a.x, b.y), 0.0)
            + high.x * textureSampleLevel(source, smooth_sampler, b, 0.0));
}

// Less than one level of noise, so that slow changes do not show as bands.
fn grain(at: vec2<u32>) -> f32 {
    let dotted = dot(vec2<f32>(at), vec2<f32>(0.06711056, 0.00583715));
    return (fract(52.9829189 * fract(dotted)) - 0.5) / 255.0;
}

@compute @workgroup_size(8, 8)
fn finish(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(finished);
    if id.x >= size.x || id.y >= size.y {
        return;
    }
    let place = (vec2<f32>(id.xy) + 0.5) * job.scale + job.shift;
    let found = curved(place);
    var color = vec4<f32>(found.rgb / max(found.a, 0.0001), found.a);
    if job.finish != 0u {
        var alpha = found.a;
        if job.finish >= 2u {
            let covered = textureLoad(mask, vec2<i32>(id.xy), 0).a;
            if job.finish == 2u {
                alpha = alpha * (1.0 - covered);
            } else if job.finish == 3u {
                alpha = (1.0 - alpha) * covered;
            } else {
                alpha = 1.0 - alpha;
            }
        }
        color = vec4<f32>(job.color.rgb, job.color.a * alpha);
    }
    let noise = grain(id.xy);
    if color.a > 0.001 && color.a < 0.999 {
        color.a += noise;
    }
    if job.finish == 0u {
        color = vec4<f32>(color.rgb + noise, color.a);
    }
    textureStore(finished, vec2<i32>(id.xy), color);
}
";

/// Makes the pictures of the effects with the GPU.
pub struct EffectPainter {
    blur: wgpu::ComputePipeline,
    finish: wgpu::ComputePipeline,
    sampler: wgpu::Sampler,
}

/// What the painter draws with.
pub struct Tools<'a> {
    /// Device of the renderer.
    pub device: &'a wgpu::Device,
    /// Queue of the renderer.
    pub queue: &'a wgpu::Queue,
    /// The renderer that will draw the page.
    pub renderer: &'a mut Renderer,
    /// Pictures of the document.
    pub assets: &'a std::collections::BTreeMap<designer_core::AssetId, designer_core::ImageAsset>,
}

/// The side in pixels of a length.
fn pixels(length: f64, scale: f64) -> u32 {
    ((length * scale).ceil() as u32).max(1)
}

impl EffectPainter {
    /// Compile the shaders.
    pub fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("effects"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = |entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };
        Self {
            blur: pipeline("blur"),
            finish: pipeline("finish"),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
        }
    }

    /// Make the pictures that some items need and forget those not seen for
    /// long. It has to run before their scene is built.
    pub fn prepare(
        &self,
        tools: &mut Tools,
        items: &[DrawItem],
        view: ViewTransform,
        (width, height): (u32, u32),
        context: &mut crate::RenderContext,
    ) -> Result<(), vello::Error> {
        context.effects.frame += 1;
        self.make(tools, items, view, (width, height), false, context)?;
        let cache = &mut context.effects;
        let frame = cache.frame;
        let (mut idle, mut room) = (0, MAX_IDLE_PIXELS);
        // The latest are at the end.
        cache.finished.sort_by_key(|known| known.used);
        let mut kept = Vec::with_capacity(cache.finished.len());
        for known in std::mem::take(&mut cache.finished).into_iter().rev() {
            let size = u64::from(known.image.width) * u64::from(known.image.height);
            if known.used != frame {
                idle += 1;
                if idle > MAX_IDLE || size > room {
                    tools.renderer.unregister_texture(known.image);
                    continue;
                }
                room -= size;
            }
            kept.push(known);
        }
        cache.finished = kept;
        Ok(())
    }

    /// `inner` is for the items of another picture. It is drawn with few
    /// pixels, and must not take the sharper pictures away from the page.
    fn make(
        &self,
        tools: &mut Tools,
        items: &[DrawItem],
        view: ViewTransform,
        size: (u32, u32),
        inner: bool,
        context: &mut crate::RenderContext,
    ) -> Result<(), vello::Error> {
        let (left, top) = view.to_page(0.0, 0.0);
        let (right, bottom) = view.to_page(f64::from(size.0), f64::from(size.1));
        let seen = Rect::new(left, top, right - left, bottom - top);
        for item in items {
            let Shape::Effect { picture, .. } = &item.shape else {
                continue;
            };
            if clipped(item.turn.around(item.bounds), &item.clips)
                .and_then(|area| common(area, seen))
                .is_none()
            {
                continue;
            }
            let (_, scale) = picture.scales(view.scale);
            let frame = context.effects.frame;
            if let Some(at) = context.effects.position(picture) {
                let known = &mut context.effects.finished[at];
                if (known.scale == scale || (inner && known.scale > scale))
                    && context.images.still_best(known.waits)
                {
                    known.used = frame;
                    // Next time it is found without comparing the items.
                    known.picture = picture.clone();
                    continue;
                }
                let old = context.effects.finished.swap_remove(at);
                tools.renderer.unregister_texture(old.image);
            }
            let (texture, waits) = ImageCache::watch(context, |context| {
                self.paint(tools, picture, view.scale, context)
            });
            let texture = texture?;
            context.effects.finished.push(Finished {
                picture: picture.clone(),
                scale,
                image: tools.renderer.register_texture(texture),
                used: frame,
                waits,
            });
        }
        Ok(())
    }

    /// Draw the items of a picture, in focus.
    fn draw(
        &self,
        tools: &mut Tools,
        picture: &Picture,
        area: Rect,
        scale: f64,
        context: &mut crate::RenderContext,
    ) -> Result<wgpu::Texture, vello::Error> {
        let (width, height) = (pixels(area.width, scale), pixels(area.height, scale));
        let view = ViewTransform {
            scale,
            offset_x: -area.x * scale,
            offset_y: -area.y * scale,
        };
        self.make(tools, &picture.items, view, (width, height), true, context)?;
        let scene = items_scene(&picture.items, view, (width, height), tools.assets, context);
        let texture = texture(
            tools.device,
            (width, height),
            wgpu::TextureFormat::Rgba8Unorm,
        );
        tools.renderer.render_to_texture(
            tools.device,
            tools.queue,
            &scene,
            &texture.create_view(&Default::default()),
            &RenderParams {
                base_color: picture.base.map_or(peniko::Color::TRANSPARENT, |base| {
                    peniko::Color::from_rgb8(base.r, base.g, base.b)
                }),
                width,
                height,
                antialiasing_method: AaConfig::Area,
            },
        )?;
        Ok(texture)
    }

    fn paint(
        &self,
        tools: &mut Tools,
        picture: &Picture,
        view: f64,
        context: &mut crate::RenderContext,
    ) -> Result<wgpu::Texture, vello::Error> {
        let (low, high) = picture.scales(view);
        let (source, area) = (picture.source, picture.area);
        let drawn = self.draw(tools, picture, source, low, context)?;
        let mask = if picture.is_sharp() {
            Some(self.draw(tools, picture, area, high, context)?)
        } else {
            None
        };
        let device = tools.device;
        let size = (drawn.width(), drawn.height());
        let half = wgpu::TextureFormat::Rgba16Float;
        let (across, blurred) = (texture(device, size, half), texture(device, size, half));
        let result = texture(
            device,
            (pixels(area.width, high), pixels(area.height, high)),
            wgpu::TextureFormat::Rgba8Unorm,
        );
        let (kind, color, offset) = match picture.finish {
            Finish::Plain => (0, Color::rgb(0, 0, 0), (0.0, 0.0)),
            Finish::Shadow {
                color,
                offset,
                around,
            } => (1 + u32::from(around), color, offset),
            Finish::Inside {
                color,
                offset,
                masked,
            } => (4 - u32::from(masked), color, offset),
        };
        let mut encoder = device.create_command_encoder(&Default::default());
        let job = |direction: [i32; 2]| {
            // Textures are measured from 0 to 1.
            let (width, height) = (f64::from(size.0) / low, f64::from(size.1) / low);
            let floats = [
                (area.x - offset.0 - source.x) / width,
                (area.y - offset.1 - source.y) / height,
                1.0 / (high * width),
                1.0 / (high * height),
                f64::from(color.r) / 255.0,
                f64::from(color.g) / 255.0,
                f64::from(color.b) / 255.0,
                f64::from(color.a) / 255.0,
                picture.deviation * low,
            ];
            let mut bytes: Vec<u8> = floats
                .iter()
                .flat_map(|value| (*value as f32).to_le_bytes())
                .collect();
            bytes.extend(kind.to_le_bytes());
            bytes.extend(direction.iter().flat_map(|value| value.to_le_bytes()));
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("effect"),
                size: bytes.len() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            tools.queue.write_buffer(&buffer, 0, &bytes);
            buffer
        };
        for (from, direction, to) in [(&drawn, [1, 0], &across), (&across, [0, 1], &blurred)] {
            let entries = [
                (0, Bound::Buffer(job(direction))),
                (1, Bound::Texture(from)),
                (4, Bound::Texture(to)),
            ];
            self.run(device, &mut encoder, &self.blur, &entries, to);
        }
        let entries = [
            (0, Bound::Buffer(job([0, 0]))),
            (1, Bound::Texture(&blurred)),
            (2, Bound::Texture(mask.as_ref().unwrap_or(&drawn))),
            (3, Bound::Sampler),
            (5, Bound::Texture(&result)),
        ];
        self.run(device, &mut encoder, &self.finish, &entries, &result);
        tools.queue.submit([encoder.finish()]);
        Ok(result)
    }

    fn run(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::ComputePipeline,
        entries: &[(u32, Bound)],
        output: &wgpu::Texture,
    ) {
        let views: Vec<_> = entries
            .iter()
            .map(|(_, bound)| match bound {
                Bound::Texture(texture) => Some(texture.create_view(&Default::default())),
                _ => None,
            })
            .collect();
        let entries: Vec<_> = entries
            .iter()
            .zip(&views)
            .map(|((binding, bound), view)| wgpu::BindGroupEntry {
                binding: *binding,
                resource: match (bound, view) {
                    (Bound::Buffer(buffer), _) => buffer.as_entire_binding(),
                    (_, Some(view)) => wgpu::BindingResource::TextureView(view),
                    _ => wgpu::BindingResource::Sampler(&self.sampler),
                },
            })
            .collect();
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("effects"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(output.width().div_ceil(8), output.height().div_ceil(8), 1);
    }
}

enum Bound<'a> {
    Buffer(wgpu::Buffer),
    Texture(&'a wgpu::Texture),
    Sampler,
}

fn texture(
    device: &wgpu::Device,
    (width, height): (u32, u32),
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("effect"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::STORAGE_BINDING
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}
