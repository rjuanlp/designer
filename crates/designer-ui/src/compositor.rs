//! Puts the parts of a window together: the textures of the program, and
//! over them the scene of the interface.

use vello::wgpu;

use crate::window::Layer;

const SHADER: &str = r"
@group(0) @binding(0) var picture: texture_2d<f32>;

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) at: vec2<f32>,
}

// One triangle that covers the whole viewport.
@vertex
fn corner(@builtin(vertex_index) index: u32) -> Corner {
    let at = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return Corner(vec4<f32>(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.0, 1.0), at);
}

@fragment
fn pixel(in: Corner) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(picture));
    return textureLoad(picture, vec2<i32>(in.at * size), 0);
}
";

pub(crate) struct Compositor(wgpu::RenderPipeline);

impl Compositor {
    pub(crate) fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("window"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        Self(
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("window"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("corner"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("pixel"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        // Vello does not multiply colors by their opacity.
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            }),
        )
    }

    /// Draw the layers, and the scene over them.
    pub(crate) fn compose(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        layers: &[Layer],
        scene: &wgpu::TextureView,
        (target, width, height): (&wgpu::TextureView, u32, u32),
    ) {
        let group = |view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("window"),
                layout: &self.0.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                }],
            })
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("window"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.0);
        for layer in layers {
            let (place, visible) = (layer.place, layer.visible);
            let side = |at: f64, most: u32| at.clamp(0.0, f64::from(most)) as u32;
            let (left, top) = (side(visible.x0, width), side(visible.y0, height));
            let (right, bottom) = (side(visible.x1, width), side(visible.y1, height));
            if left >= right || top >= bottom {
                continue;
            }
            pass.set_viewport(
                place.x0 as f32,
                place.y0 as f32,
                place.width() as f32,
                place.height() as f32,
                0.0,
                1.0,
            );
            pass.set_scissor_rect(left, top, right - left, bottom - top);
            pass.set_bind_group(0, &group(&layer.view), &[]);
            pass.draw(0..3, 0..1);
        }
        pass.set_viewport(0.0, 0.0, width as f32, height as f32, 0.0, 1.0);
        pass.set_scissor_rect(0, 0, width, height);
        pass.set_bind_group(0, &group(scene), &[]);
        pass.draw(0..3, 0..1);
    }
}
