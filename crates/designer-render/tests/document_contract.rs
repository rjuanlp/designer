//! Display-list contract tests. They need no GPU.
use designer_core::{
    Animation, Color, Easing, Keyframe, Node, NodeId, NodeKind, Page, PageId, PathData, PathPoint,
    PathSegment, Property, Prototype, Rect, Track, sample_document,
};
use designer_render::document::{
    Shape, ViewTransform, absolute_bounds, content_bounds, display_list, fit_view, page_scene,
};

fn node(id: u64, kind: NodeKind, bounds: Rect, children: Vec<Node>) -> Node {
    Node {
        stroke: None,
        id: NodeId(id),
        name: String::new(),
        kind,
        bounds,
        fill: Some(Color::rgb(1, 2, 3)),
        opacity: 1.0,
        visible: true,
        locked: false,
        children,
    }
}

fn page(nodes: Vec<Node>) -> Page {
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
        },
        Rect::new(10.0, 10.0, 20.0, 20.0),
        vec![leaf],
    );
    let outer = node(
        1,
        NodeKind::Frame {
            clips_content: true,
        },
        Rect::new(0.0, 0.0, 25.0, 25.0),
        vec![inner],
    );
    let page = page(vec![outer]);
    let items = display_list(&page);
    assert!(items[0].clips.is_empty());
    assert_eq!(items[1].clips, vec![items[0].bounds]);
    assert_eq!(items[2].clips, vec![items[0].bounds, items[1].bounds]);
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
    for scale in [0.001, 0.5, 2.0, 100.0] {
        view.zoom_about(scale, 321.0, 123.0);
        let actual = view.to_page(321.0, 123.0);
        assert!((actual.0 - anchor.0).abs() < 1e-9);
        assert!((actual.1 - anchor.1).abs() < 1e-9);
        assert!((0.05..=64.0).contains(&view.scale));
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
fn hidden_nodes_hide_their_subtree_and_unfilled_or_text_nodes_paint_nothing() {
    let child = node(2, NodeKind::Ellipse, Rect::new(0.0, 0.0, 1.0, 1.0), vec![]);
    let mut hidden = node(
        1,
        NodeKind::Frame {
            clips_content: false,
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

    assert!(display_list(&page).is_empty());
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
        },
        Rect::new(10.0, 20.0, 30.0, 40.0),
        vec![],
    );
    let b = node(
        2,
        NodeKind::Frame {
            clips_content: false,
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
            },
        },
        Rect::new(10.0, 10.0, 80.0, 20.0),
        vec![],
    );
    path.fill = None;
    path.stroke = Some(designer_core::Stroke {
        color: Color::rgb(0, 0, 0),
        width: 4.0,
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
        },
        Rect::new(0.0, 0.0, 100.0, 100.0),
        vec![path],
    );
    frame.stroke = Some(designer_core::Stroke {
        color: Color::rgb(1, 2, 3),
        width: 6.0,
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
