//! Takes a page or a layer out of the program: PNG drawn by the same code as
//! the canvas, and SVG written from the same display list.

use std::{collections::BTreeMap, fmt, time::Duration};

use designer_core::{
    AssetId, Color, Document, ExportFormat, ExportOrder, ImageAsset, NodeId, NodeKind, Page,
    Placement, Rect,
};
use vello::{AaConfig, RenderParams, Renderer, RendererOptions, peniko, wgpu};

use crate::{
    RenderContext,
    document::{DrawItem, Shape, ViewTransform, collect, items_scene},
    effects::{EffectPainter, Tools, common, painted, union},
    pdf::{Draw, Sheet, Sheets},
    svg::{Layers, Writer},
};

/// Pictures of a document.
pub type Assets = BTreeMap<AssetId, ImageAsset>;

/// Longest side of an exported picture, in pixels.
pub const MAX_SIDE: u32 = 16_384;
/// The picture is drawn in squares of this side, so that a large one takes no
/// more graphics memory than a screen.
const TILE: u32 = 1024;

/// Longest side of a picture that is not for a file, unless its scale is said.
/// Whoever looks at it sees no more.
const ANSWER_SIDE: u32 = 2_000;

/// What a file cannot have just as it is on the canvas.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Note {
    /// The text needs these fonts where it is opened.
    NeedsFonts(Vec<String>),
    /// Letters with their own colors, as emoji, stay as text.
    ColoredLetters,
    /// Gradients that SVG lacks are small pictures.
    PictureGradient,
    /// Shadows and blurs are filters, which some programs draw their own way.
    Filters,
    /// Shadows and blurs are pictures in a PDF.
    SoftPictures,
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NeedsFonts(fonts) => {
                write!(f, "text needs these fonts installed: {}", fonts.join(", "))
            }
            Self::ColoredLetters => f.write_str("letters with their own colors stay as text"),
            Self::PictureGradient => {
                f.write_str("angular and free gradients are pictures, as SVG has none")
            }
            Self::Filters => f.write_str(
                "shadows and blurs are SVG filters; some programs draw them differently",
            ),
            Self::SoftPictures => f.write_str("shadows and blurs are pictures in the PDF"),
        }
    }
}

/// What is taken out: a page with its background, or a layer alone with what
/// it holds.
pub struct Subject {
    pub(crate) items: Vec<DrawItem>,
    /// The part of the page it takes.
    pub(crate) area: Rect,
    pub(crate) background: Option<Color>,
    pub(crate) layers: Layers,
}

impl Subject {
    /// `None` when it shows nothing.
    pub fn new(page: &Page, layer: Option<NodeId>, context: &mut RenderContext) -> Option<Self> {
        let background = layer.is_none().then_some(page.background);
        let (items, corner) = drawn_items(page, layer, background)?;
        let area = (items.iter())
            .filter_map(|item| inked(item, context))
            .reduce(union)?;
        Some(Self {
            layers: Layers::new(page, layer),
            items,
            area: whole(area, corner),
            background,
        })
    }

    /// A layer as a sheet of paper: a frame is just its box, and what sticks
    /// out of it, as its shadow, is left out.
    pub fn sheet(page: &Page, layer: NodeId, context: &mut RenderContext) -> Option<Self> {
        let node = page.node(layer)?;
        let placement = page.placement(layer)?;
        let place = placement.area;
        if !matches!(node.kind, NodeKind::Frame { .. }) || place.width <= 0.0 || place.height <= 0.0
        {
            return Self::new(page, Some(layer), context);
        }
        let mut sheet = Self::in_area(page, Some(layer), place, None);
        // Paper is straight, however turned the frame is on the canvas.
        let straight = placement.turn().undo();
        sheet.items = (sheet.items.into_iter())
            .map(|item| item.turned(&straight))
            .collect();
        sheet.items.retain(|item| {
            let falls = matches!(&item.shape, Shape::BoxShadow { place, .. }
                if *place != crate::document::ShadowPlace::Inside);
            item.node != layer || !falls
        });
        Some(sheet)
    }

    /// Several layers together where they are, with `margin` around them.
    /// `None` when they show nothing.
    pub fn together(
        page: &Page,
        layers: &[NodeId],
        background: Option<Color>,
        margin: f64,
        context: &mut RenderContext,
    ) -> Option<Self> {
        let mut items = Vec::new();
        for layer in layers {
            items.extend(drawn_items(page, Some(*layer), background)?.0);
        }
        let area = crate::pdf::around(items.iter().filter_map(|item| inked(item, context)))?;
        Some(Self {
            layers: Layers::default(),
            items,
            area: designer_core::effects::grown(whole(area, None), margin),
            background,
        })
    }

    /// One of its items, in a part of the page.
    pub(crate) fn only(&self, item: DrawItem, area: Rect) -> Self {
        Self {
            items: vec![item],
            area,
            background: None,
            layers: Layers::default(),
        }
    }

    /// What shows in a part of the page, whatever its layers take.
    pub(crate) fn in_area(
        page: &Page,
        layer: Option<NodeId>,
        area: Rect,
        background: Option<Color>,
    ) -> Self {
        let (items, _) = drawn_items(page, layer, background).unwrap_or_default();
        Self {
            layers: Layers::new(page, layer),
            items,
            area,
            background,
        }
    }

    /// The part of the page it takes.
    pub fn area(&self) -> Rect {
        self.area
    }

    /// Whether it has shadows or blurs, which a PDF has as pictures.
    pub fn has_blurs(&self) -> bool {
        self.items.iter().any(|item| match &item.shape {
            Shape::BoxShadow { deviation, .. } => *deviation > 0.0,
            shape => matches!(shape, Shape::Effect { .. }),
        })
    }

    /// Width and height in units of the document.
    pub fn size(&self) -> (f64, f64) {
        (self.area.width, self.area.height)
    }

    /// Width and height in pixels at a scale.
    pub fn pixels(&self, scale: f64) -> (u32, u32) {
        let side = |length: f64| ((length * scale - 1e-6).ceil() as u32).max(1);
        (side(self.area.width), side(self.area.height))
    }

    /// The largest scale up to `wanted` that keeps both sides within `side`
    /// pixels.
    pub fn scale_within(&self, wanted: f64, side: u32) -> f64 {
        wanted.min(f64::from(side) / self.area.width.max(self.area.height))
    }

    /// Write it as SVG.
    pub fn svg(
        &self,
        assets: &Assets,
        editable_text: bool,
        context: &mut RenderContext,
    ) -> (String, Vec<Note>) {
        Writer::new(self, assets, editable_text, context).write()
    }

    /// What an SVG of it could not have just as it is on the canvas.
    pub fn svg_notes(&self, editable_text: bool, context: &mut RenderContext) -> Vec<Note> {
        // Its pictures are many bytes and change none of this.
        self.svg(&Assets::new(), editable_text, context).1
    }
}

/// What a page or a layer draws, and where the layer is.
fn drawn_items(
    page: &Page,
    layer: Option<NodeId>,
    background: Option<Color>,
) -> Option<(Vec<DrawItem>, Option<Rect>)> {
    let mut items = Vec::new();
    let clips = &mut Vec::new();
    let Some(id) = layer else {
        for node in &page.nodes {
            collect(
                node,
                Placement::PAGE,
                1.0,
                background,
                None,
                clips,
                &mut items,
            );
        }
        return Some((items, None));
    };
    let node = page.node(id)?;
    let place = page.placement(id)?;
    let parent = place.parent_of(node);
    collect(node, parent, 1.0, background, None, clips, &mut items);
    // Pixels cannot follow the edges of a turned layer.
    Some((items, (place.angle == 0.0).then_some(place.area)))
}

/// The part of the page that a page or a layer marks.
pub(crate) fn drawn_area(
    page: &Page,
    layer: Option<NodeId>,
    context: &mut RenderContext,
) -> Option<Rect> {
    let (items, corner) = drawn_items(page, layer, None)?;
    let area = (items.iter())
        .filter_map(|item| inked(item, context))
        .reduce(union)?;
    Some(whole(area, corner))
}

/// The part of the page an item marks. Unlike [`painted`], it is exact.
fn inked(item: &DrawItem, context: &mut RenderContext) -> Option<Rect> {
    let Shape::Text { content, style } = &item.shape else {
        let plain = matches!(
            item.shape,
            Shape::Rectangle { .. } | Shape::Image { .. } | Shape::Ellipse | Shape::Path(_)
        );
        if item.turn.is_none() || !plain {
            return painted(item);
        }
        // The rectangle around a turned one is larger than what is in it.
        let line = item.stroke_width.unwrap_or(0.0) / 2.0;
        let ink = if matches!(item.shape, Shape::Ellipse) {
            let half = (item.bounds.width / 2.0, item.bounds.height / 2.0);
            let (a, b) = (
                item.turn.along((half.0, 0.0)),
                item.turn.along((0.0, half.1)),
            );
            let (x, y) = item.turn.apply(item.bounds.center());
            let (across, down) = (a.0.hypot(b.0), a.1.hypot(b.1));
            Rect::new(x - across, y - down, across * 2.0, down * 2.0)
        } else {
            let path = crate::document::outline(&item.shape, item.bounds);
            bounding(&crate::document::turned(item.turn, path))
        };
        return crate::effects::clipped(designer_core::effects::grown(ink, line), &item.clips);
    };
    // Letters may stick out of their box.
    let ink = crate::text::outlines(context, content, style, item.bounds)
        .filter(|path| !path.is_empty())
        .map(|path| bounding(&path));
    let area = ink.map_or(item.bounds, |ink| union(ink, item.bounds));
    crate::effects::clipped(item.turn.around(area), &item.clips)
}

fn bounding(path: &vello::kurbo::BezPath) -> Rect {
    let ink = vello::kurbo::Shape::bounding_box(path);
    Rect::new(ink.x0, ink.y0, ink.width(), ink.height())
}

/// The area with whole margins around `corner`, so that the edges of a layer
/// fall between pixels wherever it is on the page.
fn whole(area: Rect, corner: Option<Rect>) -> Rect {
    let (x, y) = corner.map_or((0.0, 0.0), |corner| (corner.x, corner.y));
    // What rounding leaves is not a margin.
    let before = |from: f64, to: f64| to - (to - from - 1e-6).ceil();
    let (left, top) = (before(area.x, x), before(area.y, y));
    let after = |from: f64, to: f64, side: Option<f64>| {
        // A layer keeps its size, whole or not.
        match side.filter(|side| (from + side - to).abs() < 1e-6) {
            Some(side) => side,
            None => (to - from - 1e-6).ceil().max(1.0),
        }
    };
    let own = corner.filter(|corner| corner.x == left && corner.y == top);
    Rect::new(
        left,
        top,
        after(left, area.x + area.width, own.map(|own| own.width)),
        after(top, area.y + area.height, own.map(|own| own.height)),
    )
}

/// What an order gave.
pub struct Export {
    /// The file.
    pub bytes: Vec<u8>,
    /// Width and height, in pixels or in units of the document.
    pub size: (u32, u32),
    /// Pixels for each unit of the document.
    pub scale: f64,
    /// Sheets of a PDF.
    pub sheets: Option<usize>,
    /// What it could not have just as it is on the canvas.
    pub notes: Vec<Note>,
}

/// Make what an order asks of a document. `draw` makes the PNG of a subject at
/// a scale, if one is needed.
pub fn make(
    document: &Document,
    order: &ExportOrder,
    draw: &mut Draw<'_>,
) -> Result<Export, String> {
    let format = order.format()?;
    let page = (document.page(order.page)).ok_or(format!("unknown page id {}", order.page.0))?;
    let wanted = order.layer.iter().chain(&order.sheets);
    if let Some(layer) = wanted.copied().find(|layer| page.node(*layer).is_none()) {
        return Err(format!("unknown node id {}", layer.0));
    }
    for (id, font) in &document.fonts {
        crate::text::register_font(&id.to_string(), &font.family, font.data.clone());
    }
    let moment = order.time_ms.map(|time| page.at_time(time));
    let page = moment.as_ref().unwrap_or(page);
    let mut context = RenderContext::default();
    if format == ExportFormat::Pdf {
        return make_pdf(document, page, order, &mut context, draw);
    }
    let subject = Subject::new(page, order.layer, &mut context)
        .ok_or("there is nothing visible to export")?;
    if format == ExportFormat::Svg {
        let (file, notes) = subject.svg(&document.assets, order.editable_text, &mut context);
        return Ok(Export {
            bytes: file.into_bytes(),
            size: subject.pixels(1.0),
            scale: 1.0,
            sheets: None,
            notes,
        });
    }
    let scale = match (order.scale, &order.path) {
        (Some(scale), _) => scale,
        (None, Some(_)) => 1.0,
        (None, None) => subject.scale_within(1.0, ANSWER_SIDE),
    };
    Ok(Export {
        bytes: draw(&subject, &document.assets, scale)?,
        size: subject.pixels(scale),
        scale,
        sheets: None,
        notes: Vec::new(),
    })
}

/// Make the PDF of an order: a layer, the sheets it says, or each frame.
fn make_pdf(
    document: &Document,
    page: &Page,
    order: &ExportOrder,
    context: &mut RenderContext,
    draw: &mut Draw<'_>,
) -> Result<Export, String> {
    let mut layers = order.sheets.clone();
    if layers.is_empty() {
        layers.extend(order.layer);
    }
    let subjects: Vec<Subject> = if order.one_sheet && !layers.is_empty() {
        (Subject::together(page, &layers, None, 0.0, context).into_iter()).collect()
    } else {
        if layers.is_empty() && !order.one_sheet {
            layers = Sheets::of(page).frames;
        }
        if layers.is_empty() {
            // A page without frames is one sheet.
            (Subject::new(page, None, context).into_iter()).collect()
        } else {
            let sheets = layers.iter();
            sheets
                .filter_map(|layer| Subject::sheet(page, *layer, context))
                .collect()
        }
    };
    let size = (subjects.first())
        .ok_or("there is nothing visible to export")?
        .pixels(1.0);
    let sheets: Vec<Sheet<'_>> = (subjects.iter().enumerate())
        .map(|(index, subject)| Sheet {
            name: (layers.get(index).filter(|_| subjects.len() > 1))
                .and_then(|layer| page.node(*layer))
                .map_or(&page.name, |node| &node.name),
            subject,
        })
        .collect();
    let (bytes, notes) = crate::pdf::write(
        &document.name,
        &sheets,
        &document.assets,
        !order.editable_text,
        context,
        draw,
        &|_| true,
    )?;
    Ok(Export {
        bytes,
        size,
        scale: 1.0,
        sheets: Some(sheets.len()),
        notes,
    })
}

fn not_drawn(error: vello::Error) -> String {
    format!("draw the picture: {error}")
}

/// Draws subjects as PNG with a graphics card. It can work in any thread.
pub struct Exporter {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    effects: EffectPainter,
    context: RenderContext,
}

impl Exporter {
    /// Draw with a device that something else may be using.
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Result<Self, String> {
        let renderer = Renderer::new(&device, RendererOptions::default())
            .map_err(|error| format!("prepare the graphics card: {error}"))?;
        Ok(Self {
            effects: EffectPainter::new(&device),
            device,
            queue,
            renderer,
            context: RenderContext::default(),
        })
    }

    /// Draw without a window, with the first card that works. It takes a while.
    pub fn alone() -> Result<Self, String> {
        // As in the window: the compiler that comes with the program, or
        // Vulkan, before the slow one of the system.
        let library = std::env::current_exe()
            .map(|program| program.with_file_name("dxcompiler.dll"))
            .ok()
            .filter(|library| library.is_file());
        let compiler = library.map(|library| wgpu::Dx12Compiler::DynamicDxc {
            dxc_path: library.to_string_lossy().into_owned(),
        });
        let slow = wgpu::Dx12Compiler::Auto;
        let mut ways = Vec::new();
        ways.extend((compiler.clone()).map(|compiler| (wgpu::Backends::DX12, compiler, false)));
        ways.push((wgpu::Backends::VULKAN, slow.clone(), false));
        ways.push((wgpu::Backends::all(), slow.clone(), false));
        ways.push((wgpu::Backends::DX12, compiler.unwrap_or(slow), true));
        let mut problem = String::new();
        for (backends, compiler, software) in ways {
            let made = pollster::block_on(async {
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
                let options = wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    force_fallback_adapter: software,
                    ..Default::default()
                };
                let adapter = instance.request_adapter(&options).await;
                let adapter = adapter.map_err(|error| error.to_string())?;
                let device = adapter
                    .request_device(&wgpu::DeviceDescriptor {
                        // Scenes with very many shapes need more than the default.
                        required_limits: wgpu::Limits {
                            max_storage_buffer_binding_size: adapter
                                .limits()
                                .max_storage_buffer_binding_size,
                            max_buffer_size: adapter.limits().max_buffer_size,
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .await;
                device.map_err(|error| error.to_string())
            });
            match made.and_then(|(device, queue)| Self::new(device, queue)) {
                Ok(exporter) => return Ok(exporter),
                Err(error) => problem = error,
            }
        }
        Err(format!("no graphics card can draw it: {problem}"))
    }

    /// Whether what it draws with is of another device than this one.
    pub fn is_of(&self, device: &wgpu::Device) -> bool {
        self.device == *device
    }

    /// Draw a subject and compress it. `progress` is told the part that is
    /// done, from 0 to 1.
    pub fn png(
        &mut self,
        subject: &Subject,
        assets: &Assets,
        scale: f64,
        progress: &dyn Fn(f64),
    ) -> Result<Vec<u8>, String> {
        let (width, height) = subject.pixels(scale);
        if !scale.is_finite() || scale <= 0.0 || width > MAX_SIDE || height > MAX_SIDE {
            return Err(format!(
                "{width} x {height} pixels are too many: each side can have {MAX_SIDE}"
            ));
        }
        let failed = |error: png::EncodingError| format!("write the PNG: {error}");
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        let mut writer = encoder.write_header().map_err(failed)?;
        let mut rows = writer.stream_writer().map_err(failed)?;
        let (columns, bands) = (width.div_ceil(TILE), height.div_ceil(TILE));
        let row = width as usize * 4;
        for band in 0..bands {
            let top = band * TILE;
            let tall = TILE.min(height - top);
            let mut pixels = vec![0; row * tall as usize];
            for column in 0..columns {
                let left = column * TILE;
                let wide = TILE.min(width - left);
                let tile = self.tile(subject, assets, scale, (left, top), (wide, tall))?;
                let from = left as usize * 4;
                for (line, part) in pixels.chunks_mut(row).zip(tile.chunks(wide as usize * 4)) {
                    line[from..from + part.len()].copy_from_slice(part);
                }
                let done = f64::from(band * columns + column + 1);
                progress(done / f64::from(bands * columns));
            }
            std::io::Write::write_all(&mut rows, &pixels)
                .map_err(|error| format!("write the PNG: {error}"))?;
        }
        rows.finish().map_err(failed)?;
        writer.finish().map_err(failed)?;
        Ok(file)
    }

    /// The pixels of a whole picture that fills this size, in rows of straight
    /// RGBA8.
    pub fn picture(
        &mut self,
        subject: &Subject,
        assets: &Assets,
        (width, height): (u32, u32),
    ) -> Result<Vec<u8>, String> {
        // More than a texture can have on every card.
        const PART: u32 = 4096;
        let area = subject.area;
        let scale = (f64::from(width) / area.width).max(f64::from(height) / area.height);
        if width <= PART && height <= PART {
            return self.tile(subject, assets, scale, (0, 0), (width, height));
        }
        let row = width as usize * 4;
        let mut pixels = vec![0; row * height as usize];
        for top in (0..height).step_by(PART as usize) {
            for left in (0..width).step_by(PART as usize) {
                let size = (PART.min(width - left), PART.min(height - top));
                let tile = self.tile(subject, assets, scale, (left, top), size)?;
                let lines = pixels.chunks_mut(row).skip(top as usize);
                for (line, part) in lines.zip(tile.chunks(size.0 as usize * 4)) {
                    let from = left as usize * 4;
                    line[from..from + part.len()].copy_from_slice(part);
                }
            }
        }
        Ok(pixels)
    }

    /// The pixels of a part of the picture, in rows of straight RGBA8.
    pub fn tile(
        &mut self,
        subject: &Subject,
        assets: &Assets,
        scale: f64,
        (left, top): (u32, u32),
        (width, height): (u32, u32),
    ) -> Result<Vec<u8>, String> {
        let view = ViewTransform {
            scale,
            offset_x: -subject.area.x * scale - f64::from(left),
            offset_y: -subject.area.y * scale - f64::from(top),
        };
        let (x, y) = view.to_page(0.0, 0.0);
        let seen = Rect::new(x, y, f64::from(width) / scale, f64::from(height) / scale);
        let items: Vec<DrawItem> = (subject.items.iter())
            .filter(|item| painted(item).is_some_and(|area| common(area, seen).is_some()))
            .cloned()
            .collect();
        let mut tools = Tools {
            device: &self.device,
            queue: &self.queue,
            renderer: &mut self.renderer,
            assets,
        };
        let context = &mut self.context;
        context.start_frame();
        self.effects
            .prepare(&mut tools, &items, view, (width, height), context)
            .map_err(not_drawn)?;
        let scene = items_scene(&items, view, (width, height), assets, context);
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("export"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let params = RenderParams {
            base_color: subject
                .background
                .map_or(peniko::Color::TRANSPARENT, crate::document::color),
            width,
            height,
            antialiasing_method: AaConfig::Area,
        };
        self.renderer
            .render_to_texture(
                &self.device,
                &self.queue,
                &scene,
                &texture.create_view(&Default::default()),
                &params,
            )
            .map_err(not_drawn)?;
        self.read(&texture)
    }

    fn read(&self, texture: &wgpu::Texture) -> Result<Vec<u8>, String> {
        let row = texture.width() * 4;
        let stride = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("export"),
            size: u64::from(stride) * u64::from(texture.height()),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            texture.size(),
        );
        self.queue.submit([encoder.finish()]);
        let (sender, ready) = std::sync::mpsc::channel();
        (buffer.slice(..)).map_async(wgpu::MapMode::Read, move |result| {
            // Whoever waits may have given up.
            let _ = sender.send(result);
        });
        // The window may be drawing with the same device, so this one never
        // keeps it while waiting.
        let mut waits = 0;
        loop {
            self.device
                .poll(wgpu::PollType::Poll)
                .map_err(|error| format!("wait for the graphics card: {error}"))?;
            match ready.recv_timeout(Duration::from_millis(1)) {
                Ok(result) => {
                    result.map_err(|error| format!("read the picture: {error}"))?;
                    break;
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) if waits < 30_000 => waits += 1,
                Err(_) => return Err("the graphics card does not answer".into()),
            }
        }
        let mapped = (buffer.slice(..).get_mapped_range())
            .map_err(|error| format!("read the picture: {error}"))?;
        let mut pixels = Vec::with_capacity(row as usize * texture.height() as usize);
        for line in mapped.chunks(stride as usize) {
            pixels.extend_from_slice(&line[..row as usize]);
        }
        Ok(pixels)
    }
}
