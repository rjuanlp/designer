//! The probe with GPUI, as the application is today.

include!("probe/shared.rs");

mod host {
    use std::time::{Duration, Instant};

    use anyhow::{Context as _, Result};
    use designer_core::Page;
    use designer_gpu_bridge::{SharedCanvas, SharedFrame};
    use designer_render::{
        RenderContext,
        document::{CanvasOverlay, ViewTransform, page_scene},
    };
    use gpui::{App, Bounds, ExternalFencePoint, ExternalTexture, Pixels, Window};
    use vello::{AaConfig, AaSupport, RenderParams, Renderer, RendererOptions, wgpu};

    struct Gpu {
        device: wgpu::Device,
        queue: wgpu::Queue,
        renderer: Renderer,
        canvas: Option<SharedCanvas>,
        /// Kept until the frames that GPUI already has are shown.
        retired: Vec<SharedCanvas>,
    }

    /// The canvas has a device of its own and shares a texture with GPUI.
    #[derive(Default)]
    pub struct CanvasHost {
        gpu: Option<Gpu>,
        context: RenderContext,
        work: (Duration, u32),
    }

    fn open() -> Result<Gpu> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::DX12,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
            apply_limit_buckets: false,
        }))?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))?;
        let renderer = Renderer::new(
            &device,
            RendererOptions {
                antialiasing_support: AaSupport::area_only(),
                ..RendererOptions::default()
            },
        )?;
        Ok(Gpu {
            device,
            queue,
            renderer,
            canvas: None,
            retired: Vec::new(),
        })
    }

    fn external(frame: SharedFrame) -> ExternalTexture {
        ExternalTexture {
            id: frame.texture_id,
            shared_handle: frame.texture_handle,
            wait: Some(ExternalFencePoint {
                fence_id: frame.ready.fence_id,
                shared_handle: frame.ready.shared_handle,
                value: frame.ready.value,
            }),
            signal: Some(ExternalFencePoint {
                fence_id: frame.released.fence_id,
                shared_handle: frame.released.shared_handle,
                value: frame.released.value,
            }),
        }
    }

    impl CanvasHost {
        pub fn paint(
            &mut self,
            page: &Page,
            view: ViewTransform,
            bounds: Bounds<Pixels>,
            window: &mut Window,
            _: &mut App,
        ) {
            if self.gpu.is_none() {
                self.gpu = Some(open().expect("a Direct3D 12 adapter"));
            }
            let began = Instant::now();
            match self.frame(page, view, bounds, window.scale_factor()) {
                Ok(Some(frame)) => window.paint_external_texture(bounds, external(frame)),
                Ok(None) => window.request_animation_frame(),
                Err(error) => log::error!("The canvas could not be drawn: {error:#}"),
            }
            self.work.0 += began.elapsed();
            self.work.1 += 1;
        }

        fn frame(
            &mut self,
            page: &Page,
            view: ViewTransform,
            bounds: Bounds<Pixels>,
            scale: f32,
        ) -> Result<Option<SharedFrame>> {
            let gpu = self.gpu.as_mut().context("The device is missing")?;
            let side = |side: Pixels| ((f32::from(side) * scale).round() as u32).max(1);
            let (width, height) = (side(bounds.size.width), side(bounds.size.height));
            let same = |canvas: &SharedCanvas| (canvas.width(), canvas.height()) == (width, height);
            if !gpu.canvas.as_ref().is_some_and(same) {
                gpu.retired.extend(gpu.canvas.take());
                gpu.canvas = Some(SharedCanvas::new(&gpu.device, width, height)?);
            }
            let overlay = CanvasOverlay::default();
            let scene = page_scene(page, view, &overlay, &Default::default(), &mut self.context);
            let color = page.background;
            let params = RenderParams {
                base_color: vello::peniko::Color::from_rgb8(color.r, color.g, color.b),
                width,
                height,
                antialiasing_method: AaConfig::Area,
            };
            let Gpu {
                device,
                queue,
                renderer,
                canvas,
                ..
            } = gpu;
            let canvas = canvas.as_mut().context("The texture is missing")?;
            let frame = canvas.render(queue, |view| {
                renderer
                    .render_to_texture(device, queue, &scene, view, &params)
                    .map_err(Into::into)
            })?;
            device.poll(wgpu::PollType::Poll)?;
            Ok(frame.or_else(|| canvas.latest()))
        }

        pub fn mean_work_ms(&self) -> f64 {
            self.work.0.as_secs_f64() * 1e3 / f64::from(self.work.1.max(1))
        }
    }
}

fn main() {
    app::run("Prueba: GPUI");
}
