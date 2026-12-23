//! The canvas on GPUI: it draws with a device of its own, into textures that
//! both devices share.

use std::{
    cell::RefCell,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use anyhow::{Context as _, Result, ensure};
pub use designer_gpu_bridge::{SharedCanvas as Target, SharedFrame as Frame};
use designer_render::effects::EffectPainter;
use gpui::{App, Bounds, ExternalFencePoint, ExternalTexture, Pixels, Task, Window};
use vello::{AaSupport, Renderer, RendererOptions, wgpu};

use crate::canvas::Gpu;

/// The renderer of the canvas, only its own.
pub type SharedRenderer = RefCell<Renderer>;

/// Whether the interface can use fonts that are not installed.
pub const FONTS_AT_RUN_TIME: bool = false;
/// Does nothing: this engine cannot name the fonts it is given.
pub fn register_font(_family: &str, _data: std::sync::Arc<[u8]>) {}

/// Whether files are being dragged over the window.
pub fn files_over(_window: &Window, cx: &App) -> bool {
    cx.has_active_drag()
}

/// Paint a frame in the window.
pub fn paint(window: &mut Window, bounds: Bounds<Pixels>, frame: Frame) {
    window.paint_external_texture(bounds, to_external(frame));
}

fn to_external(frame: Frame) -> ExternalTexture {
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

/// Create the device and compile the Vello shaders. This takes seconds on a
/// cold start, so it does not run on the interface thread.
pub fn prepare_gpu(_window: &Window, cx: &App) -> Task<Result<Gpu, String>> {
    cx.background_executor()
        .spawn(async { create_gpu().await.map_err(|error| format!("{error:#}")) })
}

async fn create_gpu() -> Result<Gpu> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::DX12,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
            apply_limit_buckets: false,
        })
        .await
        .context("No compatible Direct3D 12 adapter was found")?;
    let info = adapter.get_info();
    ensure!(
        info.device_type != wgpu::DeviceType::Cpu,
        "Only a software adapter is available"
    );
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor::default())
        .await
        .context("The GPU device could not be created")?;
    let lost = Arc::new(AtomicBool::new(false));
    device.set_device_lost_callback({
        let lost = lost.clone();
        move |_, _| lost.store(true, Ordering::Release)
    });
    // Every antialiasing mode costs a shader compilation; frames use one.
    let options = RendererOptions {
        antialiasing_support: AaSupport::area_only(),
        ..RendererOptions::default()
    };
    let renderer =
        Renderer::new(&device, options).context("The Vello renderer could not be created")?;
    Ok(Gpu {
        effects: EffectPainter::new(&device),
        device,
        queue,
        renderer: RefCell::new(renderer),
        lost,
        driver: format!("{} {}", info.driver, info.driver_info)
            .trim()
            .to_owned(),
        adapter: info.name,
    })
}
