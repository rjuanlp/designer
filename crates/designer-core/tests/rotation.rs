//! Turned layers in the document: what keeps its place, and what the layouts
//! make of them.
use designer_core::{
    AutoLayout, Color, Document, Easing, NodeId, NodeKind, NodeLayout, Operation, Page, PageId,
    Placement, Property, Rect,
};

const PAGE: PageId = PageId(1);

fn add(parent: Option<u64>, kind: NodeKind, bounds: Rect) -> Operation {
    Operation::AddNode {
        page: PAGE,
        parent: parent.map(NodeId),
        name: "n".into(),
        kind,
        bounds,
        fill: Some(Color::rgb(1, 2, 3)),
    }
}

fn frame() -> NodeKind {
    NodeKind::Frame {
        clips_content: false,
        corner_radius: 0.0,
    }
}

fn turn(node: u64, rotation: f64) -> Operation {
    Operation::SetRotation {
        page: PAGE,
        node: NodeId(node),
        rotation,
    }
}

fn made(operations: &[Operation]) -> Document {
    Document::empty("d").transact(operations).unwrap().0
}

fn page(document: &Document) -> &Page {
    document.page(PAGE).unwrap()
}

fn same(a: Placement, b: Placement) {
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
    let angle = (a.angle - b.angle).rem_euclid(360.0);
    assert!(
        near(a.area.x, b.area.x)
            && near(a.area.y, b.area.y)
            && near(a.area.width, b.area.width)
            && near(a.area.height, b.area.height)
            && (near(angle, 0.0) || near(angle, 360.0)),
        "{a:?} is not {b:?}"
    );
}

const BOX: NodeKind = NodeKind::Rectangle { corner_radius: 0.0 };

#[test]
fn a_straight_layer_is_saved_as_before_and_a_turned_one_comes_back() {
    let straight = made(&[add(None, BOX, Rect::new(0.0, 0.0, 10.0, 10.0))]);
    let saved = serde_json::to_string(&straight).unwrap();
    assert!(!saved.contains("rotation"));
    let turned = straight.transact(&[turn(1, 30.0)]).unwrap().0;
    let saved = serde_json::to_string(&turned).unwrap();
    assert_eq!(serde_json::from_str::<Document>(&saved).unwrap(), turned);
    for wrong in [f64::NAN, f64::INFINITY, 1e6] {
        assert!(straight.transact(&[turn(1, wrong)]).is_err());
    }
}

#[test]
fn a_layer_stays_where_it_is_when_it_leaves_or_enters_a_turned_frame() {
    let document = made(&[
        add(None, frame(), Rect::new(100.0, 50.0, 300.0, 200.0)),
        add(Some(1), BOX, Rect::new(20.0, 30.0, 80.0, 40.0)),
        turn(1, 25.0),
        turn(2, 10.0),
        Operation::SetKeyframe {
            page: PAGE,
            node: NodeId(2),
            property: Property::Rotation,
            time_ms: 0,
            value: 10.0,
            easing: Easing::Linear,
        },
    ]);
    let before = page(&document).placement(NodeId(2)).unwrap();
    assert_eq!(before.angle, 35.0);
    let out = Operation::MoveNode {
        page: PAGE,
        node: NodeId(2),
        parent: None,
        index: None,
    };
    let outside = document.transact(&[out]).unwrap().0;
    same(page(&outside).placement(NodeId(2)).unwrap(), before);
    // The key turned with it.
    same(
        page(&outside).at_time(0).placement(NodeId(2)).unwrap(),
        before,
    );
    let back = Operation::MoveNode {
        page: PAGE,
        node: NodeId(2),
        parent: Some(NodeId(1)),
        index: None,
    };
    let inside = outside.transact(&[back]).unwrap().0;
    same(page(&inside).placement(NodeId(2)).unwrap(), before);
}

#[test]
fn grouping_and_ungrouping_moves_nothing() {
    let document = made(&[
        add(None, BOX, Rect::new(0.0, 0.0, 100.0, 20.0)),
        add(None, BOX, Rect::new(150.0, 40.0, 50.0, 50.0)),
        turn(1, 90.0),
    ]);
    let group = Operation::GroupNodes {
        page: PAGE,
        nodes: vec![NodeId(1), NodeId(2)],
        name: "g".into(),
    };
    let grouped = document.transact(&[group]).unwrap().0;
    // It covers the turned layer as it is seen.
    assert_eq!(
        page(&grouped).node(NodeId(3)).unwrap().bounds,
        Rect::new(40.0, -40.0, 160.0, 130.0)
    );
    let turned = grouped.transact(&[turn(3, 40.0)]).unwrap().0;
    let before = [1, 2].map(|id| page(&turned).placement(NodeId(id)).unwrap());
    let apart = turned
        .transact(&[Operation::UngroupNode {
            page: PAGE,
            node: NodeId(3),
        }])
        .unwrap()
        .0;
    for (id, before) in [1, 2].into_iter().zip(before) {
        same(page(&apart).placement(NodeId(id)).unwrap(), before);
    }
}

#[test]
fn a_turned_group_fits_what_moves_in_it_without_moving_the_rest() {
    let document = made(&[
        add(None, NodeKind::Group, Rect::new(0.0, 0.0, 100.0, 100.0)),
        add(Some(1), BOX, Rect::new(0.0, 0.0, 20.0, 20.0)),
        add(Some(1), BOX, Rect::new(80.0, 80.0, 20.0, 20.0)),
        turn(1, 30.0),
    ]);
    let before = page(&document).placement(NodeId(2)).unwrap();
    let moved = document
        .transact(&[Operation::SetBounds {
            page: PAGE,
            node: NodeId(3),
            bounds: Rect::new(180.0, 80.0, 20.0, 20.0),
        }])
        .unwrap()
        .0;
    assert_eq!(page(&moved).node(NodeId(1)).unwrap().bounds.width, 200.0);
    same(page(&moved).placement(NodeId(2)).unwrap(), before);
}

#[test]
fn an_auto_layout_gives_a_turned_layer_the_room_it_shows() {
    let layout = NodeLayout {
        auto: Some(AutoLayout {
            gap: 10.0,
            ..AutoLayout::default()
        }),
        ..NodeLayout::default()
    };
    let document = made(&[
        add(None, frame(), Rect::new(0.0, 0.0, 10.0, 10.0)),
        add(Some(1), BOX, Rect::new(0.0, 0.0, 100.0, 20.0)),
        add(Some(1), BOX, Rect::new(0.0, 0.0, 30.0, 30.0)),
        turn(2, 90.0),
        Operation::SetLayout {
            page: PAGE,
            node: NodeId(1),
            layout,
        },
    ]);
    let shown = page(&document).placement(NodeId(2)).unwrap().around();
    let next = page(&document).placement(NodeId(3)).unwrap().area;
    assert_eq!((shown.width, shown.height), (20.0, 100.0));
    assert_eq!(next.x, shown.x + shown.width + 10.0);
    let around = page(&document).node(NodeId(1)).unwrap().bounds;
    assert!(around.height >= 100.0);
}

#[test]
fn stretching_a_group_stretches_a_turned_layer_as_it_is_seen() {
    let document = made(&[
        add(None, NodeKind::Group, Rect::new(0.0, 0.0, 100.0, 100.0)),
        add(Some(1), BOX, Rect::new(0.0, 40.0, 100.0, 20.0)),
        turn(2, 90.0),
    ]);
    let wide = document
        .transact(&[Operation::SetBounds {
            page: PAGE,
            node: NodeId(1),
            bounds: Rect::new(0.0, 0.0, 200.0, 100.0),
        }])
        .unwrap()
        .0;
    let shown = page(&wide).placement(NodeId(2)).unwrap().around();
    assert!((shown.width - 40.0).abs() < 1e-9 && (shown.height - 100.0).abs() < 1e-9);
}

#[test]
fn a_layer_goes_around_more_than_once_in_time() {
    let key = |time_ms, value| Operation::SetKeyframe {
        page: PAGE,
        node: NodeId(1),
        property: Property::Rotation,
        time_ms,
        value,
        easing: Easing::Linear,
    };
    let document = made(&[
        add(None, BOX, Rect::new(0.0, 0.0, 10.0, 10.0)),
        key(0, 0.0),
        key(1000, 720.0),
    ]);
    let at = |time| page(&document).at_time(time).nodes[0].rotation;
    assert_eq!((at(250), at(1000)), (180.0, 720.0));
}
