//! The canvas in the window: it draws with the device of the window, into a
//! texture that the window puts under the interface.

use std::{cell::RefCell, error::Error, rc::Rc};

use designer_render::effects::EffectPainter;
use designer_ui::{App, Bounds, Pixels, Task, Window};
use vello::{Renderer, wgpu};

use crate::canvas::Gpu;

/// The renderer of the window. Nobody else uses it while a frame is built.
pub type SharedRenderer = Rc<RefCell<Renderer>>;
/// Something to paint in the window.
pub type Frame = wgpu::TextureView;

/// Where the page is drawn.
pub struct Target {
    texture: wgpu::Texture,
    drawn: bool,
}

impl Target {
    /// Make room for frames of a size.
    pub fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("canvas"),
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
        });
        Self {
            texture,
            drawn: false,
        }
    }

    /// Width in physical pixels.
    pub fn width(&self) -> u32 {
        self.texture.width()
    }

    /// Height in physical pixels.
    pub fn height(&self) -> u32 {
        self.texture.height()
    }

    /// The last frame.
    pub fn latest(&self) -> Option<Frame> {
        (self.drawn).then(|| {
            self.texture
                .create_view(&wgpu::TextureViewDescriptor::default())
        })
    }

    /// Draw a frame. The window reads the texture in the same queue, so a new
    /// one waits for that by itself.
    pub fn render(
        &mut self,
        draw: impl FnOnce(&Frame) -> Result<(), Box<dyn Error + Send + Sync>>,
    ) -> anyhow::Result<Frame> {
        let view = self
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        draw(&view).map_err(|error| anyhow::anyhow!(error))?;
        self.drawn = true;
        Ok(view)
    }
}

/// Paint a frame in the window.
pub fn paint(window: &mut Window, bounds: Bounds<Pixels>, frame: Frame) {
    window.paint_texture(bounds, frame);
}

/// The GPU of the window, which is ready since it opened.
pub fn prepare_gpu(window: &Window, _cx: &App) -> Task<Result<Gpu, String>> {
    let gpu = window.graphics().map(|graphics| Gpu {
        effects: EffectPainter::new(&graphics.device),
        device: graphics.device,
        queue: graphics.queue,
        renderer: graphics.renderer,
        lost: graphics.lost,
        adapter: graphics.adapter,
        driver: graphics.driver,
    });
    Task::ready(gpu.ok_or_else(|| "The window has no GPU".to_owned()))
}
