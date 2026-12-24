//! Display-list contract tests. They need no GPU.
use designer_core::{
    Animation, Color, Easing, Keyframe, Node, NodeId, NodeKind, Page, PageId, PathData, PathPoint,
    PathSegment, Property, Prototype, Rect, SharedNode, Track, sample_document,
};
use designer_render::document::{
    Shape, ViewTransform, absolute_bounds, content_bounds, display_list, fit_view,
};

fn page_scene(
    page: &Page,
    view: ViewTransform,
    overlay: &designer_render::document::CanvasOverlay,
) -> vello::Scene {
    designer_render::document::page_scene(
        page,
        view,
        overlay,
        &Default::default(),
        &mut designer_render::RenderContext::default(),
    )
}

fn clip(bounds: Rect) -> designer_render::document::Clip {
    designer_render::document::Clip {
        bounds,
        turn: Default::default(),
        corner_radius: 0.0,
    }
}

#[test]
fn images_paint_without_fill_and_respect_ancestor_clips() {
    use designer_render::document::hit_test;
    let id = designer_core::AssetId::try_from("0".repeat(64)).unwrap();
    let mut image = node(
        2,
        NodeKind::Image {
            asset: id.clone(),
            scale_mode: designer_core::ImageScaleMode::Fill,
            corner_radius: 0.0,
        },
        Rect::new(5.0, 5.0, 30.0, 40.0),
        vec![],
    );
    image.fill = None;
    image.opacity = 0.5;
    image.stroke = Some(designer_core::Stroke {
        color: Color::rgb(0, 0, 0),
        width: 2.0,
        align: Default::default(),
        sides: Default::default(),
    });
    let mut p = page(vec![node(
        1,
        NodeKind::Frame {
            clips_content: true,
            corner_radius: 0.0,
        },
        Rect::new(10.0, 20.0, 20.0, 20.0),
        vec![image],
    )]);
    let items = display_list(&p);
    assert_eq!(items.len(), 3);
    assert_eq!(items[1].bounds, Rect::new(15.0, 25.0, 30.0, 40.0));
    assert_eq!(items[1].fill.a, 128);
    assert!(matches!(&items[1].shape, Shape::Image { asset, .. } if asset == &id));
    assert_eq!(items[1].clips, vec![clip(p.nodes[0].bounds)]);
    assert!(matches!(items[2].shape, Shape::Rectangle { .. }));
    assert_eq!(hit_test(&p, 20.0, 30.0), Some(NodeId(2)));
    assert_eq!(hit_test(&p, 40.0, 50.0), None);
    let _ = page_scene(&p, ViewTransform::IDENTITY, &Default::default());
    p.nodes[0].children[0].visible = false;
    assert_eq!(display_list(&p).len(), 1);
    p.nodes[0].children[0].visible = true;
    p.nodes[0].opacity = 0.0;
    assert!(display_list(&p).is_empty());
}

fn node(id: u64, kind: NodeKind, bounds: Rect, children: Vec<SharedNode>) -> SharedNode {
    SharedNode::from(Node {
        stroke: None,
        id: NodeId(id),
        name: String::new(),
        kind,
        bounds,
        fill: Some(Color::rgb(1, 2, 3)),
        gradient: None,
        effects: Vec::new(),
        opacity: 1.0,
        visible: true,
        locked: false,
        rotation: 0.0,
        mark: None,
        styles: Default::default(),
        component: None,
        layout: Default::default(),
        children,
    })
}

fn page(nodes: Vec<SharedNode>) -> Page {
    Page {
        id: PageId(1),
        name: String::new(),
        background: Color::rgb(0, 0, 0),
        nodes,
        animation: Animation::default(),
        prototype: Prototype::default(),
    }
}

#[test]
fn text_and_images_keep_paint_order_bounds_and_visibility() {
    let mut text = node(
        2,
        NodeKind::Text {
            content: "Text".into(),
            style: Default::default(),
        },
        Rect::new(5.0, 5.0, 40.0, 20.0),
        vec![],
    );
    text.stroke = Some(designer_core::Stroke {
        color: Color::rgb(0, 0, 0),
        width: 10.0,
        align: Default::default(),
        sides: Default::default(),
    });
    text.opacity = 0.5;
    let image = node(
        3,
        NodeKind::Image {
            asset: designer_core::AssetId::try_from("0".repeat(64)).unwrap(),
            scale_mode: designer_core::ImageScaleMode::Fit,
            corner_radius: 0.0,
        },
        Rect::new(50.0, 5.0, 20.0, 20.0),
        vec![],
    );
    let mut p = page(vec![node(
        1,
        NodeKind::Frame {
            clips_content: true,
            corner_radius: 0.0,
        },
        Rect::new(100.0, 200.0, 100.0, 100.0),
        vec![text, image],
    )]);
    let items = display_list(&p);
    assert_eq!(
        items.iter().map(|i| i.node.0).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert_eq!(items[1].bounds, Rect::new(105.0, 205.0, 40.0, 20.0));
    assert_eq!(items[2].bounds, Rect::new(150.0, 205.0, 20.0, 20.0));
    assert_eq!(items[1].fill.a, 128);
    assert_eq!(
        designer_render::document::hit_test(&p, 106.0, 206.0),
        Some(NodeId(2))
    );
    assert_eq!(
        designer_render::document::hit_test(&p, 102.0, 206.0),
        Some(NodeId(1))
    );
    p.nodes[0].children[0].visible = false;
    assert_eq!(display_list(&p).len(), 2);
    p.nodes[0].opacity = 0.0;
    assert!(display_list(&p).is_empty());
}

/// Paint a scene on white, 256 by 128, and read its RGBA pixels back.
fn render_pixels(scene: &vello::Scene) -> Vec<u8> {
    render_last(&[scene])
}

/// Paint some scenes with the same renderer and read the last one back.
fn render_last(scenes: &[&vello::Scene]) -> Vec<u8> {
    with_gpu(|_, _, _| scenes.iter().map(|scene| (*scene).clone()).collect())
}

/// Paint a page with its effects at a zoom.
fn render_effects(page: &Page, scale: f64) -> Vec<u8> {
    use designer_render::effects::{EffectPainter, Tools};
    let view = ViewTransform {
        scale,
        ..ViewTransform::IDENTITY
    };
    with_gpu(|device, queue, renderer| {
        let mut context = designer_render::RenderContext::default();
        let assets = Default::default();
        let mut tools = Tools {
            device,
            queue,
            renderer,
            assets: &assets,
        };
        let items = display_list(page);
        let painter = EffectPainter::new(device);
        painter
            .prepare(&mut tools, &items, view, (256, 128), &mut context)
            .unwrap();
        vec![designer_render::document::items_scene(
            &items,
            view,
            (256, 128),
            &assets,
            &mut context,
        )]
    })
}

/// Paint the scenes made with a renderer and read the last one back.
fn with_gpu(
    scenes: impl FnOnce(
        &vello::wgpu::Device,
        &vello::wgpu::Queue,
        &mut vello::Renderer,
    ) -> Vec<vello::Scene>,
) -> Vec<u8> {
    all_with_gpu(scenes).pop().unwrap()
}

/// Paint the scenes made with a renderer and read every one back.
fn all_with_gpu(
    scenes: impl FnOnce(
        &vello::wgpu::Device,
        &vello::wgpu::Queue,
        &mut vello::Renderer,
    ) -> Vec<vello::Scene>,
) -> Vec<Vec<u8>> {
    use vello::{AaConfig, RenderParams, Renderer, RendererOptions, wgpu};
    let (device, queue) = pollster::block_on(async {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
            .unwrap();
        adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .unwrap()
    });
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: 256,
            height: 128,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let mut renderer = Renderer::new(&device, RendererOptions::default()).unwrap();
    let mut pictures = Vec::new();
    for scene in &scenes(&device, &queue, &mut renderer) {
        renderer
            .render_to_texture(
                &device,
                &queue,
                scene,
                &texture.create_view(&Default::default()),
                &RenderParams {
                    base_color: vello::peniko::Color::WHITE,
                    width: 256,
                    height: 128,
                    antialiasing_method: AaConfig::Area,
                },
            )
            .unwrap();
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 256 * 128 * 4,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(1024),
                    rows_per_image: Some(128),
                },
            },
            texture.size(),
        );
        queue.submit([encoder.finish()]);
        let (send, receive) = std::sync::mpsc::channel();
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                send.send(result).unwrap()
            });
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(30)),
            })
            .unwrap();
        receive.recv().unwrap().unwrap();
        pictures.push(buffer.slice(..).get_mapped_range().unwrap().to_vec());
    }
    pictures
}

#[test]
#[ignore = "requires a GPU adapter; run scripts/verify.ps1 -Gpu"]
fn text_and_image_render_to_pixels() {
    let mut encoded = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
        2,
        2,
        image::Rgba([255, 0, 0, 255]),
    ))
    .write_to(&mut encoded, image::ImageFormat::Png)
    .unwrap();
    let id = designer_core::AssetId::try_from("0".repeat(64)).unwrap();
    let assets = std::collections::BTreeMap::from([(
        id.clone(),
        designer_core::ImageAsset {
            format: designer_core::ImageFormat::Png,
            width: 2,
            height: 2,
            data: encoded.into_inner().into(),
        },
    )]);
    let p = page(vec![
        node(
            1,
            NodeKind::Text {
                content: "Hello".into(),
                style: designer_core::TextStyle {
                    size: 32.0,
                    ..Default::default()
                },
            },
            Rect::new(10.0, 10.0, 110.0, 50.0),
            vec![],
        ),
        node(
            2,
            NodeKind::Image {
                asset: id,
                scale_mode: designer_core::ImageScaleMode::Stretch,
                corner_radius: 0.0,
            },
            Rect::new(150.0, 10.0, 50.0, 50.0),
            vec![],
        ),
    ]);
    let scene = designer_render::document::page_scene(
        &p,
        ViewTransform::IDENTITY,
        &Default::default(),
        &assets,
        &mut Default::default(),
    );
    // Scenes of plain colors, as the marks drawn while a layer is dragged,
    // must not lose the pictures of the others.
    let marks = designer_render::document::overlay_scene(
        &p,
        ViewTransform::IDENTITY,
        &designer_render::document::CanvasOverlay {
            selection: Some(NodeId(2)),
            ..Default::default()
        },
    );
    let plain = page_scene(
        &sample_document().pages[1],
        ViewTransform::IDENTITY,
        &Default::default(),
    );
    let pixels = render_last(&[&scene, &marks, &plain, &scene]);
    let changed =
        |x: usize, y: usize| pixels[(y * 256 + x) * 4..(y * 256 + x) * 4 + 3] != [255, 255, 255];
    assert!(
        (10..60).any(|y| (10..120).any(|x| changed(x, y))),
        "text box is blank"
    );
    assert!(changed(175, 35), "image box is blank");
    assert!(!changed(240, 100), "background changed");
}

#[test]
#[ignore = "requires a GPU adapter; run scripts/verify.ps1 -Gpu"]
fn a_veil_covers_everything_but_its_node() {
    let square = |id, x| {
        node(
            id,
            NodeKind::Rectangle { corner_radius: 0.0 },
            Rect::new(x, 20.0, 60.0, 60.0),
            vec![],
        )
    };
    let page = page(vec![square(1, 20.0), square(2, 120.0)]);
    let drawn = |veil| {
        let scene = page_scene(
            &page,
            ViewTransform::IDENTITY,
            &designer_render::document::CanvasOverlay {
                veil,
                ..Default::default()
            },
        );
        render_last(&[&scene])
    };
    let at = |pixels: &[u8], x: usize| pixels[(50 * 256 + x) * 4..(50 * 256 + x) * 4 + 3].to_vec();
    let plain = drawn(None);
    let veiled = drawn(Some(designer_render::document::Veil {
        node: NodeId(1),
        color: Color::rgb(255, 0, 0),
    }));
    assert_eq!(at(&veiled, 50), at(&plain, 50), "the node is covered");
    assert_eq!(at(&veiled, 150), [255, 0, 0], "the other one is not");
    assert_eq!(at(&veiled, 230), [255, 0, 0], "nor is what is empty");
}

/// The gray of a pixel painted by [`with_gpu`].
fn gray(pixels: &[u8], x: usize, y: usize) -> u8 {
    pixels[(y * 256 + x) * 4]
}

#[test]
#[ignore = "requires a GPU adapter; run scripts/verify.ps1 -Gpu"]
fn shadows_of_boxes_and_of_other_shapes_look_alike() {
    use designer_core::{Effect, EffectKind};
    let black = Color::rgb(0, 0, 0);
    let square = Rect::new(80.0, 30.0, 60.0, 60.0);
    let drawn = |kind: NodeKind, effect: Effect, fill: Color, scale: f64| {
        let mut layer = node(1, kind, square, vec![]);
        layer.fill = Some(fill);
        layer.effects = vec![effect];
        render_effects(&page(vec![layer]), scale)
    };
    let corner = |x, y| PathSegment::LineTo {
        end: PathPoint { x, y },
    };
    let path = || NodeKind::Path {
        path: PathData {
            start: PathPoint { x: 0.0, y: 0.0 },
            segments: vec![corner(1.0, 0.0), corner(1.0, 1.0), corner(0.0, 1.0)],
            closed: true,
            even_odd: false,
            more: vec![],
        },
    };
    let white = Color::rgb(255, 255, 255);
    let faint = Color { a: 3, ..white };
    for kind in [EffectKind::DropShadow, EffectKind::InnerShadow] {
        for (fill, scale) in [(white, 1.0), (faint, 1.0), (white, 0.5)] {
            let effect = Effect {
                blur: 16.0,
                color: black,
                x: 10.0,
                y: 6.0,
                ..Effect::new(kind)
            };
            // A faint layer casts a faint shadow, so nothing to compare.
            if fill == faint && kind == EffectKind::InnerShadow {
                continue;
            }
            let boxed = drawn(
                NodeKind::Rectangle { corner_radius: 0.0 },
                effect,
                fill,
                scale,
            );
            let other = drawn(path(), effect, fill, scale);
            for y in (2..126).step_by(4) {
                for x in (2..254).step_by(4) {
                    let (a, b) = (gray(&boxed, x, y), gray(&other, x, y));
                    assert!(
                        a.abs_diff(b) <= 10,
                        "{kind:?} {scale} at {x},{y}: {a} for a box, {b} for a path"
                    );
                }
            }
            if fill == white {
                let at = |x: f64, y: f64| gray(&boxed, (x * scale) as usize, (y * scale) as usize);
                let (inside, outside) = (at(84.0, 60.0), at(144.0, 70.0));
                if kind == EffectKind::DropShadow {
                    assert!(inside == 255 && outside < 120, "{inside} {outside}");
                } else {
                    assert!(inside < 120 && outside == 255, "{inside} {outside}");
                }
            }
        }
    }
}

#[test]
#[ignore = "requires a GPU adapter; run scripts/verify.ps1 -Gpu"]
fn blurs_soften_the_layer_or_what_is_behind_it() {
    use designer_core::{Effect, EffectKind};
    let black = Color::rgb(0, 0, 0);
    let bar = |id| {
        let mut bar = node(
            id,
            NodeKind::Rectangle { corner_radius: 0.0 },
            Rect::new(100.0, 0.0, 200.0, 128.0),
            vec![],
        );
        bar.fill = Some(black);
        bar
    };
    let blur = |kind| Effect {
        blur: 16.0,
        ..Effect::new(kind)
    };
    let mut soft = bar(1);
    soft.effects = vec![blur(EffectKind::LayerBlur)];
    let pixels = render_effects(&page(vec![soft]), 1.0);
    // The edge is at half, and it fades on both sides.
    assert!(gray(&pixels, 100, 64).abs_diff(128) < 16);
    assert!(gray(&pixels, 92, 64).abs_diff(214) < 12);
    assert!(gray(&pixels, 108, 64).abs_diff(41) < 12);
    assert!(gray(&pixels, 60, 64) > 252 && gray(&pixels, 140, 64) < 4);

    // Behind a pane, only where the pane is.
    let mut pane = node(
        2,
        NodeKind::Rectangle { corner_radius: 0.0 },
        Rect::new(60.0, 40.0, 80.0, 40.0),
        vec![],
    );
    pane.fill = Some(Color { a: 0, ..black });
    pane.effects = vec![blur(EffectKind::BackgroundBlur)];
    let mut page = page(vec![bar(1), pane]);
    page.background = Color::rgb(255, 255, 255);
    let pixels = render_effects(&page, 1.0);
    assert!(gray(&pixels, 92, 60).abs_diff(214) < 12);
    assert!(gray(&pixels, 108, 60).abs_diff(41) < 12);
    assert_eq!((gray(&pixels, 92, 20), gray(&pixels, 108, 20)), (255, 0));
}

#[test]
#[ignore = "requires a GPU adapter; run scripts/verify.ps1 -Gpu"]
fn gradients_paint_the_colors_the_model_gives() {
    use designer_core::{Gradient, GradientKind, GradientStop};
    let stops = vec![
        // Before the first color and after the last one there is no change.
        GradientStop::new(0.2, Color::rgb(230, 20, 40)),
        GradientStop::new(0.5, Color::rgb(20, 200, 60)),
        GradientStop::new(
            0.9,
            Color {
                a: 40,
                ..Color::rgb(30, 60, 240)
            },
        ),
    ];
    for kind in [
        GradientKind::Linear,
        GradientKind::Radial,
        GradientKind::Angular,
        GradientKind::Free,
    ] {
        // Same proportions as its box, so that every kind keeps its shape.
        let mut layer = node(
            1,
            NodeKind::Rectangle { corner_radius: 0.0 },
            Rect::new(0.0, 0.0, 128.0, 128.0),
            vec![],
        );
        let gradient = Gradient {
            kind,
            angle: 0.0,
            stops: stops.clone(),
        };
        layer.fill = Some(gradient.first_color());
        layer.gradient = Some(gradient.clone());
        let pixels = render_pixels(&page_scene(
            &page(vec![layer]),
            ViewTransform::IDENTITY,
            &Default::default(),
        ));
        for (x, y) in [(6, 30), (20, 30), (64, 30), (100, 90), (40, 100), (120, 70)] {
            let at = (y * 256 + x) * 4;
            let shown = [pixels[at], pixels[at + 1], pixels[at + 2]];
            let wanted = gradient.color_in(
                (x as f64 + 0.5) / 128.0,
                (y as f64 + 0.5) / 128.0,
                128.0,
                128.0,
            );
            let over_white = |channel: u8| {
                let alpha = u32::from(wanted.a);
                ((u32::from(channel) * alpha + 255 * (255 - alpha)) / 255) as u8
            };
            let wanted = [wanted.r, wanted.g, wanted.b].map(over_white);
            assert!(
                shown.iter().zip(wanted).all(|(a, b)| a.abs_diff(b) <= 8),
                "{kind:?} at {x},{y}: {shown:?} instead of {wanted:?}"
            );
        }
        // The layer ends where its box does.
        assert_eq!(pixels[(60 * 256 + 200) * 4..][..3], [255, 255, 255]);
    }
}

#[test]
fn nested_frame_clips_are_inherited_and_limit_hits() {
    let leaf = node(
        3,
        NodeKind::Ellipse,
        Rect::new(0.0, 0.0, 100.0, 100.0),
        vec![],
    );
    let inner = node(
        2,
        NodeKind::Frame {
            clips_content: true,
            corner_radius: 0.0,
        },
        Rect::new(10.0, 10.0, 20.0, 20.0),
        vec![leaf],
    );
    let outer = node(
        1,
        NodeKind::Frame {
            clips_content: true,
            corner_radius: 0.0,
        },
        Rect::new(0.0, 0.0, 25.0, 25.0),
        vec![inner],
    );
    let page = page(vec![outer]);
    let items = display_list(&page);
    assert!(items[0].clips.is_empty());
    assert_eq!(items[1].clips, vec![clip(items[0].bounds)]);
    assert_eq!(
        items[2].clips,
        vec![clip(items[0].bounds), clip(items[1].bounds)]
    );
    assert_eq!(designer_render::document::hit_test(&page, 60.0, 60.0), None);
    assert_eq!(designer_render::document::hit_test(&page, 27.0, 27.0), None);
    let _ = page_scene(
        &page,
        ViewTransform::IDENTITY,
        &designer_render::document::CanvasOverlay::default(),
    );
}

#[test]
fn view_round_trips_and_zoom_preserves_the_pointer_anchor() {
    let mut view = ViewTransform {
        scale: 2.0,
        offset_x: -80.0,
        offset_y: 17.0,
    };
    let screen = view.to_screen(80.0, 60.0);
    assert_eq!(view.to_page(screen.0, screen.1), (80.0, 60.0));
    let anchor = view.to_page(321.0, 123.0);
    for scale in [1.0e-9, 0.001, 0.5, 2.0, 256.0, 1.0e9] {
        view.zoom_about(scale, 321.0, 123.0);
        let actual = view.to_page(321.0, 123.0);
        assert!((actual.0 - anchor.0).abs() < 1e-9);
        assert!((actual.1 - anchor.1).abs() < 1e-9);
        assert!((1.0e-4..=4096.0).contains(&view.scale));
        if (0.001..=256.0).contains(&scale) {
            assert_eq!(view.scale, scale);
        }
    }
}

#[test]
fn children_are_offset_by_every_ancestor_and_painted_after_them() {
    let leaf = node(3, NodeKind::Ellipse, Rect::new(1.0, 2.0, 4.0, 4.0), vec![]);
    let group = node(
        2,
        NodeKind::Group,
        Rect::new(10.0, 20.0, 50.0, 50.0),
        vec![leaf],
    );
    let frame = node(
        1,
        NodeKind::Frame {
            clips_content: false,
            corner_radius: 0.0,
        },
        Rect::new(100.0, 200.0, 300.0, 300.0),
        vec![group],
    );
    let page = page(vec![frame]);

    let items = display_list(&page);
    // The group paints nothing itself but still offsets its child.
    assert_eq!(
        items.iter().map(|item| item.node.0).collect::<Vec<_>>(),
        [1, 3]
    );
    assert_eq!(items[1].bounds, Rect::new(111.0, 222.0, 4.0, 4.0));
    assert_eq!(items[1].shape, Shape::Ellipse);
    assert_eq!(
        absolute_bounds(&page, NodeId(2)),
        Some(Rect::new(110.0, 220.0, 50.0, 50.0))
    );
    assert_eq!(absolute_bounds(&page, NodeId(9)), None);
}

#[test]
fn hidden_nodes_hide_their_subtree_and_unfilled_nodes_paint_nothing() {
    let child = node(2, NodeKind::Ellipse, Rect::new(0.0, 0.0, 1.0, 1.0), vec![]);
    let mut hidden = node(
        1,
        NodeKind::Frame {
            clips_content: false,
            corner_radius: 0.0,
        },
        Rect::new(0.0, 0.0, 9.0, 9.0),
        vec![child],
    );
    hidden.visible = false;
    let mut unfilled = node(3, NodeKind::Ellipse, Rect::new(0.0, 0.0, 1.0, 1.0), vec![]);
    unfilled.fill = None;
    let text = node(
        4,
        NodeKind::Text {
            style: Default::default(),
            content: "hola".into(),
        },
        Rect::new(0.0, 0.0, 1.0, 1.0),
        vec![],
    );
    let page = page(vec![hidden, unfilled, text]);

    assert_eq!(display_list(&page).len(), 1);
    assert!(matches!(display_list(&page)[0].shape, Shape::Text { .. }));
    // A hidden node can still be located, for example to outline a selection.
    assert!(absolute_bounds(&page, NodeId(2)).is_some());
    let _ = page_scene(
        &page,
        ViewTransform::IDENTITY,
        &designer_render::document::CanvasOverlay {
            selection: Some(NodeId(2)),
            ..Default::default()
        },
    );
}

#[test]
fn fit_view_centers_content_without_enlarging_it() {
    let content = Rect::new(100.0, 50.0, 400.0, 200.0);

    let shrunk = fit_view(content, 220.0, 400.0, 10.0);
    assert!((shrunk.scale - 0.5).abs() < 1e-12);
    // Content left edge lands on the margin; vertically it is centered.
    assert!((content.x * shrunk.scale + shrunk.offset_x - 10.0).abs() < 1e-9);
    let top = content.y * shrunk.scale + shrunk.offset_y;
    assert!((top - (400.0 - 100.0) / 2.0).abs() < 1e-9);

    let roomy = fit_view(content, 2000.0, 2000.0, 10.0);
    assert_eq!(roomy.scale, 1.0);

    for (width, height) in [(0.0, 100.0), (15.0, 100.0), (f64::NAN, 100.0)] {
        assert_eq!(
            fit_view(content, width, height, 10.0),
            ViewTransform::IDENTITY
        );
    }
    let empty = Rect::new(0.0, 0.0, 0.0, 10.0);
    assert_eq!(fit_view(empty, 100.0, 100.0, 0.0), ViewTransform::IDENTITY);
}

#[test]
fn content_bounds_cover_all_top_level_nodes() {
    let a = node(
        1,
        NodeKind::Frame {
            clips_content: false,
            corner_radius: 0.0,
        },
        Rect::new(10.0, 20.0, 30.0, 40.0),
        vec![],
    );
    let b = node(
        2,
        NodeKind::Frame {
            clips_content: false,
            corner_radius: 0.0,
        },
        Rect::new(-5.0, 50.0, 10.0, 100.0),
        vec![],
    );
    assert_eq!(
        content_bounds(&page(vec![a, b])),
        Some(Rect::new(-5.0, 20.0, 45.0, 130.0))
    );
    assert_eq!(content_bounds(&page(vec![])), None);
}

#[test]
fn sample_document_builds_a_scene_on_every_page() {
    let document = sample_document();
    for page in &document.pages {
        let items = display_list(page);
        assert_eq!(items.is_empty(), page.nodes.is_empty());
        let view = content_bounds(page)
            .map(|bounds| fit_view(bounds, 800.0, 600.0, 24.0))
            .unwrap_or(ViewTransform::IDENTITY);
        assert!(view.scale.is_finite() && view.scale > 0.0);
        let _ = page_scene(
            page,
            view,
            &designer_render::document::CanvasOverlay {
                selection: items.first().map(|item| item.node),
                ..Default::default()
            },
        );
    }
}

#[test]
fn hit_testing_returns_the_topmost_painted_unlocked_node() {
    use designer_render::document::hit_test;

    let child = node(
        2,
        NodeKind::Ellipse,
        Rect::new(10.0, 10.0, 20.0, 20.0),
        vec![],
    );
    let frame = node(
        1,
        NodeKind::Frame {
            clips_content: false,
            corner_radius: 0.0,
        },
        Rect::new(100.0, 100.0, 100.0, 100.0),
        vec![child],
    );
    let over = node(
        3,
        NodeKind::Rectangle { corner_radius: 0.0 },
        Rect::new(150.0, 150.0, 100.0, 100.0),
        vec![],
    );
    let mut page = page(vec![frame, over]);

    assert_eq!(hit_test(&page, 5.0, 5.0), None);
    assert_eq!(hit_test(&page, 105.0, 105.0), Some(NodeId(1)));
    // The child is offset by its parent and hit before it.
    assert_eq!(hit_test(&page, 120.0, 120.0), Some(NodeId(2)));
    // The corner of the child's bounds is outside the ellipse.
    assert_eq!(hit_test(&page, 111.0, 111.0), Some(NodeId(1)));
    // Later siblings are on top.
    assert_eq!(hit_test(&page, 160.0, 160.0), Some(NodeId(3)));

    page.nodes[1].locked = true;
    assert_eq!(hit_test(&page, 160.0, 160.0), Some(NodeId(1)));
    page.nodes[0].visible = false;
    assert_eq!(hit_test(&page, 120.0, 120.0), None);
    page.nodes[0].visible = true;
    page.nodes[0].fill = None;
    assert_eq!(hit_test(&page, 105.0, 105.0), None);
    assert_eq!(hit_test(&page, 120.0, 120.0), Some(NodeId(2)));
}

#[test]
fn paths_render_and_hit_test_only_inside_their_fill() {
    use designer_render::document::hit_test;

    let triangle = PathData {
        start: PathPoint { x: 0.5, y: 0.0 },
        segments: vec![
            PathSegment::LineTo {
                end: PathPoint { x: 1.0, y: 1.0 },
            },
            PathSegment::LineTo {
                end: PathPoint { x: 0.0, y: 1.0 },
            },
        ],
        closed: true,
        more: Vec::new(),
        even_odd: false,
    };
    let page = page(vec![node(
        1,
        NodeKind::Path { path: triangle },
        Rect::new(0.0, 0.0, 100.0, 100.0),
        vec![],
    )]);

    let items = display_list(&page);
    assert_eq!(items.len(), 1);
    assert!(matches!(&items[0].shape, Shape::Path(_)));
    assert_eq!(hit_test(&page, 50.0, 80.0), Some(NodeId(1)));
    assert_eq!(hit_test(&page, 5.0, 5.0), None);
    let _ = page_scene(
        &page,
        ViewTransform::IDENTITY,
        &designer_render::document::CanvasOverlay::default(),
    );
}

#[test]
fn node_and_ancestor_opacity_combine_for_rendering_and_hit_testing() {
    use designer_render::document::hit_test;

    let mut child = node(
        2,
        NodeKind::Rectangle { corner_radius: 0.0 },
        Rect::new(0.0, 0.0, 100.0, 100.0),
        vec![],
    );
    child.opacity = 0.5;
    child.fill = Some(Color {
        r: 10,
        g: 20,
        b: 30,
        a: 200,
    });
    let mut parent = node(
        1,
        NodeKind::Group,
        Rect::new(0.0, 0.0, 100.0, 100.0),
        vec![child],
    );
    parent.fill = None;
    parent.opacity = 0.5;
    let mut page = page(vec![parent]);

    assert_eq!(display_list(&page)[0].fill.a, 50);
    assert_eq!(hit_test(&page, 50.0, 50.0), Some(NodeId(2)));

    page.nodes[0].opacity = 0.0;
    assert!(display_list(&page).is_empty());
    assert_eq!(hit_test(&page, 50.0, 50.0), None);
}

#[test]
fn animated_opacity_changes_the_rendered_alpha() {
    let node = node(
        1,
        NodeKind::Ellipse,
        Rect::new(0.0, 0.0, 100.0, 100.0),
        vec![],
    );
    let mut page = page(vec![node]);
    page.animation.tracks.push(Track {
        node: NodeId(1),
        property: Property::Opacity,
        keys: vec![
            Keyframe {
                time_ms: 0,
                value: 1.0,
                easing: Easing::Linear,
            },
            Keyframe {
                time_ms: 1000,
                value: 0.0,
                easing: Easing::Linear,
            },
        ],
    });

    assert_eq!(display_list(&page.at_time(500))[0].fill.a, 128);
    assert!(display_list(&page.at_time(1000)).is_empty());
}

#[test]
fn path_hit_testing_matches_the_nonzero_fill_rule() {
    use designer_render::document::hit_test;

    let path = PathData {
        start: PathPoint { x: 0.2, y: 0.2 },
        segments: [
            PathPoint { x: 0.8, y: 0.2 },
            PathPoint { x: 0.8, y: 0.8 },
            PathPoint { x: 0.2, y: 0.8 },
            PathPoint { x: 0.2, y: 0.2 },
            PathPoint { x: 0.8, y: 0.2 },
            PathPoint { x: 0.8, y: 0.8 },
            PathPoint { x: 0.2, y: 0.8 },
        ]
        .into_iter()
        .map(|end| PathSegment::LineTo { end })
        .collect(),
        closed: true,
        more: Vec::new(),
        even_odd: false,
    };
    let page = page(vec![node(
        1,
        NodeKind::Path { path },
        Rect::new(0.0, 0.0, 100.0, 100.0),
        vec![],
    )]);

    assert_eq!(hit_test(&page, 50.0, 50.0), Some(NodeId(1)));
}

#[test]
fn a_view_maps_pixels_back_to_page_points() {
    let view = ViewTransform {
        scale: 0.5,
        offset_x: 20.0,
        offset_y: -10.0,
    };
    assert_eq!(view.to_page(20.0, -10.0), (0.0, 0.0));
    assert_eq!(view.to_page(70.0, 40.0), (100.0, 100.0));
}

#[test]
fn open_stroke_hits_in_document_units_and_frame_border_follows_children() {
    let mut path = node(
        2,
        NodeKind::Path {
            path: PathData {
                start: PathPoint { x: 0.0, y: 0.5 },
                segments: vec![PathSegment::LineTo {
                    end: PathPoint { x: 1.0, y: 0.5 },
                }],
                closed: false,
                more: Vec::new(),
                even_odd: false,
            },
        },
        Rect::new(10.0, 10.0, 80.0, 20.0),
        vec![],
    );
    path.fill = None;
    path.stroke = Some(designer_core::Stroke {
        color: Color::rgb(0, 0, 0),
        width: 4.0,
        align: Default::default(),
        sides: Default::default(),
    });
    let page_path = page(vec![path.clone()]);
    assert_eq!(
        designer_render::document::hit_test(&page_path, 50.0, 21.9),
        Some(NodeId(2))
    );
    assert_eq!(
        designer_render::document::hit_test(&page_path, 50.0, 22.1),
        None
    );
    assert_eq!(
        designer_render::document::hit_test(&page_path, 8.1, 20.0),
        Some(NodeId(2))
    );
    let mut frame = node(
        1,
        NodeKind::Frame {
            clips_content: true,
            corner_radius: 0.0,
        },
        Rect::new(0.0, 0.0, 100.0, 100.0),
        vec![path],
    );
    frame.stroke = Some(designer_core::Stroke {
        color: Color::rgb(1, 2, 3),
        width: 6.0,
        align: Default::default(),
        sides: Default::default(),
    });
    frame.opacity = 0.5;
    let page = page(vec![frame]);
    let items = display_list(&page);
    assert_eq!(items.last().unwrap().node, NodeId(1));
    assert!(items.last().unwrap().clips.is_empty());
    assert_eq!(items.last().unwrap().fill.a, 128);
    assert_eq!(items[1].clips.len(), 1);
    assert_eq!(
        designer_render::document::hit_test(&page, -2.9, 50.0),
        Some(NodeId(1))
    );
    let _ = page_scene(
        &page,
        ViewTransform::IDENTITY,
        &designer_render::document::CanvasOverlay::default(),
    );
}

#[test]
fn consecutive_items_share_their_frame_clips() {
    let leaves = (10..410)
        .map(|id| {
            node(
                id,
                NodeKind::Rectangle { corner_radius: 4.0 },
                Rect::new(0.0, 0.0, 10.0, 10.0),
                vec![],
            )
        })
        .collect();
    let clipping = || NodeKind::Frame {
        clips_content: true,
        corner_radius: 0.0,
    };
    let bounds = Rect::new(0.0, 0.0, 100.0, 100.0);
    let inner = node(3, clipping(), bounds, leaves);
    let middle = node(2, clipping(), bounds, vec![inner]);
    let scene = designer_render::document::page_scene(
        &page(vec![node(1, clipping(), bounds, vec![middle])]),
        ViewTransform::IDENTITY,
        &Default::default(),
        &Default::default(),
        &mut Default::default(),
    );
    // Vello counts a begin and an end for each clip: three frames, not 400 x 3.
    assert_eq!(scene.encoding().n_clips, 6);
    assert_eq!(scene.encoding().n_open_clips, 0);
}

#[test]
fn borders_on_some_sides_follow_the_corners_and_the_alignment() {
    use designer_core::{Stroke, StrokeAlign, StrokeSides};
    use designer_render::document::{Shape, hit_test};
    let mut card = node(
        1,
        NodeKind::Frame {
            clips_content: true,
            corner_radius: 8.0,
        },
        Rect::new(0.0, 0.0, 100.0, 50.0),
        vec![node(
            2,
            NodeKind::Rectangle { corner_radius: 0.0 },
            Rect::new(0.0, 0.0, 100.0, 50.0),
            vec![],
        )],
    );
    card.fill = None;
    card.stroke = Some(Stroke {
        color: Color::rgb(0, 0, 0),
        width: 4.0,
        align: StrokeAlign::Inside,
        sides: StrokeSides {
            bottom: true,
            top: false,
            right: false,
            left: false,
        },
    });
    let p = page(vec![card]);
    let items = display_list(&p);
    assert_eq!(
        items[0].clips[0].corner_radius, 8.0,
        "children are cut round"
    );
    let border = items.last().unwrap();
    assert_eq!(border.bounds, Rect::new(2.0, 2.0, 96.0, 46.0));
    assert_eq!(border.shape, Shape::Rectangle { corner_radius: 6.0 });
    assert_eq!(hit_test(&p, 50.0, 47.0), Some(NodeId(1)), "on the border");
    assert_eq!(hit_test(&p, 50.0, 1.0), Some(NodeId(2)), "no line on top");
}

#[test]
fn a_hole_in_a_path_lets_the_click_through() {
    use designer_core::{PathContour, PathData, PathPoint, PathSegment};
    use designer_render::document::hit_test;
    let square = |from: f64, to: f64| {
        let end = |x, y| PathSegment::LineTo {
            end: PathPoint { x, y },
        };
        (
            PathPoint { x: from, y: from },
            vec![end(to, from), end(to, to), end(from, to)],
        )
    };
    let (start, segments) = square(0.0, 1.0);
    let (hole, hole_segments) = square(0.25, 0.75);
    let path = PathData {
        start,
        segments,
        closed: true,
        more: vec![PathContour {
            start: hole,
            segments: hole_segments,
            closed: true,
        }],
        even_odd: true,
    };
    let p = page(vec![node(
        1,
        NodeKind::Path { path },
        Rect::new(0.0, 0.0, 40.0, 40.0),
        vec![],
    )]);
    assert_eq!(hit_test(&p, 5.0, 5.0), Some(NodeId(1)));
    assert_eq!(hit_test(&p, 20.0, 20.0), None);
}

#[test]
#[ignore = "requires a GPU adapter; run scripts/verify.ps1 -Gpu"]
fn strong_blurs_do_not_show_their_pixels() {
    use designer_core::{Effect, EffectKind};
    let mut bar = node(
        1,
        NodeKind::Rectangle { corner_radius: 0.0 },
        Rect::new(128.0, -500.0, 1000.0, 1000.0),
        vec![],
    );
    bar.fill = Some(Color::rgb(0, 0, 0));
    let mut pane = node(
        2,
        NodeKind::Rectangle { corner_radius: 0.0 },
        Rect::new(-40.0, -40.0, 400.0, 300.0),
        vec![],
    );
    pane.fill = Some(Color {
        a: 0,
        ..Color::rgb(0, 0, 0)
    });
    pane.effects = vec![Effect {
        blur: 80.0,
        ..Effect::new(EffectKind::BackgroundBlur)
    }];
    let mut page = page(vec![bar, pane]);
    page.background = Color::rgb(255, 255, 255);
    let pixels = render_effects(&page, 1.0);
    let row: Vec<f64> = (0..256)
        .map(|x| {
            (32..96)
                .map(|y| f64::from(gray(&pixels, x, y)))
                .sum::<f64>()
                / 64.0
        })
        .collect();
    // The integral of the bell curve, added up in small steps.
    let bell = |x: f64| (-0.5 * (x / 40.0).powi(2)).exp() / (40.0 * std::f64::consts::TAU.sqrt());
    let mut covered = (-200..0).map(|x| bell(f64::from(x) - 127.5)).sum::<f64>();
    let mut worst = (0, 0.0);
    for (x, value) in row.iter().enumerate() {
        covered += bell(x as f64 + 0.5 - 128.0);
        let off = (value - 255.0 * (1.0 - covered)).abs();
        if off > worst.1 {
            worst = (x, off);
        }
    }
    // Every change of slope is as gradual as in the curve.
    let bend = (2..254)
        .map(|x| (row[x - 2] - 2.0 * row[x] + row[x + 2]).abs())
        .fold(0.0, f64::max);
    assert!(worst.1 < 3.0 && bend < 1.2, "{worst:?} {bend}");
}

#[test]
#[ignore = "requires a GPU adapter; run scripts/verify.ps1 -Gpu"]
fn a_strong_blur_leaves_the_ones_near_it_as_they_are() {
    use designer_core::{Effect, EffectKind};
    let mut bar = node(
        1,
        NodeKind::Rectangle { corner_radius: 0.0 },
        Rect::new(40.0, 0.0, 30.0, 256.0),
        vec![],
    );
    bar.fill = Some(Color::rgb(0, 0, 0));
    let glass = |id, bounds, blur| {
        let mut pane = node(
            id,
            NodeKind::Rectangle { corner_radius: 0.0 },
            bounds,
            vec![],
        );
        pane.fill = Some(Color {
            a: 0,
            ..Color::rgb(0, 0, 0)
        });
        pane.effects = vec![Effect {
            blur,
            ..Effect::new(EffectKind::BackgroundBlur)
        }];
        pane
    };
    let weak = glass(2, Rect::new(10.0, 10.0, 100.0, 60.0), 10.0);
    let strong = glass(3, Rect::new(10.0, 90.0, 100.0, 60.0), 140.0);
    let show = |nodes| {
        let mut page = page(nodes);
        page.background = Color::rgb(255, 255, 255);
        render_effects(&page, 1.0)
    };
    let alone = show(vec![bar.clone(), weak.clone()]);
    let both = show(vec![bar, weak, strong]);
    let worst = (12..68)
        .flat_map(|y| (12..108).map(move |x| (x, y)))
        .map(|(x, y)| (f64::from(gray(&alone, x, y)) - f64::from(gray(&both, x, y))).abs())
        .fold(0.0, f64::max);
    assert!(worst <= 1.0, "{worst}");
}

/// A page whose layers paint out of their boxes in every way there is.
fn page_that_overflows() -> Page {
    use designer_core::{
        Effect, EffectKind, Stroke, StrokeAlign, TextAlign, TextSizing, TextStyle,
    };
    let ink = |mut node: SharedNode, color| {
        node.fill = Some(color);
        node
    };
    let (red, green, blue) = (
        Color::rgb(220, 40, 40),
        Color::rgb(30, 160, 80),
        Color::rgb(40, 80, 220),
    );
    let square = NodeKind::Rectangle { corner_radius: 0.0 };
    let mut outlined = ink(
        node(1, square.clone(), Rect::new(20.0, 20.0, 60.0, 40.0), vec![]),
        red,
    );
    outlined.stroke = Some(Stroke {
        color: blue,
        width: 24.0,
        align: StrokeAlign::Outside,
        sides: Default::default(),
    });
    let words = |id, align, sizing, bounds| {
        let style = TextStyle {
            size: 24.0,
            align,
            sizing,
            ..Default::default()
        };
        let content = "Some words wider than their box".into();
        ink(
            node(id, NodeKind::Text { content, style }, bounds, vec![]),
            green,
        )
    };
    let start = PathPoint { x: 0.0, y: 0.0 };
    let curve = PathData {
        start,
        segments: vec![PathSegment::CubicTo {
            control1: PathPoint { x: -2.0, y: 3.0 },
            control2: PathPoint { x: 3.0, y: 3.0 },
            end: PathPoint { x: 1.0, y: 0.0 },
        }],
        closed: true,
        more: Vec::new(),
        even_odd: false,
    };
    let effect = |id, kind, bounds, effects| {
        let mut node = ink(node(id, kind, bounds, vec![]), blue);
        node.effects = effects;
        node
    };
    let shadow = Effect {
        blur: 30.0,
        x: 40.0,
        y: 30.0,
        spread: 6.0,
        color: red,
        ..Effect::new(EffectKind::DropShadow)
    };
    let soft = Effect {
        blur: 24.0,
        ..Effect::new(EffectKind::LayerBlur)
    };
    let frame = |id, clips_content, bounds, children| {
        let kind = NodeKind::Frame {
            clips_content,
            corner_radius: 12.0,
        };
        ink(node(id, kind, bounds, children), Color::rgb(230, 230, 210))
    };
    let child = |id, bounds| ink(node(id, square.clone(), bounds, vec![]), red);
    page(vec![
        outlined,
        words(
            2,
            TextAlign::Left,
            TextSizing::AutoWidth,
            Rect::new(130.0, 20.0, 20.0, 10.0),
        ),
        words(
            3,
            TextAlign::Center,
            TextSizing::Fixed,
            Rect::new(560.0, 20.0, 30.0, 10.0),
        ),
        node(
            4,
            NodeKind::Path { path: curve },
            Rect::new(60.0, 180.0, 60.0, 40.0),
            vec![],
        ),
        effect(
            5,
            square.clone(),
            Rect::new(260.0, 180.0, 50.0, 40.0),
            vec![shadow],
        ),
        effect(
            6,
            NodeKind::Ellipse,
            Rect::new(400.0, 180.0, 70.0, 40.0),
            vec![shadow],
        ),
        effect(
            7,
            square.clone(),
            Rect::new(560.0, 200.0, 50.0, 40.0),
            vec![soft],
        ),
        frame(
            8,
            false,
            Rect::new(60.0, 360.0, 60.0, 40.0),
            vec![child(9, Rect::new(120.0, 20.0, 80.0, 60.0))],
        ),
        frame(
            10,
            true,
            Rect::new(360.0, 360.0, 80.0, 60.0),
            vec![child(11, Rect::new(40.0, 20.0, 200.0, 30.0))],
        ),
    ])
}

#[test]
fn only_what_is_in_view_is_drawn() {
    use designer_render::visible::visible_items;
    let page = page_that_overflows();
    let at = |x: f64, y: f64| ViewTransform {
        scale: 1.0,
        offset_x: -x,
        offset_y: -y,
    };
    let ids = |x, y, size| -> Vec<u64> {
        let mut ids: Vec<_> = visible_items(&page, at(x, y), size)
            .iter()
            .map(|item| item.node.0)
            .collect();
        ids.dedup();
        ids
    };
    // Everything, in the same order.
    assert_eq!(
        visible_items(&page, at(-500.0, -500.0), (2000, 2000)),
        display_list(&page)
    );
    assert!(ids(3000.0, 3000.0, (100, 100)).is_empty());
    // The outline, out of the box.
    assert!(ids(85.0, 30.0, (4, 4)).contains(&1));
    assert!(!ids(130.0, 30.0, (4, 4)).contains(&1));
    // Letters far from a box that is too narrow for them.
    assert!(ids(300.0, 20.0, (40, 20)).contains(&2));
    // What a frame holds out of it, unless it clips.
    assert!(ids(200.0, 390.0, (30, 30)).contains(&9));
    assert!(!ids(500.0, 385.0, (30, 20)).contains(&11));
}

#[test]
#[ignore = "requires a GPU adapter; run scripts/verify.ps1 -Gpu"]
fn leaving_out_what_is_not_seen_does_not_change_a_pixel() {
    use designer_core::{Effect, EffectKind};
    use designer_render::{
        document::items_scene,
        effects::{EffectPainter, Tools},
        visible::visible_items,
    };
    let plain = page_that_overflows();
    let mut glass = plain.clone();
    let mut pane = node(
        20,
        NodeKind::Rectangle { corner_radius: 8.0 },
        Rect::new(100.0, 100.0, 420.0, 200.0),
        vec![],
    );
    pane.fill = Some(Color {
        a: 40,
        ..Color::rgb(255, 255, 255)
    });
    pane.effects = vec![Effect {
        blur: 40.0,
        ..Effect::new(EffectKind::BackgroundBlur)
    }];
    glass.nodes.push(pane);
    let size = (256, 128);
    let mut cases = Vec::new();
    for page in [&plain, &glass] {
        for (scale, step) in [(0.5, 170.0), (1.0, 97.0), (4.0, 61.0)] {
            for index in 0..14 {
                let (x, y) = (
                    f64::from(index % 7) * step,
                    f64::from(index / 7) * step * 1.7,
                );
                let view = ViewTransform {
                    scale,
                    offset_x: -(x - 20.0) * scale,
                    offset_y: -(y - 10.0) * scale,
                };
                cases.push((page, view));
            }
        }
    }
    let pictures = all_with_gpu(|device, queue, renderer| {
        let painter = EffectPainter::new(device);
        let assets = Default::default();
        let mut tools = Tools {
            device,
            queue,
            renderer,
            assets: &assets,
        };
        let mut scenes = Vec::new();
        for (page, view) in &cases {
            // The scenes are painted later, so none may lose its pictures to
            // make room for those of another view.
            let mut context = designer_render::RenderContext::default();
            for items in [display_list(page), visible_items(page, *view, size)] {
                painter
                    .prepare(&mut tools, &items, *view, size, &mut context)
                    .unwrap();
                scenes.push(items_scene(&items, *view, size, &assets, &mut context));
            }
        }
        scenes
    });
    let mut painted = 0;
    for (pair, (_, view)) in pictures.chunks(2).zip(&cases) {
        let differ = pair[0]
            .chunks(4)
            .zip(pair[1].chunks(4))
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(differ, 0, "{view:?}");
        painted += usize::from(pair[0].chunks(4).any(|pixel| pixel[..3] != [255; 3]));
    }
    assert!(
        painted > cases.len() / 2,
        "only {painted} views had something"
    );
}

#[test]
#[ignore = "requires a GPU adapter; run scripts/verify.ps1 -Gpu"]
fn a_picture_in_blocks_looks_like_the_whole_one() {
    use designer_render::document::items_scene;
    // Smooth, so that where blocks join wrongly there is a step.
    let color = |x: f64, y: f64| {
        [
            (60.0 + x / 1400.0 * 180.0).round() as u8,
            (60.0 + y / 1100.0 * 180.0).round() as u8,
            120,
        ]
    };
    let picture = image::RgbImage::from_fn(1400, 1100, |x, y| {
        image::Rgb(color(f64::from(x) + 0.5, f64::from(y) + 0.5))
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(picture)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    let (id, asset) = designer_core::images::inspect(bytes.get_ref()).unwrap();
    let assets = std::collections::BTreeMap::from([(id.clone(), asset)]);
    let kind = NodeKind::Image {
        asset: id,
        scale_mode: designer_core::ImageScaleMode::Stretch,
        corner_radius: 0.0,
    };
    let bounds = Rect::new(0.0, 0.0, 1400.0, 1100.0);
    let page = page(vec![node(1, kind, bounds, vec![])]);
    let items = display_list(&page);
    // Over the joins, between pixels, and with several sizes.
    let views: Vec<_> = [
        (1.0, 420.0, 450.0),
        (1.0, 400.37, 440.71),
        (0.73, 380.2, 430.9),
        (0.41, 200.6, 300.3),
        (0.13, 0.0, 0.0),
        (3.3, 480.4, 490.6),
        (40.0, 501.0, 502.5),
    ]
    .map(|(scale, x, y): (f64, f64, f64)| ViewTransform {
        scale,
        offset_x: -x * scale,
        offset_y: -y * scale,
    })
    .into();
    let mut context = designer_render::RenderContext::default();
    let pictures = all_with_gpu(|_, _, _| {
        views
            .iter()
            .map(|view| items_scene(&items, *view, (256, 128), &assets, &mut context))
            .collect()
    });
    for (pixels, view) in pictures.iter().zip(&views) {
        for (index, pixel) in pixels.chunks(4).enumerate() {
            let (x, y) = (index % 256, index / 256);
            let (page_x, page_y) = view.to_page(x as f64 + 0.5, y as f64 + 0.5);
            let edge = 2.0 / view.scale;
            if page_x > 1400.0 - edge || page_y > 1100.0 - edge {
                continue;
            }
            let wanted = color(page_x, page_y);
            let off = (0..3)
                .map(|channel| pixel[channel].abs_diff(wanted[channel]))
                .max();
            assert!(off <= Some(2), "{view:?} {x},{y}: {pixel:?} {wanted:?}");
        }
    }
}

#[test]
#[ignore = "requires a GPU adapter; run scripts/verify.ps1 -Gpu"]
fn many_large_pictures_are_all_drawn() {
    use designer_render::document::items_scene;
    let mut assets = std::collections::BTreeMap::new();
    let nodes = (0..8u8)
        .map(|index| {
            let ink = image::Rgb([200 - index * 20, 40 + index * 20, 90]);
            let mut bytes = std::io::Cursor::new(Vec::new());
            image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(4200, 3100, ink))
                .write_to(&mut bytes, image::ImageFormat::Png)
                .unwrap();
            let (id, asset) = designer_core::images::inspect(bytes.get_ref()).unwrap();
            assets.insert(id.clone(), asset);
            let kind = NodeKind::Image {
                asset: id,
                scale_mode: designer_core::ImageScaleMode::Fill,
                corner_radius: 0.0,
            };
            let place = (f64::from(index % 4) * 64.0, f64::from(index / 4) * 64.0);
            node(
                u64::from(index) + 1,
                kind,
                Rect::new(place.0, place.1, 60.0, 60.0),
                vec![],
            )
        })
        .collect();
    let page = page(nodes);
    let mut context = designer_render::RenderContext::default();
    let pixels = with_gpu(|_, _, _| {
        vec![items_scene(
            &display_list(&page),
            ViewTransform::IDENTITY,
            (256, 128),
            &assets,
            &mut context,
        )]
    });
    for index in 0..8usize {
        let at = ((index / 4 * 64 + 30) * 256 + index % 4 * 64 + 30) * 4;
        let ink = [200 - index as u8 * 20, 40 + index as u8 * 20, 90];
        assert_eq!(pixels[at..at + 3], ink, "picture {index}");
    }
}

#[test]
fn a_thin_line_is_hit_from_near_but_the_border_of_something_filled_is_not() {
    use designer_render::document::hit_near;
    let line = |id, fill| {
        let kind = NodeKind::Path {
            path: PathData {
                start: PathPoint { x: 0.0, y: 0.5 },
                segments: vec![PathSegment::LineTo {
                    end: PathPoint { x: 1.0, y: 0.5 },
                }],
                closed: false,
                more: Vec::new(),
                even_odd: false,
            },
        };
        let mut path = node(id, kind, Rect::new(10.0, 10.0, 80.0, 20.0), vec![]);
        path.fill = fill;
        path.stroke = Some(designer_core::Stroke {
            color: Color::rgb(0, 0, 0),
            width: 1.0,
            align: Default::default(),
            sides: Default::default(),
        });
        page(vec![path])
    };
    let thin = line(2, None);
    assert_eq!(hit_near(&thin, 50.0, 25.0, 0.0), None);
    assert_eq!(hit_near(&thin, 50.0, 25.0, 6.0), Some(NodeId(2)));
    assert_eq!(hit_near(&thin, 50.0, 27.0, 6.0), None);
    let filled = line(3, Some(Color::rgb(1, 2, 3)));
    assert_eq!(hit_near(&filled, 50.0, 25.0, 6.0), None);
}
