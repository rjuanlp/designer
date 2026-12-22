//! Drawing a page in layers while something in it moves.
//!
//! A drag changes a few items of a page and leaves the rest as they were, but
//! Vello draws whole scenes. What is painted before and after the items that
//! change is kept in textures, so a frame only draws those items and puts
//! the textures together. The result is the same picture.
use anyhow::Result;
use designer_core::Page;
use designer_render::document::{
    CanvasOverlay, DrawItem, ViewTransform, draw_overlay, items_scene, unchanged_ends,
};
use vello::{AaConfig, RenderParams, Renderer, Scene, peniko::Color, wgpu};

/// Pages with fewer items are drawn whole: they are fast enough.
pub(crate) const MIN_ITEMS: usize = 250;

type Assets = std::collections::BTreeMap<designer_core::AssetId, designer_core::ImageAsset>;

/// What the kept textures show.
struct Kept {
    /// The first items of the page.
    below: Vec<DrawItem>,
    /// Its last items.
    above: Vec<DrawItem>,
    view: ViewTransform,
    background: designer_core::Color,
}

impl Kept {
    /// Whether a page still starts and ends with the kept items.
    fn shows(&self, items: &[DrawItem]) -> bool {
        self.below.len() + self.above.len() <= items.len()
            && items.starts_with(&self.below)
            && items.ends_with(&self.above)
    }
}

/// The textures of the layers, bottom to top: before the changed items, the
/// changed items, after them, and the marks over the page.
pub(crate) struct Layers {
    textures: [wgpu::Texture; 4],
    pipeline: wgpu::ComputePipeline,
    size: (u32, u32),
    kept: Option<Kept>,
}

const SHADER: &str = r"
@group(0) @binding(0) var below: texture_2d<f32>;
@group(0) @binding(1) var changed: texture_2d<f32>;
@group(0) @binding(2) var above: texture_2d<f32>;
@group(0) @binding(3) var marks: texture_2d<f32>;
@group(0) @binding(4) var target_texture: texture_storage_2d<rgba8unorm, write>;

fn over(top: vec4<f32>, bottom: vec3<f32>) -> vec3<f32> {
    return mix(bottom, top.rgb, top.a);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(target_texture);
    if id.x >= size.x || id.y >= size.y {
        return;
    }
    let at = vec2<i32>(id.xy);
    // The page background is opaque; the others have straight alpha.
    var color = textureLoad(below, at, 0).rgb;
    color = over(textureLoad(changed, at, 0), color);
    color = over(textureLoad(above, at, 0), color);
    color = over(textureLoad(marks, at, 0), color);
    textureStore(target_texture, at, vec4<f32>(color, 1.0));
}
";

impl Layers {
    pub(crate) fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let textures = std::array::from_fn(|_| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("canvas layer"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("canvas layers"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("canvas layers"),
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Self {
            textures,
            pipeline,
            size: (width, height),
            kept: None,
        }
    }

    pub(crate) fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Draw what changed since the last frame. `before` is what the canvas
    /// showed then. Returns false, having drawn nothing, when so much of the
    /// page changes that drawing all of it is faster.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw(
        &mut self,
        (device, queue, renderer): (&wgpu::Device, &wgpu::Queue, &mut Renderer),
        page: &Page,
        items: &[DrawItem],
        before: &[DrawItem],
        view: ViewTransform,
        overlay: &CanvasOverlay,
        assets: &Assets,
        context: &mut designer_render::RenderContext,
    ) -> Result<bool> {
        let (width, height) = self.size;
        let kept = self
            .kept
            .take()
            .filter(|kept| kept.view == view && kept.background == page.background)
            .filter(|kept| kept.shows(items));
        let (below, above) = match &kept {
            Some(kept) => (kept.below.len(), kept.above.len()),
            None => unchanged_ends(before, items),
        };
        let changed = &items[below..items.len() - above];
        if changed.len() > items.len() / 2 {
            return Ok(false);
        }
        let mut render = |index: usize, scene: &Scene, base_color: Color| {
            let params = RenderParams {
                base_color,
                width,
                height,
                antialiasing_method: AaConfig::Area,
            };
            let view = self.textures[index].create_view(&wgpu::TextureViewDescriptor::default());
            renderer.render_to_texture(device, queue, scene, &view, &params)
        };
        let kept = match kept {
            Some(kept) => kept,
            None => {
                let kept = Kept {
                    below: items[..below].to_vec(),
                    above: items[items.len() - above..].to_vec(),
                    view,
                    background: page.background,
                };
                let color = page.background;
                render(
                    0,
                    &items_scene(&kept.below, view, assets, context),
                    Color::from_rgba8(color.r, color.g, color.b, 255),
                )?;
                render(
                    2,
                    &items_scene(&kept.above, view, assets, context),
                    Color::TRANSPARENT,
                )?;
                kept
            }
        };
        render(
            1,
            &items_scene(changed, view, assets, context),
            Color::TRANSPARENT,
        )?;
        let mut marks = Scene::new();
        draw_overlay(&mut marks, page, view, overlay);
        render(3, &marks, Color::TRANSPARENT)?;
        self.kept = Some(kept);
        Ok(true)
    }

    /// Forget the kept textures, as they no longer match the document.
    pub(crate) fn clear(&mut self) {
        self.kept = None;
    }

    /// Put the layers together in one submission.
    pub(crate) fn compose(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &wgpu::TextureView,
    ) {
        let views = self
            .textures
            .each_ref()
            .map(|texture| texture.create_view(&wgpu::TextureViewDescriptor::default()));
        let entries: Vec<_> = views
            .iter()
            .chain([target])
            .zip(0..)
            .map(|(view, binding)| wgpu::BindGroupEntry {
                binding,
                resource: wgpu::BindingResource::TextureView(view),
            })
            .collect();
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("canvas layers"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(self.size.0.div_ceil(8), self.size.1.div_ceil(8), 1);
        }
        queue.submit([encoder.finish()]);
    }
}
