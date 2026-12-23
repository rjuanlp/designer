//! The graphics card and what each window draws on it.
//!
//! All the windows share one device and one renderer: they are most of what a
//! window costs, in memory and in time to open. A window only has its surface
//! and a texture of its size.

use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use anyhow::{Context as _, Result, ensure};
use vello::{AaConfig, AaSupport, RenderParams, Renderer, RendererOptions, peniko::Color, wgpu};
use winit::{dpi::PhysicalSize, window::Window};

use crate::{Graphics, compositor::Compositor, window::Layer};

/// The card in use, if there is one, for every window to find it.
pub(crate) type SharedCard = Rc<RefCell<Option<Card>>>;

/// A graphics card that is ready to draw.
#[derive(Clone)]
pub(crate) struct Card {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    graphics: Graphics,
}

impl Card {
    /// Prepare one that can draw in a window, whose surface comes with it.
    fn new(
        window: Arc<Window>,
        backends: wgpu::Backends,
        compiler: wgpu::Dx12Compiler,
        software: bool,
    ) -> Result<(Self, wgpu::Surface<'static>)> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            backend_options: wgpu::BackendOptions {
                dx12: wgpu::Dx12BackendOptions {
                    shader_compiler: compiler,
                    ..Default::default()
                },
                ..Default::default()
            },
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let surface = instance.create_surface(window)?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: software,
            compatible_surface: Some(&surface),
            apply_limit_buckets: false,
        }))
        .context("No compatible adapter was found")?;
        let info = adapter.get_info();
        ensure!(
            software || info.device_type != wgpu::DeviceType::Cpu,
            "Only a software adapter is available"
        );
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                // Scenes with very many shapes need more than the default.
                required_limits: wgpu::Limits {
                    max_storage_buffer_binding_size:
                        adapter.limits().max_storage_buffer_binding_size,
                    max_buffer_size: adapter.limits().max_buffer_size,
                    ..Default::default()
                },
                ..Default::default()
            }))?;
        let lost = Arc::new(AtomicBool::new(false));
        device.set_device_lost_callback({
            let lost = lost.clone();
            move |reason, message| {
                // Letting go of it is no loss.
                if !message.contains("Device dropped") {
                    log::warn!("The graphics device was lost ({reason:?}): {message}");
                }
                lost.store(true, Ordering::Release);
            }
        });
        // By default the program would end.
        device.on_uncaptured_error(Arc::new(|error: wgpu::Error| {
            log::error!("The graphics device refused something: {error}");
        }));
        let renderer = Renderer::new(
            &device,
            RendererOptions {
                antialiasing_support: AaSupport::area_only(),
                ..RendererOptions::default()
            },
        )?;
        let graphics = Graphics {
            device,
            queue,
            lost,
            renderer: Rc::new(RefCell::new(renderer)),
            driver: format!("{} {}", info.driver, info.driver_info)
                .trim()
                .to_owned(),
            adapter: info.name,
        };
        let card = Self {
            instance,
            adapter,
            graphics,
        };
        Ok((card, surface))
    }
}

/// What draws one window.
pub(crate) struct Gpu {
    pub(crate) graphics: Graphics,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    target: wgpu::TextureView,
    compositor: Compositor,
}

impl Gpu {
    /// Draw a window with the card that the others use, or with the first one
    /// that works.
    pub(crate) fn new(window: &Arc<Window>, shared: &SharedCard, software: bool) -> Result<Self> {
        let known = shared.borrow_mut().take();
        if let Some(card) = known.filter(|card| !card.graphics.is_lost()) {
            let with_it = (card.instance.create_surface(window.clone()))
                .map_err(Into::into)
                .and_then(|surface| Self::on(&card, surface, window.inner_size()));
            *shared.borrow_mut() = Some(card);
            match with_it {
                Ok(gpu) => return Ok(gpu),
                Err(error) => log::warn!("A window cannot use the card of the others: {error:#}"),
            }
        }
        // Direct3D is the first choice on Windows, but only with its modern
        // compiler: the one in the system takes seconds on every start.
        // Vulkan drivers take the shaders as they are.
        let mut ways = Vec::new();
        if let Some(dxc) = modern_compiler() {
            ways.push((wgpu::Backends::DX12, dxc, false));
        }
        ways.push((wgpu::Backends::VULKAN, wgpu::Dx12Compiler::Auto, false));
        ways.push((wgpu::Backends::DX12, wgpu::Dx12Compiler::Auto, false));
        // Without a graphics card, Windows draws with the processor. It is
        // slow, but the documents can be opened.
        if software {
            let compiler = modern_compiler().unwrap_or(wgpu::Dx12Compiler::Auto);
            ways.push((wgpu::Backends::DX12, compiler, true));
        }
        if let Some(wanted) = wgpu::Backends::from_env() {
            ways.retain(|(backends, ..)| wanted.contains(*backends));
        }
        let mut last = None;
        for (backends, compiler, software) in ways {
            let made = Card::new(window.clone(), backends, compiler, software).and_then(
                |(card, surface)| Ok((Self::on(&card, surface, window.inner_size())?, card)),
            );
            match made {
                Ok((gpu, card)) => {
                    shared.borrow_mut().get_or_insert(card);
                    return Ok(gpu);
                }
                Err(error) => {
                    log::warn!("The window cannot use {backends:?}: {error:#}");
                    last = Some(error);
                }
            }
        }
        Err(last.context("There is nothing to draw the window with")?)
    }

    fn on(card: &Card, surface: wgpu::Surface<'static>, size: PhysicalSize<u32>) -> Result<Self> {
        let device = &card.graphics.device;
        let PhysicalSize { width, height } = size;
        let mut config = surface
            .get_default_config(&card.adapter, width.max(1), height.max(1))
            .context("The window cannot be drawn with this adapter")?;
        // Vello writes finished sRGB values; the window must not encode them
        // again.
        config.format = config.format.remove_srgb_suffix();
        config.view_formats.clear();
        config.present_mode = wgpu::PresentMode::AutoVsync;
        config.desired_maximum_frame_latency = 1;
        surface.configure(device, &config);
        Ok(Self {
            target: target(device, config.width, config.height),
            compositor: Compositor::new(device, config.format),
            graphics: card.graphics.clone(),
            surface,
            config,
        })
    }

    /// Let the device tell whether it was lost.
    pub(crate) fn check(&self) {
        let _ = self.graphics.device.poll(wgpu::PollType::Poll);
    }

    pub(crate) fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 || (width, height) == (self.config.width, self.config.height) {
            return;
        }
        (self.config.width, self.config.height) = (width, height);
        self.target = target(&self.graphics.device, width, height);
        self.surface.configure(&self.graphics.device, &self.config);
    }

    /// Show a scene over some textures. Returns whether it has to be tried
    /// again.
    pub(crate) fn present(&mut self, scene: &vello::Scene, layers: &[Layer]) -> Result<bool> {
        let (device, queue) = (&self.graphics.device, &self.graphics.queue);
        use wgpu::CurrentSurfaceTexture as Current;
        let (frame, stale) = match self.surface.get_current_texture() {
            Current::Success(frame) => (frame, false),
            Current::Suboptimal(frame) => (frame, true),
            Current::Lost => {
                self.graphics.lost.store(true, Ordering::Release);
                return Ok(true);
            }
            Current::Outdated => {
                self.surface.configure(device, &self.config);
                return Ok(true);
            }
            Current::Timeout => return Ok(true),
            // It is asked to draw again when it can be seen.
            Current::Occluded => return Ok(false),
            Current::Validation => anyhow::bail!("The window refused its configuration"),
        };
        self.graphics.renderer.borrow_mut().render_to_texture(
            device,
            queue,
            scene,
            &self.target,
            &RenderParams {
                base_color: Color::TRANSPARENT,
                width: self.config.width,
                height: self.config.height,
                antialiasing_method: AaConfig::Area,
            },
        )?;
        let mut encoder = device.create_command_encoder(&Default::default());
        let view = frame.texture.create_view(&Default::default());
        let window = (&view, self.config.width, self.config.height);
        self.compositor
            .compose(device, &mut encoder, layers, &self.target, window);
        queue.submit([encoder.finish()]);
        queue.present(frame);
        // Lets wgpu recycle finished resources. Never blocks.
        device.poll(wgpu::PollType::Poll)?;
        if stale {
            self.surface.configure(device, &self.config);
        }
        Ok(false)
    }
}

/// The compiler that comes with the program, if it does.
fn modern_compiler() -> Option<wgpu::Dx12Compiler> {
    let library = std::env::current_exe()
        .ok()?
        .with_file_name("dxcompiler.dll");
    library.is_file().then(|| wgpu::Dx12Compiler::DynamicDxc {
        dxc_path: library.to_string_lossy().into_owned(),
    })
}

fn target(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("window"),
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
        .create_view(&Default::default())
}
