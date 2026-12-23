//! What is taken out of the program: PNG and SVG.
use std::collections::BTreeMap;

use designer_core::{
    AssetId, Color, Effect, EffectKind, Gradient, GradientKind, GradientStop, ImageAsset,
    ImageScaleMode, Node, NodeId, NodeKind, Page, PathContour, PathData, PathPoint, PathSegment,
    Rect, SharedNode, Stroke, StrokeAlign, StrokeSides, TextAlign, TextStyle, sample_document,
};
use designer_render::{
    RenderContext,
    export::{Exporter, Note, Subject},
    pdf::{Sheet, Sheets},
};

type Assets = BTreeMap<AssetId, ImageAsset>;

const INK: Color = Color::rgb(92, 33, 126);

/// Puts layers in a board of cells, one after another.
struct Board {
    nodes: Vec<SharedNode>,
    next: u64,
}

impl Board {
    fn node(&mut self, name: &str, kind: NodeKind, bounds: Rect) -> Node {
        self.next += 1;
        Node {
            id: NodeId(self.next),
            name: name.into(),
            kind,
            bounds,
            fill: Some(INK),
            gradient: None,
            stroke: None,
            effects: Vec::new(),
            opacity: 1.0,
            visible: true,
            locked: false,
            rotation: 0.0,
            mark: None,
            layout: Default::default(),
            component: None,
            styles: Default::default(),
            children: Vec::new(),
        }
    }

    /// Add a layer in the next cell of 160 by 120.
    fn cell(&mut self, name: &str, kind: NodeKind, change: impl FnOnce(&mut Node)) {
        let place = self.nodes.len() as f64;
        let (x, y) = (place % 5.0 * 160.0, (place / 5.0).floor() * 120.0);
        let mut node = self.node(name, kind, Rect::new(x + 25.0, y + 20.0, 110.0, 80.0));
        change(&mut node);
        self.nodes.push(node.into());
    }
}

fn effect(kind: EffectKind, blur: f64, x: f64, y: f64, spread: f64) -> Effect {
    Effect {
        blur,
        x,
        y,
        spread,
        color: Color {
            a: 170,
            ..Color::rgb(20, 20, 60)
        },
        ..Effect::new(kind)
    }
}

fn point(x: f64, y: f64) -> PathPoint {
    PathPoint { x, y }
}

fn box_kind() -> NodeKind {
    NodeKind::Rectangle {
        corner_radius: 14.0,
    }
}

fn text(content: &str, style: TextStyle) -> NodeKind {
    NodeKind::Text {
        content: content.into(),
        style,
    }
}

/// A page with everything that can be drawn.
fn everything() -> (Page, Assets) {
    let mut picture = image::RgbaImage::new(40, 20);
    for (x, y, pixel) in picture.enumerate_pixels_mut() {
        *pixel = image::Rgba([x as u8 * 6, y as u8 * 12, 160, 255]);
    }
    let mut file = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(picture)
        .write_to(&mut file, image::ImageFormat::Png)
        .expect("encode");
    let (asset, picture) = designer_core::images::inspect(&file.into_inner()).expect("picture");
    let mut board = Board {
        nodes: Vec::new(),
        next: 0,
    };
    let stroke = |align, sides| {
        Some(Stroke {
            color: Color::rgb(240, 120, 40),
            width: 8.0,
            align,
            sides,
        })
    };
    let all = StrokeSides::default();
    board.cell("Plain & <simple>", box_kind(), |_| {});
    board.cell("Centered", box_kind(), |n| {
        n.stroke = stroke(StrokeAlign::Center, all);
    });
    board.cell("Inside", box_kind(), |n| {
        n.stroke = stroke(StrokeAlign::Inside, all);
    });
    board.cell("Outside", NodeKind::Ellipse, |n| {
        n.stroke = stroke(StrokeAlign::Outside, all);
        n.fill = None;
    });
    board.cell(
        "One side",
        NodeKind::Rectangle { corner_radius: 0.0 },
        |n| {
            let sides = StrokeSides {
                top: false,
                left: false,
                right: false,
                bottom: true,
            };
            n.stroke = stroke(StrokeAlign::Inside, sides);
        },
    );
    for (name, kind, angle) in [
        ("Linear", GradientKind::Linear, 30.0),
        ("Radial", GradientKind::Radial, 0.0),
        ("Angular", GradientKind::Angular, 45.0),
        ("Free", GradientKind::Free, 0.0),
    ] {
        board.cell(name, box_kind(), |n| {
            let stop = |position, color, x, y| GradientStop {
                x,
                y,
                ..GradientStop::new(position, color)
            };
            n.gradient = Some(Gradient {
                kind,
                angle,
                stops: vec![
                    stop(0.1, Color::rgb(250, 90, 60), 0.1, 0.2),
                    stop(0.6, Color::rgb(60, 90, 250), 0.9, 0.3),
                    stop(
                        1.0,
                        Color {
                            a: 90,
                            ..Color::rgb(40, 200, 120)
                        },
                        0.5,
                        0.9,
                    ),
                ],
            });
        });
    }
    board.cell("Half", NodeKind::Ellipse, |n| n.opacity = 0.5);
    let hole = PathData {
        start: point(0.0, 0.0),
        segments: vec![
            PathSegment::LineTo {
                end: point(1.0, 0.1),
            },
            PathSegment::CubicTo {
                control1: point(1.1, 0.6),
                control2: point(0.7, 1.1),
                end: point(0.3, 1.0),
            },
        ],
        closed: true,
        more: vec![PathContour {
            start: point(0.3, 0.3),
            segments: vec![
                PathSegment::LineTo {
                    end: point(0.6, 0.35),
                },
                PathSegment::LineTo {
                    end: point(0.4, 0.7),
                },
            ],
            closed: true,
        }],
        even_odd: true,
    };
    board.cell("Path", NodeKind::Path { path: hole }, |n| {
        n.stroke = stroke(StrokeAlign::Center, all);
        n.stroke.as_mut().expect("stroke").width = 3.0;
    });
    for (name, mode) in [
        ("Picture", ImageScaleMode::Fill),
        ("Whole picture", ImageScaleMode::Fit),
    ] {
        let kind = NodeKind::Image {
            asset: asset.clone(),
            scale_mode: mode,
            corner_radius: 12.0,
        };
        board.cell(name, kind, |n| n.fill = None);
    }
    let style = TextStyle {
        size: 17.0,
        family: "Segoe UI".into(),
        ..Default::default()
    };
    board.cell(
        "Text",
        text("Hola, ¿qué tal?\nSegunda línea", style.clone()),
        |_| {},
    );
    board.cell(
        "Centered text",
        text(
            "Un texto largo que baja de línea",
            TextStyle {
                align: TextAlign::Center,
                letter_spacing: 1.5,
                weight: 700,
                italic: true,
                ..style.clone()
            },
        ),
        |n| {
            n.gradient = Some(Gradient::between(
                GradientKind::Linear,
                0.0,
                Color::rgb(230, 60, 60),
                Color::rgb(40, 60, 230),
            ));
        },
    );
    board.cell("Shadow", box_kind(), |n| {
        n.fill = Some(Color::rgb(250, 240, 220));
        n.effects = vec![effect(EffectKind::DropShadow, 14.0, 6.0, 8.0, 4.0)];
    });
    board.cell("Inner shadow", box_kind(), |n| {
        n.fill = Some(Color::rgb(250, 240, 220));
        n.effects = vec![effect(EffectKind::InnerShadow, 14.0, 6.0, 8.0, 2.0)];
    });
    board.cell("Text shadow", text("Sombra", style), |n| {
        n.effects = vec![effect(EffectKind::DropShadow, 6.0, 4.0, 4.0, 0.0)];
    });
    board.cell("Out of focus", NodeKind::Ellipse, |n| {
        n.effects = vec![effect(EffectKind::LayerBlur, 12.0, 0.0, 0.0, 0.0)];
    });
    board.cell(
        "Stripes",
        NodeKind::Frame {
            clips_content: true,
            corner_radius: 20.0,
        },
        |n| n.fill = Some(Color::rgb(230, 220, 250)),
    );
    // What the frame holds goes past its edges, with glass over it.
    let mut held = Vec::new();
    for index in 0..4 {
        let kind = NodeKind::Rectangle { corner_radius: 0.0 };
        let bounds = Rect::new(f64::from(index) * 34.0 - 10.0, -10.0, 14.0, 110.0);
        held.push(board.node("Stripe", kind, bounds).into());
    }
    let mut glass = board.node("Glass", box_kind(), Rect::new(30.0, 30.0, 90.0, 30.0));
    glass.fill = Some(Color {
        a: 90,
        ..Color::rgb(255, 255, 255)
    });
    glass.effects = vec![effect(EffectKind::BackgroundBlur, 12.0, 0.0, 0.0, 0.0)];
    held.push(glass.into());
    let mut last = Node::clone(&board.nodes.pop().expect("frame"));
    last.children = held;
    board.nodes.push(last.into());
    let page = Page {
        background: Color::rgb(255, 255, 255),
        nodes: board.nodes,
        ..Page::clone(&sample_document().pages[0])
    };
    (page, Assets::from([(asset, picture)]))
}

fn named(page: &Page, name: &str) -> NodeId {
    let mut nodes = page.nodes.iter();
    nodes.find(|node| node.name == name).expect("layer").id
}

fn subject(page: &Page, layer: Option<NodeId>) -> Subject {
    Subject::new(page, layer, &mut RenderContext::default()).expect("something")
}

fn svg(page: &Page, assets: &Assets, editable: bool) -> (String, Vec<Note>) {
    subject(page, None).svg(assets, editable, &mut RenderContext::default())
}

#[test]
fn an_svg_is_read_by_others_and_keeps_the_names() {
    let (page, assets) = everything();
    for editable in [false, true] {
        let (file, notes) = svg(&page, &assets, editable);
        let tree = usvg::Tree::from_str(&file, &usvg::Options::default()).expect("a valid SVG");
        let size = subject(&page, None).size();
        assert_eq!(tree.size().width(), size.0 as f32);
        assert_eq!(tree.size().height(), size.1 as f32);
        assert!(
            file.contains("Plain &amp; &lt;simple&gt;"),
            "names are kept"
        );
        assert_eq!(file.contains("<text"), editable);
        assert_eq!(file.contains("Segunda línea"), editable);
        assert_eq!(
            notes.contains(&Note::NeedsFonts(vec!["Segoe UI".into()])),
            editable
        );
        assert!(notes.contains(&Note::PictureGradient) && notes.contains(&Note::Filters));
        // Nothing is told apart by an identifier used twice.
        let mut ids: Vec<&str> = (file.split(" id=\"").skip(1))
            .filter_map(|rest| rest.split('"').next())
            .collect();
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), count);
    }
}

#[test]
fn a_layer_is_taken_alone_with_its_shadow_and_whole_edges() {
    let (page, _) = everything();
    let size = |name| subject(&page, Some(named(&page, name))).size();
    assert_eq!(size("Plain & <simple>"), (110.0, 80.0));
    // Half of a centered line of 8 is out.
    assert_eq!(size("Centered"), (118.0, 88.0));
    assert_eq!(size("Inside"), (110.0, 80.0));
    assert_eq!(size("Outside"), (126.0, 96.0));
    assert_eq!(size("Stripes"), (110.0, 80.0));
    let (width, height) = size("Shadow");
    assert!(width > 130.0 && height > 100.0, "{width} x {height}");
    let mut hidden = page.clone();
    let mut node = Node::clone(&hidden.nodes[0]);
    node.visible = false;
    hidden.nodes = vec![node.into()];
    let context = &mut RenderContext::default();
    assert!(Subject::new(&hidden, None, context).is_none());
    assert!(Subject::new(&page, Some(NodeId(9_999)), context).is_none());
}

/// What a reader finds in a PDF.
#[derive(Default)]
struct Reader {
    text: String,
    shapes: usize,
    pictures: usize,
}

impl hayro::hayro_interpret::Device<'_> for Reader {
    fn draw_path(
        &mut self,
        _: &hayro::kurbo::BezPath,
        _: hayro::hayro_interpret::DrawProps<'_>,
        _: &hayro::hayro_interpret::DrawMode,
    ) {
        self.shapes += 1;
    }
    fn push_clip_path(&mut self, _: &hayro::hayro_interpret::ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<hayro::hayro_interpret::SoftMask<'_>>,
        _: hayro::hayro_interpret::BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn draw_glyph_run(
        &mut self,
        run: &hayro::hayro_interpret::font::GlyphRun<'_, '_>,
        _: hayro::hayro_interpret::DrawProps<'_>,
        _: &hayro::hayro_interpret::DrawMode,
    ) {
        use hayro::hayro_interpret::hayro_cmap::BfString;
        for glyph in run.glyphs() {
            match glyph.as_unicode() {
                Some(BfString::Char(letter)) => self.text.push(letter),
                Some(BfString::String(letters)) => self.text.push_str(&letters),
                None => self.text.push('\u{fffd}'),
            }
        }
    }
    fn draw_image(
        &mut self,
        _: hayro::hayro_interpret::Image<'_, '_>,
        _: hayro::hayro_interpret::ImageDrawProps<'_>,
    ) {
        self.pictures += 1;
    }
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

/// The size of each sheet and what is in it.
fn read_pdf(file: &[u8]) -> Vec<((f32, f32), Reader)> {
    use hayro::hayro_interpret::{Context, InterpreterCache, InterpreterSettings, interpret_page};
    let pdf = hayro::hayro_syntax::Pdf::new(file.to_vec()).expect("a valid PDF");
    let cache = InterpreterCache::new();
    (pdf.pages().iter())
        .map(|page| {
            let size = page.render_dimensions();
            let mut state = Context::new(
                hayro::kurbo::Affine::IDENTITY,
                hayro::kurbo::Rect::new(0.0, 0.0, 20_000.0, 20_000.0),
                &cache,
                page.xref(),
                InterpreterSettings::default(),
            );
            let mut reader = Reader::default();
            interpret_page(page, &mut state, &mut reader);
            (size, reader)
        })
        .collect()
}

fn no_picture(_: &Subject, _: &Assets, _: f64) -> Result<Vec<u8>, String> {
    Err("nothing asked for a picture".into())
}

fn pdf_of(subjects: &[&Subject], assets: &Assets, outlined: bool) -> Vec<u8> {
    let sheets: Vec<_> = (subjects.iter())
        .map(|subject| Sheet {
            name: "Sheet",
            subject,
        })
        .collect();
    let context = &mut RenderContext::default();
    // One transparent pixel stands for what needs a card.
    let mut dot = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(1, 1)
        .write_to(&mut dot, image::ImageFormat::Png)
        .expect("encode");
    let dot = dot.into_inner();
    let mut draw = |_: &Subject, _: &Assets, _: f64| Ok(dot.clone());
    let write = designer_render::pdf::write;
    write(
        "Test",
        &sheets,
        assets,
        outlined,
        context,
        &mut draw,
        &|_| true,
    )
    .expect("a PDF")
    .0
}

#[test]
fn a_pdf_has_shapes_and_letters_that_can_be_read() {
    let (page, assets) = everything();
    let whole = subject(&page, None);
    let read = read_pdf(&pdf_of(&[&whole], &assets, false));
    let [(size, sheet)] = read.as_slice() else {
        panic!("one sheet");
    };
    assert_eq!(*size, (whole.size().0 as f32, whole.size().1 as f32));
    for text in [
        "Hola, ¿qué tal?",
        "Segunda línea",
        "Un texto largo",
        "Sombra",
    ] {
        assert!(sheet.text.contains(text), "{text:?} in {:?}", sheet.text);
    }
    assert!(!sheet.text.contains('\u{fffd}'), "{:?}", sheet.text);
    assert!(sheet.shapes >= 15, "{}", sheet.shapes);
    // Two pictures, two gradients without a name, and what is blurred.
    assert_eq!(sheet.pictures, 4 + 5);
    let outlined = read_pdf(&pdf_of(&[&whole], &assets, true));
    assert_eq!(outlined[0].1.text, "");
    assert!(outlined[0].1.shapes > sheet.shapes);
}

#[test]
fn sheets_have_the_size_of_their_frames_and_can_be_stopped() {
    let mut board = Board {
        nodes: Vec::new(),
        next: 0,
    };
    let frame = || NodeKind::Frame {
        clips_content: false,
        corner_radius: 0.0,
    };
    let mut add = |name: &str, kind: NodeKind, bounds: Rect| {
        let mut node = board.node(name, kind, bounds);
        // A shadow and a layer that stick out make no sheet larger.
        node.effects = vec![effect(EffectKind::DropShadow, 14.0, 6.0, 8.0, 4.0)];
        if matches!(node.kind, NodeKind::Frame { .. }) {
            let out = board.node("Out", box_kind(), Rect::new(-50.0, 10.0, 400.0, 20.0));
            node.children.push(out.into());
        }
        board.nodes.push(node.into());
    };
    add("Second", frame(), Rect::new(500.0, 0.0, 120.0, 200.0));
    add("Third", frame(), Rect::new(0.0, 400.0, 300.5, 100.0));
    add("First", frame(), Rect::new(0.0, 10.0, 300.0, 200.0));
    add("Loose", box_kind(), Rect::new(800.0, 0.0, 40.0, 40.0));
    let page = Page {
        nodes: board.nodes,
        ..Page::clone(&sample_document().pages[0])
    };
    let sheets = Sheets::of(&page);
    let names = ["First", "Second", "Third"].map(|name| named(&page, name));
    assert_eq!(
        (sheets.frames.as_slice(), sheets.loose.len()),
        (&names[..], 1)
    );
    let context = &mut RenderContext::default();
    let subjects: Vec<_> = (sheets.frames.iter())
        .map(|frame| Subject::sheet(&page, *frame, context).expect("a sheet"))
        .collect();
    let all: Vec<_> = (subjects.iter())
        .map(|subject| Sheet {
            name: "Sheet",
            subject,
        })
        .collect();
    let write = designer_render::pdf::write;
    let none = &Assets::new();
    // The shadow of a frame is out of its sheet, so nothing needs a card.
    let (file, notes) = write("Test", &all, none, false, context, &mut no_picture, &|_| {
        true
    })
    .expect("a PDF");
    assert!(notes.is_empty());
    let sizes: Vec<_> = read_pdf(&file).into_iter().map(|(size, _)| size).collect();
    assert_eq!(sizes, [(300.0, 200.0), (120.0, 200.0), (300.5, 100.0)]);
    let began = std::cell::RefCell::new(Vec::new());
    let stopped = write(
        "Test",
        &all,
        none,
        false,
        context,
        &mut no_picture,
        &|index| {
            began.borrow_mut().push(index);
            index < 1
        },
    );
    assert!(stopped.is_err() && *began.borrow() == [0, 1]);
    let loose = Subject::together(&page, &sheets.loose, None, 24.0, context).expect("loose");
    assert!(loose.size().0 > 40.0 + 48.0);
    assert!(Subject::together(&page, &[], None, 24.0, context).is_none());
}

fn pixels(png: &[u8]) -> image::RgbaImage {
    image::load_from_memory(png).expect("a PNG").into_rgba8()
}

/// Leaves them where `DESIGNER_EXPORT_DUMP` says, to be looked at.
fn dump(name: &str, bytes: &[u8]) {
    if let Some(folder) = std::env::var_os("DESIGNER_EXPORT_DUMP") {
        let path = std::path::Path::new(&folder).join(name);
        std::fs::write(path, bytes).expect("write");
    }
}

#[test]
#[ignore = "requires a GPU adapter; run scripts/verify.ps1 -Gpu"]
fn a_png_has_the_pixels_of_the_canvas_across_its_tiles() {
    let (page, assets) = everything();
    let mut exporter = Exporter::alone().expect("graphics card");
    let whole = subject(&page, None);
    let progress = std::cell::RefCell::new(Vec::new());
    let tell = |part| progress.borrow_mut().push(part);
    let file = exporter.png(&whole, &assets, 2.0, &tell).expect("picture");
    dump("page@2x.png", &file);
    let picture = pixels(&file);
    assert_eq!(picture.dimensions(), whole.pixels(2.0));
    assert!(picture.width() > 1024, "it needs several tiles");
    assert_eq!(progress.borrow().last(), Some(&1.0));
    assert!(progress.borrow().is_sorted());

    // The same, drawn at once.
    let size = picture.dimensions();
    let canvas = (exporter.tile(&whole, &assets, 2.0, (0, 0), size)).expect("one tile");
    let furthest = (picture.as_raw().iter().zip(&canvas))
        .map(|(a, b)| a.abs_diff(*b))
        .max();
    assert!(furthest <= Some(3), "{furthest:?}");

    dump("page.svg", svg(&page, &assets, false).0.as_bytes());
    dump("text.svg", svg(&page, &assets, true).0.as_bytes());
    let name = "Shadow";
    let alone = subject(&page, Some(named(&page, name)));
    let file = exporter.png(&alone, &assets, 1.0, &|_| {}).expect("layer");
    dump("layer.png", &file);
    let picture = pixels(&file);
    assert_eq!(
        picture.get_pixel(0, 0)[3],
        0,
        "there is nothing behind a layer"
    );
    let middle = picture.get_pixel(picture.width() / 2, picture.height() / 2);
    assert_eq!(middle.0, [250, 240, 220, 255]);
    assert!(exporter.png(&alone, &assets, 1e4, &|_| {}).is_err());
    assert!(exporter.png(&alone, &assets, f64::NAN, &|_| {}).is_err());
}

/// Everything in a frame, with the frame and its layers turned.
fn all_turned(frame: f64, layers: f64) -> (Page, Assets) {
    let (mut page, assets) = everything();
    let mut board = Board {
        nodes: Vec::new(),
        next: 900,
    };
    let area = designer_render::document::content_bounds(&page).expect("content");
    let mut around = board.node(
        "Around",
        NodeKind::Frame {
            clips_content: true,
            corner_radius: 40.0,
        },
        Rect::new(
            area.x - 24.0,
            area.y - 24.0,
            area.width + 48.0,
            area.height + 48.0,
        ),
    );
    around.fill = Some(Color::rgb(246, 244, 250));
    around.rotation = frame;
    around.children = std::mem::take(&mut page.nodes);
    for node in &mut around.children {
        node.bounds = node.bounds.translated(24.0 - area.x, 24.0 - area.y);
        node.rotation = layers;
    }
    page.nodes = vec![around.into()];
    (page, assets)
}

#[test]
fn a_turned_layer_takes_what_it_shows_and_its_sheet_is_straight() {
    let mut board = Board {
        nodes: Vec::new(),
        next: 0,
    };
    let mut circle = board.node("c", NodeKind::Ellipse, Rect::new(10.0, 0.0, 80.0, 80.0));
    circle.rotation = 45.0;
    let mut frame = board.node(
        "f",
        NodeKind::Frame {
            clips_content: false,
            corner_radius: 0.0,
        },
        Rect::new(300.0, 0.0, 200.0, 100.0),
    );
    frame.rotation = 90.0;
    let mut page = Page::clone(&sample_document().pages[0]);
    page.nodes = vec![circle.into(), frame.into()];
    // A circle is as wide as before, whatever its corners do.
    assert_eq!(subject(&page, Some(NodeId(1))).pixels(1.0), (80, 80));
    assert_eq!(subject(&page, Some(NodeId(2))).size(), (100.0, 200.0));
    let context = &mut RenderContext::default();
    let sheet = Subject::sheet(&page, NodeId(2), context).expect("a sheet");
    assert_eq!(sheet.size(), (200.0, 100.0));
    let (file, _) = svg(&page, &Assets::new(), false);
    assert!(file.contains("transform=\"matrix("), "{file}");
}

#[test]
#[ignore = "requires a GPU adapter; run scripts/verify.ps1 -Gpu"]
fn a_frame_on_its_side_has_the_same_picture_on_its_side() {
    let mut exporter = Exporter::alone().expect("graphics card");
    let mut picture = |angle| {
        let (page, assets) = all_turned(angle, 0.0);
        let alone = subject(&page, Some(NodeId(901)));
        pixels(
            &exporter
                .png(&alone, &assets, 2.0, &|_| {})
                .expect("picture"),
        )
    };
    let straight = image::imageops::rotate90(&picture(0.0));
    let turned = picture(90.0);
    assert_eq!(turned.dimensions(), straight.dimensions());
    let far = (straight.pixels().zip(turned.pixels()))
        .filter(|(a, b)| (0..4).any(|at| a[at].abs_diff(b[at]) > 24))
        .count();
    let part = far as f64 / f64::from(turned.width() * turned.height());
    assert!(part < 0.002, "{part}");
}

#[test]
#[ignore = "requires a GPU adapter; run scripts/verify.ps1 -Gpu"]
fn a_pdf_looks_like_the_canvas() {
    looks_like_the_canvas(everything(), "straight");
}

#[test]
#[ignore = "requires a GPU adapter; run scripts/verify.ps1 -Gpu"]
fn a_pdf_of_turned_layers_looks_like_the_canvas() {
    looks_like_the_canvas(all_turned(12.0, 25.0), "turned");
}

fn looks_like_the_canvas((page, assets): (Page, Assets), kind: &str) {
    dump(
        &format!("{kind}.svg"),
        svg(&page, &assets, false).0.as_bytes(),
    );
    let mut exporter = Exporter::alone().expect("graphics card");
    let whole = subject(&page, None);
    let canvas = pixels(
        &exporter
            .png(&whole, &assets, 2.0, &|_| {})
            .expect("picture"),
    );
    let context = &mut RenderContext::default();
    let mut draw = |subject: &Subject, assets: &Assets, scale: f64| {
        exporter.png(subject, assets, scale, &|_| {})
    };
    let sheet = Sheet {
        name: "Sheet",
        subject: &whole,
    };
    let write = designer_render::pdf::write;
    for outlined in [false, true] {
        let (file, notes) = write(
            "Test",
            std::slice::from_ref(&sheet),
            &assets,
            outlined,
            context,
            &mut draw,
            &|_| true,
        )
        .expect("a PDF");
        assert_eq!(notes, [Note::SoftPictures]);
        let name = if outlined { "outlined" } else { "text" };
        let name = format!("{kind}-{name}");
        dump(&format!("{name}.pdf"), &file);
        let pdf = hayro::hayro_syntax::Pdf::new(file).expect("a valid PDF");
        let shown = hayro::render(
            &pdf.pages()[0],
            &hayro::RenderCache::new(),
            &Default::default(),
            &hayro::RenderSettings {
                hinting: false,
                ..Default::default()
            },
            &hayro::PixmapSettings {
                x_scale: 2.0,
                y_scale: 2.0,
                bg_color: hayro::vello_cpu::color::palette::css::WHITE,
            },
        );
        let file = shown.into_png().expect("encode");
        dump(&format!("{name}.png"), &file);
        let shown = pixels(&file);
        assert_eq!(shown.dimensions(), canvas.dimensions());
        // Each program softens the edges its own way, so small squares are
        // compared by what they add up to.
        const SIDE: u32 = 8;
        let square = |picture: &image::RgbaImage, x: u32, y: u32| {
            let mut sum = [0u32; 3];
            for (x, y) in (0..SIDE * SIDE).map(|i| (x + i % SIDE, y + i / SIDE)) {
                for (sum, value) in sum.iter_mut().zip(picture.get_pixel(x, y).0) {
                    *sum += u32::from(value);
                }
            }
            sum.map(|sum| sum / (SIDE * SIDE))
        };
        let mut worst = (0, 0, 0);
        for y in (0..canvas.height() - SIDE).step_by(SIDE as usize) {
            for x in (0..canvas.width() - SIDE).step_by(SIDE as usize) {
                let (a, b) = (square(&canvas, x, y), square(&shown, x, y));
                let far = (a.iter().zip(b)).map(|(a, b)| a.abs_diff(b)).max();
                worst = worst.max((far.unwrap_or_default(), x, y));
            }
        }
        // The reader leaves teeth in the edges of a turned picture.
        let most = if kind == "turned" { 30 } else { 14 };
        assert!(worst.0 <= most, "{name}: {worst:?}");
    }
}

#[test]
#[ignore = "requires a GPU adapter; run scripts/verify.ps1 -Gpu"]
fn a_film_shows_each_moment_as_a_picture_of_it() {
    let mut board = Board {
        nodes: Vec::new(),
        next: 0,
    };
    let mut stage = board.node(
        "stage",
        NodeKind::Frame {
            clips_content: true,
            corner_radius: 0.0,
        },
        Rect::new(100.0, 50.0, 320.0, 180.0),
    );
    stage.fill = Some(Color::rgb(250, 240, 220));
    let ball = board.node("ball", box_kind(), Rect::new(-60.0, 60.0, 60.0, 60.0));
    let moved = ball.id;
    stage.children.push(ball.into());
    let mut page = Page {
        nodes: vec![stage.into()],
        ..Page::clone(&sample_document().pages[0])
    };
    page.animation = designer_core::Animation {
        duration_ms: 1000,
        tracks: vec![designer_core::Track {
            node: moved,
            property: designer_core::Property::X,
            keys: [(0, -60.0), (1000, 260.0)]
                .map(|(time_ms, value)| designer_core::Keyframe {
                    time_ms,
                    value,
                    easing: designer_core::Easing::Linear,
                })
                .to_vec(),
        }],
        ..Default::default()
    };
    let context = &mut RenderContext::default();
    let film = designer_render::film::Film::new(page.into(), None, context).expect("film");
    let size = film.size(360, 4096, true);
    assert_eq!(size, (640, 360));
    let mut exporter = Exporter::alone().expect("a card");
    let mut at = |time: u32, x: usize| {
        let picture = exporter.picture(&film.at(time), &Assets::new(), size);
        let picture = picture.expect("picture");
        assert_eq!(picture.len(), 640 * 360 * 4);
        let from = (180 * 640 + x) * 4;
        [picture[from], picture[from + 1], picture[from + 2]]
    };
    let (paper, ink) = ([250, 240, 220], [INK.r, INK.g, INK.b]);
    // It has not entered; half way it is in the middle; it ends at the right.
    assert_eq!((at(0, 10), at(0, 320), at(0, 630)), (paper, paper, paper));
    assert_eq!(
        (at(500, 10), at(500, 260), at(500, 630)),
        (paper, ink, paper)
    );
    assert_eq!((at(1000, 260), at(1000, 580)), (paper, ink));
}
