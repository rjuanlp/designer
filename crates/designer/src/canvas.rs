//! Renders a document page with Vello into textures for the interface engine.
//!
//! Rendering is on demand: a frame is produced only when the content
//! generation, the view or the target size changes. Otherwise the latest
//! frame is painted again.
//!
//! The view is fitted to the page content once and then kept, so the content
//! does not jump while it is being edited.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use anyhow::{Context as _, Result};
use designer_core::{Page, PageId};
use designer_render::document::CanvasOverlay;
use designer_render::document::{
    DrawItem, ViewTransform, content_bounds, draw_overlay, fit_view, items_scene,
};
use designer_render::effects::{EffectPainter, Tools};
use designer_render::visible::visible_items;
use vello::{AaConfig, RenderParams, peniko::Color, wgpu};

use crate::{
    benchmark::Recorder,
    canvas_layers::{Layers, MIN_ITEMS},
    engine::{Frame, SharedRenderer, Target},
    theme::metrics,
};

/// Old canvases are kept for this many frame requests after a resize, so
/// frames already handed to the compositor can still be opened.
const RETIRED_CANVAS_REQUESTS: u32 = 8;

/// The GPU device and the Vello renderer built on it.
pub struct Gpu {
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pub(crate) renderer: SharedRenderer,
    /// Whether the device stopped working and everything has to be made again.
    pub(crate) lost: Arc<AtomicBool>,
    pub(crate) effects: EffectPainter,
    pub(crate) adapter: String,
    pub(crate) driver: String,
}

/// Smallest zoom: 5%.
pub const MIN_ZOOM: f64 = 0.05;
/// Largest zoom: 6400%.
pub const MAX_ZOOM: f64 = 64.0;

/// Everything that determines the pixels of a frame.
#[derive(Clone, Copy, PartialEq, Eq)]
struct FrameKey {
    page: PageId,
    generation: u64,
    view_epoch: u64,
    view_revision: u64,
    width: u32,
    height: u32,
}

/// What the canvas element should do after asking for a frame.
pub struct CanvasFrame {
    /// The frame to paint, if any exists yet.
    pub frame: Option<Frame>,
    /// The requested content could not be rendered yet because the compositor
    /// has not released a target; ask again on the next frame.
    pub retry: bool,
}

/// The canvas goes on while pictures are read.
fn new_context() -> designer_render::RenderContext {
    let mut context = designer_render::RenderContext::default();
    context.read_pictures_in_background();
    context
}

/// Owns the GPU device, the Vello renderer and the shared targets.
pub struct CanvasHost {
    render_context: designer_render::RenderContext,
    /// `None` until [`Self::set_gpu`] delivers the outcome of [`crate::engine::prepare_gpu`].
    gpu: Option<Result<Gpu, String>>,
    canvas: Option<Target>,
    retired: Vec<(Target, u32)>,
    rendered: Option<FrameKey>,
    /// What the last frame of a large page showed, and where.
    shown: Option<(PageId, ViewTransform, Vec<DrawItem>)>,
    /// Textures that make dragging in large pages faster, while one goes on.
    layers: Option<Layers>,
    overlay: Option<CanvasOverlay>,
    view: Option<(u64, PageId, ViewTransform)>,
    placement: Option<Placement>,
    /// What is covered at each side of the canvas, in logical pixels: left,
    /// top, right and bottom.
    stage: [f32; 4],
    /// Whether the content has to stay where it is in the window when the
    /// canvas moves.
    hold: bool,
    /// Changes whenever the view is zoomed, panned or fitted by the user.
    view_revision: u64,
    /// Frame measurements while the hardware benchmark runs.
    benchmark: Option<Recorder>,
    /// The view the benchmark pans around.
    benchmark_base: Option<ViewTransform>,
    /// Pixels per unit the benchmark is run with, if not those that fit.
    benchmark_zoom: Option<f64>,
}

/// The zoom and position of a document that is not on the canvas.
#[derive(Default)]
pub struct View(Option<(u64, PageId, ViewTransform)>);

/// Where the canvas element is in the window.
#[derive(Clone, Copy)]
struct Placement {
    /// Left edge in logical window pixels.
    x: f32,
    /// Top edge in logical window pixels.
    y: f32,
    /// Physical pixels per logical pixel.
    scale: f32,
    /// Size of the canvas in physical pixels.
    width: u32,
    /// Size of the canvas in physical pixels.
    height: u32,
}

impl CanvasHost {
    /// Create the GPU device. A failure is kept and reported through
    /// [`Self::error`] instead of stopping the application.
    pub fn new() -> Self {
        Self {
            render_context: new_context(),
            gpu: None,
            canvas: None,
            retired: Vec::new(),
            rendered: None,
            shown: None,
            layers: None,
            overlay: None,
            view: None,
            placement: None,
            stage: [0.0; 4],
            hold: false,
            view_revision: 0,
            benchmark: None,
            benchmark_base: None,
            benchmark_zoom: None,
        }
    }

    /// Start rendering with a prepared GPU, or keep the reason it failed.
    pub fn set_gpu(&mut self, gpu: Result<Gpu, String>) {
        self.gpu = Some(gpu);
    }

    /// Whether the GPU is still being prepared.
    pub fn preparing(&self) -> bool {
        self.gpu.is_none()
    }

    /// Let go of a device that stopped working, as when its driver is updated.
    /// Returns whether another one has to be prepared.
    pub fn forget_lost_gpu(&mut self) -> bool {
        let lost = self.is_lost();
        if lost {
            self.gpu = None;
            self.canvas = None;
            self.retired.clear();
            self.layers = None;
            self.rendered = None;
            // It keeps textures too.
            self.render_context = new_context();
        }
        lost
    }

    fn is_lost(&self) -> bool {
        (self.ready()).is_some_and(|gpu| gpu.lost.load(Ordering::Acquire))
    }

    fn ready(&self) -> Option<&Gpu> {
        self.gpu.as_ref()?.as_ref().ok()
    }

    /// Record where the canvas element was painted, for [`Self::page_point`].
    pub fn set_placement(&mut self, x: f32, y: f32, scale: f32, width: u32, height: u32) {
        if std::mem::take(&mut self.hold)
            && let Some(before) = self.placement
        {
            self.pan(before.x - x, before.y - y);
        }
        self.placement = Some(Placement {
            x,
            y,
            scale,
            width,
            height,
        });
    }

    /// Leave the content where it is in the window the next time the canvas is
    /// placed.
    pub fn hold_in_window(&mut self) {
        self.hold = true;
    }

    /// Say what is covered at each side of the canvas, in logical pixels, so
    /// that what is fitted or zoomed is in the part that is seen.
    pub fn set_stage(&mut self, covered: [f32; 4]) {
        self.stage = covered;
    }

    /// The page point under a position in logical window pixels, once the
    /// canvas has been painted.
    pub fn page_point(&self, window_x: f32, window_y: f32) -> Option<(f64, f64)> {
        let (placement, (_, _, view)) = (self.placement?, self.view?);
        Some(view.to_page(
            f64::from((window_x - placement.x) * placement.scale),
            f64::from((window_y - placement.y) * placement.scale),
        ))
    }

    /// The position in logical window pixels of a page point, once the
    /// canvas has been painted. The inverse of [`Self::page_point`].
    pub fn window_point(&self, page_x: f64, page_y: f64) -> Option<(f32, f32)> {
        let (placement, (_, _, view)) = (self.placement?, self.view?);
        let (x, y) = view.to_screen(page_x, page_y);
        Some((
            placement.x + x as f32 / placement.scale,
            placement.y + y as f32 / placement.scale,
        ))
    }

    /// The page area currently visible on the canvas, once it has been painted.
    pub fn visible_page_rect(&self) -> Option<designer_core::Rect> {
        let (placement, (_, _, view)) = (self.placement?, self.view?);
        let (left, top) = view.to_page(0.0, 0.0);
        let (right, bottom) = view.to_page(f64::from(placement.width), f64::from(placement.height));
        Some(designer_core::Rect::new(
            left,
            top,
            right - left,
            bottom - top,
        ))
    }

    /// Current zoom, where 1.0 shows one document unit per logical pixel.
    pub fn zoom(&self) -> Option<f64> {
        let (placement, (_, _, view)) = (self.placement?, self.view?);
        Some(view.scale / f64::from(placement.scale))
    }

    /// Multiply the zoom, keeping the page point under a position in logical
    /// window pixels where it is. Without a position the canvas center stays.
    pub fn zoom_by(&mut self, factor: f64, position: Option<(f32, f32)>) -> bool {
        let Some(zoom) = self.zoom() else {
            return false;
        };
        self.zoom_to(zoom * factor, position)
    }

    /// Set the zoom; see [`Self::zoom_by`] for the fixed point.
    pub fn zoom_to(&mut self, zoom: f64, position: Option<(f32, f32)>) -> bool {
        let (Some(placement), Some((epoch, page, mut view))) = (self.placement, self.view) else {
            return false;
        };
        if !zoom.is_finite() {
            return false;
        }
        let dpi = f64::from(placement.scale);
        let (x, y) = match position {
            Some((x, y)) => (
                f64::from(x - placement.x) * dpi,
                f64::from(y - placement.y) * dpi,
            ),
            None => (
                (f64::from(placement.width) + f64::from(self.stage[0] - self.stage[2]) * dpi) / 2.0,
                (f64::from(placement.height) + f64::from(self.stage[1] - self.stage[3]) * dpi)
                    / 2.0,
            ),
        };
        let before = view;
        view.zoom_about(zoom.clamp(MIN_ZOOM, MAX_ZOOM) * dpi, x, y);
        self.set_view(epoch, page, view, before)
    }

    /// Move the view by a distance in logical pixels.
    pub fn pan(&mut self, dx: f32, dy: f32) -> bool {
        let (Some(placement), Some((epoch, page, mut view))) = (self.placement, self.view) else {
            return false;
        };
        let before = view;
        view.offset_x += f64::from(dx * placement.scale);
        view.offset_y += f64::from(dy * placement.scale);
        self.set_view(epoch, page, view, before)
    }

    /// Fit the page content in the canvas. Before the first frame there is
    /// no canvas size yet and the first frame fits by itself.
    pub fn fit(&mut self, page: &Page) {
        let (Some(placement), Some((epoch, _, _))) = (self.placement, self.view) else {
            return;
        };
        let covered = self.stage.map(|side| side * placement.scale);
        let view = fitted_view(page, placement.width, placement.height, covered);
        self.view = Some((epoch, page.id, view));
        self.view_revision += 1;
    }

    fn set_view(
        &mut self,
        epoch: u64,
        page: PageId,
        view: ViewTransform,
        before: ViewTransform,
    ) -> bool {
        let usable = [view.scale, view.offset_x, view.offset_y]
            .iter()
            .all(|value| value.is_finite());
        if !usable || view == before {
            return false;
        }
        self.view = Some((epoch, page, view));
        self.view_revision += 1;
        true
    }

    /// Exchange the view with the one of another document. Nothing drawn for
    /// this one is used for the other: their pages may have the same number.
    pub fn exchange_view(&mut self, other: &mut View) {
        std::mem::swap(&mut self.view, &mut other.0);
        self.view_revision += 1;
        self.rendered = None;
        self.shown = None;
        if let Some(layers) = &mut self.layers {
            layers.clear();
        }
    }

    /// What draws, for work done apart from the window.
    pub fn device(&self) -> Option<(wgpu::Device, wgpu::Queue)> {
        let gpu = self.ready()?;
        Some((gpu.device.clone(), gpu.queue.clone()))
    }

    /// Name of the adapter used for rendering.
    pub fn adapter(&self) -> Option<&str> {
        self.ready().map(|gpu| gpu.adapter.as_str())
    }

    /// Driver name and version of the adapter used for rendering.
    pub fn driver(&self) -> Option<&str> {
        self.ready().map(|gpu| gpu.driver.as_str())
    }

    /// Start measuring frames for the hardware benchmark: from now on every
    /// frame pans the view slightly, so every frame is rendered again.
    pub fn start_benchmark(&mut self, frames: u32, zoom: Option<f64>) {
        self.benchmark_zoom = zoom.map(|percent| percent / 100.0);
        self.benchmark = Some(Recorder::new(frames));
        self.benchmark_base = None;
    }

    /// The benchmark measurements, for recording interface work. Frames shown
    /// while the GPU is being prepared do not count.
    pub fn benchmark_mut(&mut self) -> Option<&mut Recorder> {
        if self.preparing() {
            return None;
        }
        self.benchmark.as_mut()
    }

    /// The benchmark measurements, while or after it runs.
    pub fn benchmark(&self) -> Option<&Recorder> {
        self.benchmark.as_ref()
    }

    /// Move the view for the next benchmark frame.
    fn advance_benchmark(&mut self) {
        let Some(recorder) = self.benchmark.as_mut().filter(|r| !r.finished()) else {
            return;
        };
        let Some((epoch, page, view)) = self.view else {
            return;
        };
        let base = *self.benchmark_base.get_or_insert_with(|| {
            let mut view = view;
            if let (Some(zoom), Some(canvas)) = (self.benchmark_zoom, &self.canvas) {
                let middle = |side: u32| f64::from(side) / 2.0;
                view.zoom_about(zoom, middle(canvas.width()), middle(canvas.height()));
            }
            view
        });
        let mut view = base;
        view.offset_x += recorder.next_offset();
        self.view = Some((epoch, page, view));
        self.view_revision += 1;
    }

    /// Why the canvas cannot render, if it cannot.
    pub fn error(&self) -> Option<&str> {
        self.gpu.as_ref()?.as_ref().err().map(String::as_str)
    }

    /// Get the frame for a page at a physical size, rendering it if needed.
    ///
    /// `generation` must change whenever the page content or the selection
    /// changes. `view_epoch` must change when the view should be fitted to
    /// the content again, as after opening a document.
    ///
    /// `changing` tells that a gesture is changing the page, so more frames
    /// like this one are coming.
    ///
    /// There is no frame while the GPU is being prepared.
    ///
    /// An error disables the canvas; it is then reported by [`Self::error`].
    #[allow(clippy::too_many_arguments)]
    pub fn frame(
        &mut self,
        page: &Page,
        assets: &std::collections::BTreeMap<designer_core::AssetId, designer_core::ImageAsset>,
        overlay: &CanvasOverlay,
        changing: bool,
        generation: u64,
        view_epoch: u64,
        width: u32,
        height: u32,
    ) -> Result<CanvasFrame> {
        if self.preparing() {
            return Ok(CanvasFrame {
                frame: None,
                retry: false,
            });
        }
        let began = std::time::Instant::now();
        self.advance_benchmark();
        let result = self.frame_inner(
            page, assets, overlay, changing, generation, view_epoch, width, height,
        );
        if let (Some(recorder), Ok(frame)) = (self.benchmark.as_mut(), &result) {
            recorder.record(began, began.elapsed(), frame.retry, (width, height));
        }
        if self.is_lost() {
            // Not a failure to keep: the next frame has another device.
            return Ok(CanvasFrame {
                frame: None,
                retry: true,
            });
        }
        if let Err(error) = &result {
            self.gpu = Some(Err(format!("{error:#}")));
            self.canvas = None;
            self.layers = None;
            self.rendered = None;
        }
        result
    }

    #[allow(clippy::too_many_arguments)]
    fn frame_inner(
        &mut self,
        page: &Page,
        assets: &std::collections::BTreeMap<designer_core::AssetId, designer_core::ImageAsset>,
        overlay: &CanvasOverlay,
        changing: bool,
        generation: u64,
        view_epoch: u64,
        width: u32,
        height: u32,
    ) -> Result<CanvasFrame> {
        if self.overlay.as_ref() != Some(overlay) {
            self.rendered = None;
            self.overlay = Some(overlay.clone());
        }
        let gpu = match &mut self.gpu {
            Some(Ok(gpu)) => gpu,
            Some(Err(message)) => anyhow::bail!("{message}"),
            None => anyhow::bail!("The GPU is not ready"),
        };
        self.retired.retain_mut(|(_, requests_left)| {
            *requests_left = requests_left.saturating_sub(1);
            *requests_left > 0
        });
        let stale = self
            .canvas
            .as_ref()
            .is_some_and(|canvas| canvas.width() != width || canvas.height() != height);
        if stale && let Some(old) = self.canvas.take() {
            self.retired.push((old, RETIRED_CANVAS_REQUESTS));
            self.rendered = None;
        }
        if self.canvas.is_none() {
            self.canvas = Some(Target::new(&gpu.device, width, height)?);
        }
        let canvas = self.canvas.as_mut().context("Shared canvas missing")?;

        // Pictures that were missing have been read.
        if self.render_context.has_news() {
            self.rendered = None;
            self.shown = None;
            if let Some(layers) = &mut self.layers {
                layers.clear();
            }
        }
        let key = FrameKey {
            page: page.id,
            generation,
            view_epoch,
            view_revision: self.view_revision,
            width,
            height,
        };
        if self.rendered == Some(key)
            && let Some(frame) = canvas.latest()
        {
            return Ok(CanvasFrame {
                frame: Some(frame),
                retry: self.render_context.is_waiting(),
            });
        }

        let view = match self.view {
            Some((epoch, id, view)) if epoch == view_epoch && id == page.id => view,
            _ => {
                let scale = self.placement.map_or(1.0, |placement| placement.scale);
                let covered = self.stage.map(|side| side * scale);
                let view = fitted_view(page, width, height, covered);
                self.view = Some((view_epoch, page.id, view));
                view
            }
        };
        if !canvas.can_render() {
            return Ok(CanvasFrame {
                frame: canvas.latest(),
                retry: true,
            });
        }
        let context = &mut self.render_context;
        context.start_frame();
        let items = visible_items(page, view, (width, height));
        let large = items.len() >= MIN_ITEMS;
        gpu.effects.prepare(
            &mut Tools {
                device: &gpu.device,
                queue: &gpu.queue,
                renderer: &mut gpu.renderer.borrow_mut(),
                assets,
            },
            &items,
            view,
            (width, height),
            context,
        )?;
        let mut layered = false;
        if large
            && changing
            && let Some((_, _, before)) = self
                .shown
                .as_ref()
                .filter(|(id, shown, _)| *id == page.id && *shown == view)
        {
            if (self.layers.as_ref()).is_none_or(|layers| layers.size() != (width, height)) {
                self.layers = Some(Layers::new(&gpu.device, width, height));
            }
            if let Some(layers) = &mut self.layers {
                let gpu = (&gpu.device, &gpu.queue, &mut *gpu.renderer.borrow_mut());
                layered = layers.draw(gpu, page, &items, before, view, overlay, assets, context)?;
            }
        } else if let Some(layers) = &mut self.layers {
            layers.clear();
        }
        let scene = (!layered).then(|| {
            let mut scene = items_scene(&items, view, (width, height), assets, context);
            draw_overlay(&mut scene, page, view, overlay);
            scene
        });
        self.shown = large.then_some((page.id, view, items));
        let background = page.background;
        let params = RenderParams {
            base_color: Color::from_rgba8(background.r, background.g, background.b, background.a),
            width,
            height,
            antialiasing_method: AaConfig::Area,
        };
        let (device, queue, renderer) = (&gpu.device, &gpu.queue, &gpu.renderer);
        let layers = &self.layers;
        let frame = canvas.render(queue, |view| match (&scene, layers) {
            (Some(scene), _) => renderer
                .borrow_mut()
                .render_to_texture(device, queue, scene, view, &params)
                .map_err(Into::into),
            (None, Some(layers)) => {
                layers.compose(device, queue, view);
                Ok(())
            }
            (None, None) => Err("The canvas layers are missing".into()),
        })?;
        // Lets wgpu recycle finished resources. Never blocks.
        gpu.device.poll(wgpu::PollType::Poll)?;
        Ok(match frame {
            Some(frame) => {
                self.rendered = Some(key);
                CanvasFrame {
                    frame: Some(frame),
                    retry: self.render_context.is_waiting(),
                }
            }
            None => CanvasFrame {
                frame: canvas.latest(),
                retry: true,
            },
        })
    }
}

/// The view that shows all the content of a page in a canvas of a physical
/// size.
fn fitted_view(page: &Page, width: u32, height: u32, covered: [f32; 4]) -> ViewTransform {
    let [left, top, right, bottom] = covered.map(f64::from);
    let mut view = content_bounds(page)
        .map(|bounds| {
            fit_view(
                bounds,
                (f64::from(width) - left - right).max(1.0),
                (f64::from(height) - top - bottom).max(1.0),
                metrics::CANVAS_MARGIN,
            )
        })
        // An empty page starts with its origin inside the margin.
        .unwrap_or(ViewTransform {
            scale: 1.0,
            offset_x: metrics::CANVAS_MARGIN,
            offset_y: metrics::CANVAS_MARGIN,
        });
    view.offset_x += left;
    view.offset_y += top;
    view
}
