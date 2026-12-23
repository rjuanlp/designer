//! Windows, the GPU and the events of the system, through winit and wgpu.

use std::{
    cell::RefCell,
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, ensure};
use vello::{AaConfig, AaSupport, RenderParams, Renderer, RendererOptions, peniko::Color, wgpu};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalPosition, LogicalSize, PhysicalSize},
    event::{ElementState, Ime, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{Key, ModifiersState, NamedKey},
    window::WindowId,
};

use crate::{
    App, AssetSource, ExternalPaths, Graphics, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollDelta,
    ScrollWheelEvent, Window, WindowBounds, WindowOptions,
    compositor::Compositor,
    events::DropEvent,
    point, px, size,
    task::Tasks,
    window::{Access, BuildRoot, Layer},
};

/// The program.
#[derive(Default)]
pub struct Application(Option<Box<dyn AssetSource>>);

impl Application {
    /// A program that has not begun.
    pub fn new() -> Self {
        Self::default()
    }

    /// Where the drawings that come with it are.
    pub fn with_assets(self, assets: impl AssetSource) -> Self {
        Self(Some(Box::new(assets)))
    }

    /// Run until it quits or its last window closes.
    pub fn run(self, start: impl FnOnce(&mut App) + 'static) {
        let mut builder = EventLoop::<Wake>::with_user_event();
        #[cfg(windows)]
        let proxy = {
            let proxy = Rc::new(std::cell::OnceCell::<EventLoopProxy<Wake>>::new());
            let wake = proxy.clone();
            designer_gpu_bridge::hear_characters(&mut builder, move |whole| {
                if let Some(wake) = wake.get() {
                    // Without a program to wake there is nothing to do.
                    let _ = wake.send_event(Wake::Write(whole));
                }
            });
            proxy
        };
        let event_loop = match builder.build() {
            Ok(event_loop) => event_loop,
            Err(error) => return log::error!("The system refused the program: {error}"),
        };
        let wake = event_loop.create_proxy();
        #[cfg(windows)]
        let _ = proxy.set(wake.clone());
        let (tasks, queue) = {
            let wake = wake.clone();
            // Without a program to wake there is nothing to do.
            Tasks::new(move || drop(wake.send_event(Wake::Tasks)))
        };
        let app = Rc::new(RefCell::new(App::new_app(tasks)));
        app.borrow_mut().this = Rc::downgrade(&app);
        if let Some(assets) = self.0 {
            app.borrow_mut().set_assets(assets);
        }
        let mut runner = Runner {
            app,
            queue,
            start: Some(Box::new(start)),
            hosts: Vec::new(),
            wake,
        };
        if let Err(error) = event_loop.run_app(&mut runner) {
            log::error!("The program ended with an error: {error}");
        }
    }
}

/// Something happened outside the event loop.
#[derive(Debug)]
enum Wake {
    /// Some work can go on.
    Tasks,
    /// It may change what the windows show.
    Refresh,
    /// A character that no key writes.
    Write(char),
}

type Start = Box<dyn FnOnce(&mut App)>;

struct Runner {
    app: Rc<RefCell<App>>,
    /// Work of this thread that can go on.
    queue: mpsc::Receiver<async_task::Runnable>,
    start: Option<Start>,
    hosts: Vec<Host>,
    wake: EventLoopProxy<Wake>,
}

/// How many times a lost graphics card is looked for, about one each second,
/// before drawing without it.
const PATIENCE: u32 = 10;

/// A window with what draws it.
struct Host {
    native: Arc<winit::window::Window>,
    /// Nothing while it cannot be made again after it was lost.
    gpu: Option<Gpu>,
    /// How many times in a row it could not be made again.
    failures: u32,
    id: u64,
    window: Rc<RefCell<Window>>,
    access: accesskit_winit::Adapter,
    modifiers: ModifiersState,
    pressed: Option<MouseButton>,
    /// Where the pointer was last, even if it left since.
    pointer: Point<Pixels>,
    takes_input: bool,
    /// Lines for each step of the wheel.
    wheel_lines: f32,
    /// The longest time between the presses of a double click.
    double_click: Duration,
    /// When and where the last press was, and which one of a series.
    last_press: Option<(Instant, Point<Pixels>, MouseButton)>,
    clicks: usize,
    /// Files that were dropped and nobody knows yet.
    dropped: Vec<PathBuf>,
}

struct Gpu {
    graphics: Graphics,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    target: wgpu::TextureView,
    compositor: Compositor,
}

impl Gpu {
    fn new(window: Arc<winit::window::Window>, software: bool) -> Result<Self> {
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
            match Self::with(window.clone(), backends, compiler, software) {
                Ok(gpu) => return Ok(gpu),
                Err(error) => {
                    log::warn!("The window cannot use {backends:?}: {error:#}");
                    last = Some(error);
                }
            }
        }
        Err(last.context("There is nothing to draw the window with")?)
    }

    fn with(
        window: Arc<winit::window::Window>,
        backends: wgpu::Backends,
        compiler: wgpu::Dx12Compiler,
        software: bool,
    ) -> Result<Self> {
        let PhysicalSize { width, height } = window.inner_size();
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
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))?;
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
        let mut config = surface
            .get_default_config(&adapter, width.max(1), height.max(1))
            .context("The window cannot be drawn with this adapter")?;
        // Vello writes finished sRGB values; the window must not encode them
        // again.
        config.format = config.format.remove_srgb_suffix();
        config.view_formats.clear();
        config.present_mode = wgpu::PresentMode::AutoVsync;
        config.desired_maximum_frame_latency = 1;
        surface.configure(&device, &config);
        let renderer = Renderer::new(
            &device,
            RendererOptions {
                antialiasing_support: AaSupport::area_only(),
                ..RendererOptions::default()
            },
        )?;
        Ok(Self {
            target: target(&device, config.width, config.height),
            compositor: Compositor::new(&device, config.format),
            graphics: Graphics {
                device,
                queue,
                lost,
                renderer: Rc::new(RefCell::new(renderer)),
                driver: format!("{} {}", info.driver, info.driver_info)
                    .trim()
                    .to_owned(),
                adapter: info.name,
            },
            surface,
            config,
        })
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 || (width, height) == (self.config.width, self.config.height) {
            return;
        }
        (self.config.width, self.config.height) = (width, height);
        self.target = target(&self.graphics.device, width, height);
        self.surface.configure(&self.graphics.device, &self.config);
    }

    /// Show a scene over some textures. Returns whether it has to be tried
    /// again.
    fn present(&mut self, scene: &vello::Scene, layers: &[Layer]) -> Result<bool> {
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

struct Reader(Arc<Mutex<Access>>);
impl accesskit::ActivationHandler for Reader {
    fn request_initial_tree(&mut self) -> Option<accesskit::TreeUpdate> {
        self.0.lock().ok()?.whole()
    }
}
struct Actor(Arc<Mutex<Access>>, EventLoopProxy<Wake>);
impl accesskit::ActionHandler for Actor {
    fn do_action(&mut self, request: accesskit::ActionRequest) {
        if let Ok(mut access) = self.0.lock() {
            access.act(request);
        }
        // Without a program to wake there is nothing to do.
        let _ = self.1.send_event(Wake::Refresh);
    }
}
struct Leaver;
impl accesskit::DeactivationHandler for Leaver {
    fn deactivate_accessibility(&mut self) {}
}

impl Host {
    fn open(
        event_loop: &ActiveEventLoop,
        options: WindowOptions,
        build: BuildRoot,
        app: &mut App,
        wake: EventLoopProxy<Wake>,
    ) -> Result<Self> {
        let mut attributes = winit::window::Window::default_attributes().with_visible(false);
        #[cfg(windows)]
        {
            use winit::platform::windows::{IconExtWindows as _, WindowAttributesExtWindows as _};
            // The icon of the program, if it has one.
            let icon = |side| winit::window::Icon::from_resource(1, Some(side)).ok();
            attributes = attributes
                .with_window_icon(icon(PhysicalSize::new(32, 32)))
                .with_taskbar_icon(icon(PhysicalSize::new(48, 48)));
        }
        if let Some(title) = options.titlebar.and_then(|bar| bar.title) {
            attributes = attributes.with_title(title.to_string());
        }
        if let Some(WindowBounds::Windowed(bounds)) = options.window_bounds {
            let size = LogicalSize::new(bounds.size.width.0, bounds.size.height.0);
            attributes = attributes.with_inner_size(size);
        }
        if let Some(least) = options.window_min_size {
            let size = LogicalSize::new(least.width.0, least.height.0);
            attributes = attributes.with_min_inner_size(size);
        }
        let native = Arc::new(event_loop.create_window(attributes)?);
        let scale = native.scale_factor() as f32;
        let inner = native.inner_size();
        if let Some(screen) = native.current_monitor() {
            let (outer, area, corner) = (native.outer_size(), screen.size(), screen.position());
            native.set_outer_position(winit::dpi::PhysicalPosition::new(
                corner.x + (area.width as i32 - outer.width as i32) / 2,
                corner.y + (area.height as i32 - outer.height as i32) / 2,
            ));
        }
        let viewport = size(
            px(inner.width as f32 / scale),
            px(inner.height as f32 / scale),
        );
        let mut window = Window::new(viewport, scale);
        let access = accesskit_winit::Adapter::with_direct_handlers(
            event_loop,
            &native,
            Reader(window.access.clone()),
            Actor(window.access.clone(), wake),
            Leaver,
        );
        let gpu = Gpu::new(native.clone(), true)?;
        window.graphics = Some(gpu.graphics.clone());
        window.dark = native.theme() == Some(winit::window::Theme::Dark);
        app.native = Some(Arc::downgrade(&native));
        let id = app.next_id();
        app.windows.push(id);
        let window = Rc::new(RefCell::new(window));
        {
            let shared = &mut *window.borrow_mut();
            shared.this = Rc::downgrade(&window);
            shared.root = Some(build(shared, app));
        }
        let mut host = Self {
            native,
            gpu: Some(gpu),
            failures: 0,
            id,
            window: window.clone(),
            access,
            modifiers: ModifiersState::empty(),
            pressed: None,
            pointer: Point::default(),
            takes_input: false,
            wheel_lines: wheel_lines(),
            double_click: double_click(),
            last_press: None,
            clicks: 0,
            dropped: Vec::new(),
        };
        // The first frame is ready before the window shows, so it never
        // appears empty.
        host.draw(&mut window.borrow_mut(), app);
        host.native.set_visible(true);
        Ok(host)
    }

    fn draw(&mut self, window: &mut Window, app: &mut App) {
        self.recover(window);
        let Some(gpu) = &mut self.gpu else {
            // What was on screen stays there until the next try.
            window.dirty = false;
            app.frame_at = Some(Instant::now() + Duration::from_secs(1));
            return;
        };
        window.draw(app);
        match gpu.present(&window.scene, &window.layers) {
            Ok(again) => window.dirty |= again,
            Err(error) => {
                log::error!("The window could not be drawn: {error:#}");
                // This is when it tells whether it was lost.
                let _ = gpu.graphics.device.poll(wgpu::PollType::Poll);
            }
        }
        // The next frame begins with another device.
        window.dirty |= gpu.graphics.is_lost();
        for update in window.access_updates.drain(..) {
            self.access.update_if_active(|| update);
        }
        let takes_input = window.takes_input();
        if takes_input != self.takes_input {
            self.takes_input = takes_input;
            self.native.set_ime_allowed(takes_input);
        }
        let caret = window.with_input(|input, window| input.caret(window, app));
        if let Some(caret) = caret.flatten() {
            // Lists of candidates go under the caret.
            self.native.set_ime_cursor_area(
                LogicalPosition::new(caret.origin.x.0, caret.origin.y.0),
                LogicalSize::new(caret.size.width.0.max(1.0), caret.size.height.0),
            );
        }
        self.show_cursor(window);
    }

    /// Begin again with another device if the one there was is lost, as when its
    /// driver is updated or stops answering.
    fn recover(&mut self, window: &mut Window) {
        if (self.gpu.as_ref()).is_some_and(|gpu| !gpu.graphics.is_lost()) {
            return;
        }
        // A window has room for one at a time.
        self.gpu = None;
        // The card can take some seconds to come back. Drawing with the
        // processor before that would leave the window slow for good.
        match Gpu::new(self.native.clone(), self.failures >= PATIENCE) {
            Ok(gpu) => {
                self.failures = 0;
                window.graphics = Some(gpu.graphics.clone());
                self.gpu = Some(gpu);
            }
            Err(error) => {
                self.failures += 1;
                log::error!("There is no graphics device now: {error:#}");
            }
        }
    }

    fn show_cursor(&self, window: &Window) {
        self.native
            .set_cursor(winit::window::CursorIcon::from(window.cursor()));
    }

    /// Do what was left for later, and ask for a frame if anything changed.
    fn settle(&mut self, app: &mut App) {
        let shared = self.window.clone();
        let window = &mut *shared.borrow_mut();
        self.drop_files(window, app);
        app.flush();
        while !app.later.is_empty() {
            for later in std::mem::take(&mut app.later) {
                later(window, app);
            }
            app.flush();
        }
        if let Some(title) = window.title.take() {
            self.native.set_title(&title);
        }
        if window.dirty {
            self.native.request_redraw();
        }
    }

    /// The system tells of each file apart, and does not say where they were
    /// dropped.
    fn drop_files(&mut self, window: &mut Window, app: &mut App) {
        if self.dropped.is_empty() {
            return;
        }
        let paths = ExternalPaths(std::mem::take(&mut self.dropped));
        #[cfg(windows)]
        if let (Some(at), Ok(corner)) = (
            designer_gpu_bridge::cursor_position(),
            self.native.inner_position(),
        ) {
            let side = |at: i32, corner: i32| px((at - corner) as f32 / window.scale);
            window.move_mouse(point(side(at.0, corner.x), side(at.1, corner.y)));
        }
        window.dispatch_mouse(&DropEvent(paths), app);
    }

    /// Which one of several quick presses in the same place this is.
    fn count_press(&mut self, button: MouseButton, at: Point<Pixels>) -> usize {
        let near = |a: Pixels, b: Pixels| (a - b).0.abs() <= 4.0;
        let again = self.last_press.is_some_and(|(when, place, last)| {
            last == button
                && when.elapsed() <= self.double_click
                && near(place.x, at.x)
                && near(place.y, at.y)
        });
        self.clicks = if again { self.clicks + 1 } else { 1 };
        self.last_press = Some((Instant::now(), at, button));
        self.clicks
    }

    fn keys(&self) -> Modifiers {
        Modifiers {
            control: self.modifiers.control_key(),
            alt: self.modifiers.alt_key(),
            shift: self.modifiers.shift_key(),
            platform: self.modifiers.super_key(),
        }
    }

    fn event(&mut self, event: WindowEvent, app: &mut App) {
        let shared = self.window.clone();
        let window = &mut *shared.borrow_mut();
        let (modifiers, scale) = (self.keys(), window.scale);
        match event {
            WindowEvent::RedrawRequested => self.draw(window, app),
            WindowEvent::Resized(PhysicalSize { width, height }) => {
                if let Some(gpu) = &mut self.gpu {
                    gpu.resize(width, height);
                }
                if width > 0 && height > 0 {
                    window.viewport = size(px(width as f32 / scale), px(height as f32 / scale));
                    if !self.native.is_maximized() {
                        window.restored = window.viewport;
                    }
                    // Right away, or the old frame would show stretched.
                    self.draw(window, app);
                }
            }
            WindowEvent::Moved(_) => {
                if let Ok(corner) = self.native.inner_position() {
                    window.origin = point(px(corner.x as f32 / scale), px(corner.y as f32 / scale));
                }
            }
            WindowEvent::ThemeChanged(theme) => {
                window.dark = theme == winit::window::Theme::Dark;
                window.dirty = true;
            }
            WindowEvent::DroppedFile(path) => self.dropped.push(path),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                window.scale = scale_factor as f32;
                window.dirty = true;
            }
            WindowEvent::Focused(active) => {
                window.active = active;
                window.dismiss_tip();
                window.dirty = true;
            }
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::CursorMoved { position, .. } => {
                let position = point(
                    px((position.x / f64::from(scale)) as f32),
                    px((position.y / f64::from(scale)) as f32),
                );
                self.pointer = position;
                window.move_mouse(position);
                window.follow_tip(app);
                let event = MouseMoveEvent {
                    position,
                    pressed_button: self.pressed,
                    modifiers,
                };
                window.dispatch_mouse(&event, app);
                self.show_cursor(window);
            }
            WindowEvent::CursorLeft { .. } if self.pressed.is_none() => {
                window.move_mouse(point(px(-1.0), px(-1.0)));
                window.follow_tip(app);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let button = match button {
                    winit::event::MouseButton::Left => MouseButton::Left,
                    winit::event::MouseButton::Right => MouseButton::Right,
                    winit::event::MouseButton::Middle => MouseButton::Middle,
                    _ => return,
                };
                // A late notice may say that the pointer left, but a button is
                // only pressed where it is.
                window.move_mouse(self.pointer);
                let position = window.mouse;
                if state == ElementState::Pressed {
                    self.pressed = Some(button);
                    window.dismiss_tip();
                    let click_count = self.count_press(button, position);
                    let event = MouseDownEvent {
                        button,
                        position,
                        modifiers,
                        click_count,
                    };
                    window.dispatch_mouse(&event, app);
                } else {
                    self.pressed = None;
                    let event = MouseUpEvent {
                        button,
                        position,
                        modifiers,
                        click_count: self.clicks,
                    };
                    window.dispatch_mouse(&event, app);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let delta = match delta {
                    MouseScrollDelta::LineDelta(x, y) => {
                        ScrollDelta::Lines(point(x * self.wheel_lines, y * self.wheel_lines))
                    }
                    MouseScrollDelta::PixelDelta(delta) => {
                        let delta = delta.to_logical::<f32>(f64::from(scale));
                        ScrollDelta::Pixels(point(px(delta.x), px(delta.y)))
                    }
                };
                // The system turns the wheel of the window under the pointer, so it
                // is here even if a late notice said that it left.
                window.move_mouse(self.pointer);
                window.dismiss_tip();
                let position = window.mouse;
                let event = ScrollWheelEvent {
                    position,
                    delta,
                    modifiers,
                };
                window.dispatch_mouse(&event, app);
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let text = event
                    .text
                    .as_deref()
                    .filter(|text| !text.is_empty() && !text.chars().any(char::is_control));
                // Text that no key writes, such as an emoji or a double accent,
                // has only itself for a name.
                let Some(key) = key_name(&event).or(text.map(str::to_owned)) else {
                    return;
                };
                let keystroke = Keystroke {
                    modifiers,
                    key,
                    key_char: text.map(str::to_owned),
                };
                if event.state == ElementState::Pressed {
                    window.dismiss_tip();
                    let event = KeyDownEvent {
                        keystroke,
                        is_held: event.repeat,
                    };
                    window.dispatch_key(&event, app);
                } else {
                    window.dispatch_key_up(&KeyUpEvent { keystroke }, app);
                }
            }
            WindowEvent::Ime(Ime::Preedit(text, caret)) => {
                window.with_input(|input, window| input.compose(&text, caret, window, app));
            }
            WindowEvent::Ime(Ime::Commit(text)) => {
                window.with_input(|input, window| input.write(&text, window, app));
            }
            _ => {}
        }
    }
}

/// The longest time between the presses of a double click, from the settings
/// of the system.
fn double_click() -> Duration {
    #[cfg(windows)]
    if let Some(time) = windows_registry::CURRENT_USER
        .open(r"Control Panel\Mouse")
        .and_then(|mouse| mouse.get_string("DoubleClickSpeed"))
        .ok()
        .and_then(|time| time.parse().ok())
    {
        return Duration::from_millis(time);
    }
    Duration::from_millis(500)
}

/// What the user chose in the settings of the system. The library that opens
/// the window counts steps and does not know it.
fn wheel_lines() -> f32 {
    #[cfg(windows)]
    if let Some(lines) = windows_registry::CURRENT_USER
        .open(r"Control Panel\Desktop")
        .and_then(|desktop| desktop.get_string("WheelScrollLines"))
        .ok()
        .and_then(|lines| lines.parse::<u32>().ok())
    {
        // The highest number means a whole page.
        return if lines > 100 { 20.0 } else { lines as f32 };
    }
    3.0
}

fn key_name(event: &winit::event::KeyEvent) -> Option<String> {
    use winit::platform::modifier_supplement::KeyEventExtModifierSupplement as _;
    Some(match event.key_without_modifiers() {
        Key::Character(text) => text.to_lowercase(),
        Key::Named(key) => match key {
            NamedKey::ArrowLeft => "left".into(),
            NamedKey::ArrowRight => "right".into(),
            NamedKey::ArrowUp => "up".into(),
            NamedKey::ArrowDown => "down".into(),
            NamedKey::Control | NamedKey::Shift | NamedKey::Alt | NamedKey::Super => return None,
            // The rest have the same names, such as `Enter` or `PageUp`.
            other => format!("{other:?}").to_lowercase(),
        },
        // Accents write with the next key.
        Key::Dead(_) | Key::Unidentified(_) => return None,
    })
}

impl Runner {
    fn settle(&mut self, event_loop: &ActiveEventLoop) {
        // Work that goes on may change something, and that may begin more
        // work. What remains after a while waits for the next turn.
        for _ in 0..16 {
            {
                let app = &mut *self.app.borrow_mut();
                app.flush();
                for (options, build) in std::mem::take(&mut app.opening) {
                    match Host::open(event_loop, options, build, app, self.wake.clone()) {
                        Ok(host) => self.hosts.push(host),
                        Err(error) => log::error!("The window could not open: {error:#}"),
                    }
                }
                if std::mem::take(&mut app.notified) {
                    for host in &self.hosts {
                        host.window.borrow_mut().dirty = true;
                    }
                }
                for host in &mut self.hosts {
                    host.settle(app);
                }
            }
            // Nothing is borrowed now, so that they can use the program.
            let ready: Vec<_> = self.queue.try_iter().collect();
            let idle = ready.is_empty();
            for runnable in ready {
                runnable.run();
            }
            if idle && !self.app.borrow().notified {
                break;
            }
        }
        let app = &mut *self.app.borrow_mut();
        let closed: Vec<_> = self
            .hosts
            .extract_if(.., |host| host.window.borrow().removed)
            .collect();
        for host in closed {
            let id = host.id;
            drop(host);
            app.window_closed(id);
        }
        if app.quitting || self.hosts.is_empty() {
            event_loop.exit();
        }
    }

    fn refresh(&self) {
        for host in &self.hosts {
            host.window.borrow_mut().dirty = true;
        }
    }
}

impl ApplicationHandler<Wake> for Runner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(start) = self.start.take() {
            start(&mut self.app.borrow_mut());
            self.settle(event_loop);
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, wake: Wake) {
        if let Wake::Refresh = wake {
            for host in &self.hosts {
                host.window.borrow_mut().follow_answer();
            }
            self.refresh();
        }
        if let Wake::Write(text) = wake {
            let app = &mut *self.app.borrow_mut();
            for host in &self.hosts {
                let window = &mut *host.window.borrow_mut();
                if window.active {
                    window.dismiss_tip();
                    let text = text.to_string();
                    let keystroke = Keystroke {
                        modifiers: Modifiers::default(),
                        key: text.clone(),
                        key_char: Some(text),
                    };
                    let event = KeyDownEvent {
                        keystroke,
                        is_held: false,
                    };
                    window.dispatch_key(&event, app);
                }
            }
        }
        self.settle(event_loop);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if let Some(host) = self.hosts.iter_mut().find(|host| host.native.id() == id) {
            let app = &mut *self.app.borrow_mut();
            host.access.process_event(&host.native, &event);
            if matches!(event, WindowEvent::CloseRequested) {
                let window = &mut *host.window.borrow_mut();
                // A question that is open has to be answered before.
                window.removed = window.prompt.is_none() && window.closes(app);
            } else {
                host.event(event, app);
            }
        }
        self.settle(event_loop);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let (timer, frame) = {
            let app = &mut *self.app.borrow_mut();
            let due = app.frame_at.take_if(|at| *at <= Instant::now());
            if due.is_some() {
                self.refresh();
            }
            (app.tasks.wake_due(), app.frame_at)
        };
        self.settle(event_loop);
        event_loop.set_control_flow(match timer.into_iter().chain(frame).min() {
            Some(at) => ControlFlow::WaitUntil(at),
            None => ControlFlow::Wait,
        });
    }
}
