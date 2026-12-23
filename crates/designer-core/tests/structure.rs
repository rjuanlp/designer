//! Changing containers, grouping, and the order and copies of pages.
use designer_core::*;

const PAGE: PageId = PageId(1);

fn add(parent: Option<u64>, kind: NodeKind, bounds: Rect) -> Operation {
    Operation::AddNode {
        page: PAGE,
        parent: parent.map(NodeId),
        name: "n".into(),
        kind,
        bounds,
        fill: None,
    }
}

fn frame() -> NodeKind {
    NodeKind::Frame {
        clips_content: true,
        corner_radius: 0.0,
    }
}

fn moved(node: u64, parent: Option<u64>, index: Option<usize>) -> Operation {
    Operation::MoveNode {
        page: PAGE,
        node: NodeId(node),
        parent: parent.map(NodeId),
        index,
    }
}

fn group(nodes: &[u64]) -> Operation {
    Operation::GroupNodes {
        page: PAGE,
        nodes: nodes.iter().copied().map(NodeId).collect(),
        name: "Grupo".into(),
    }
}

fn key(node: u64, value: f64) -> Operation {
    Operation::SetKeyframe {
        page: PAGE,
        node: NodeId(node),
        property: Property::X,
        time_ms: 0,
        value,
        easing: Easing::Linear,
    }
}

/// Frame 1 at (100, 50) with 2 and 3; 4 beside it.
fn document() -> Document {
    Document::empty("d")
        .transact(&[
            add(None, frame(), Rect::new(100.0, 50.0, 200.0, 100.0)),
            add(
                Some(1),
                NodeKind::Ellipse,
                Rect::new(10.0, 10.0, 20.0, 20.0),
            ),
            add(
                Some(1),
                NodeKind::Ellipse,
                Rect::new(50.0, 30.0, 20.0, 20.0),
            ),
            add(None, NodeKind::Ellipse, Rect::new(400.0, 60.0, 40.0, 40.0)),
        ])
        .expect("valid")
        .0
}

fn apply(document: &Document, operations: &[Operation]) -> Document {
    document.transact(operations).expect("valid").0
}

fn ids(nodes: &[SharedNode]) -> Vec<u64> {
    nodes.iter().map(|node| node.id.0).collect()
}

fn bounds(document: &Document, id: u64) -> Rect {
    document.pages[0].node(NodeId(id)).expect("there").bounds
}

/// Where a node is on the page.
fn place(document: &Document, id: u64) -> (f64, f64) {
    fn walk(nodes: &[SharedNode], id: NodeId, at: (f64, f64)) -> Option<(f64, f64)> {
        nodes.iter().find_map(|node| {
            let here = (at.0 + node.bounds.x, at.1 + node.bounds.y);
            if node.id == id {
                Some(here)
            } else {
                walk(&node.children, id, here)
            }
        })
    }
    walk(&document.pages[0].nodes, NodeId(id), (0.0, 0.0)).expect("there")
}

#[test]
fn a_moved_node_stays_where_it_was_on_the_page() {
    let base = apply(&document(), &[key(2, 10.0)]);
    let out = apply(&base, &[moved(2, None, Some(0))]);
    assert_eq!(ids(&out.pages[0].nodes), [2, 1, 4]);
    assert_eq!(place(&out, 2), place(&base, 2));
    let track = out.pages[0].animation.track(NodeId(2), Property::X);
    assert_eq!(track.expect("kept").keys[0].value, 110.0);

    let inside = apply(&base, &[moved(4, Some(1), Some(1))]);
    assert_eq!(ids(&inside.pages[0].nodes[0].children), [2, 4, 3]);
    assert_eq!(place(&inside, 4), (400.0, 60.0));
    let last = apply(&base, &[moved(2, Some(1), None)]);
    assert_eq!(ids(&last.pages[0].nodes[0].children), [3, 2]);
    assert_eq!(bounds(&last, 2), bounds(&base, 2));
}

#[test]
fn impossible_places_are_refused() {
    let base = apply(
        &document(),
        &[
            add(Some(1), frame(), Rect::new(0.0, 0.0, 5.0, 5.0)),
            Operation::CreateComponent {
                page: PAGE,
                node: NodeId(1),
            },
            Operation::AddInstance {
                page: PAGE,
                parent: None,
                main: NodeId(1),
                x: 0.0,
                y: 0.0,
            },
        ],
    );
    let instance = 6;
    let copy = base.pages[0].node(NodeId(instance)).expect("made").children[0]
        .id
        .0;
    for operation in [
        moved(1, Some(1), None),
        moved(1, Some(5), None),
        moved(4, Some(2), None),
        moved(4, Some(instance), None),
        moved(4, Some(99), None),
        moved(99, None, None),
        moved(copy, None, None),
        moved(instance, Some(1), None),
        moved(instance, Some(5), None),
        group(&[]),
        group(&[copy]),
        Operation::UngroupNode {
            page: PAGE,
            node: NodeId(1),
        },
        Operation::UngroupNode {
            page: PAGE,
            node: NodeId(4),
        },
    ] {
        assert!(
            base.transact(std::slice::from_ref(&operation)).is_err(),
            "{operation:?}"
        );
    }
}

#[test]
fn grouping_and_ungrouping_change_nothing_on_screen() {
    let base = document();
    let grouped = apply(&base, &[group(&[4, 2, 3])]);
    // In the place of the topmost layer, over everything it holds.
    assert_eq!(ids(&grouped.pages[0].nodes), [1, 5]);
    assert_eq!(ids(&grouped.pages[0].nodes[1].children), [2, 3, 4]);
    assert_eq!(bounds(&grouped, 5), Rect::new(110.0, 60.0, 330.0, 40.0));
    for id in [2, 3, 4] {
        assert_eq!(place(&grouped, id), place(&base, id));
    }
    let (apart, affected) = grouped
        .transact(&[Operation::UngroupNode {
            page: PAGE,
            node: NodeId(5),
        }])
        .expect("valid");
    assert_eq!(ids(&apart.pages[0].nodes), [1, 2, 3, 4]);
    assert_eq!(affected, [2, 3, 4, 5].map(NodeId));
    for id in [2, 3, 4] {
        assert_eq!(place(&apart, id), place(&base, id));
    }
    // A layer inside another chosen one goes with it.
    let nested = apply(&base, &[group(&[1, 2])]);
    assert_eq!(ids(&nested.pages[0].nodes[0].children), [1]);
    assert_eq!(ids(&nested.pages[0].nodes[0].children[0].children), [2, 3]);
}

#[test]
fn a_group_follows_the_layers_it_holds() {
    let base = apply(&document(), &[group(&[2, 3]), key(3, 40.0)]);
    let group = bounds(&base, 5);
    let set = |id: u64, bounds| Operation::SetBounds {
        page: PAGE,
        node: NodeId(id),
        bounds,
    };
    let after = apply(
        &base,
        &[
            set(2, bounds(&base, 2).translated(-5.0, -5.0)),
            set(3, bounds(&base, 3).translated(-5.0, -5.0)),
        ],
    );
    assert_eq!(bounds(&after, 5), group.translated(-5.0, -5.0));
    assert_eq!((bounds(&after, 2).x, bounds(&after, 2).y), (0.0, 0.0));
    let (x, y) = place(&base, 3);
    assert_eq!(place(&after, 3), (x - 5.0, y - 5.0));
    let track = after.pages[0].animation.track(NodeId(3), Property::X);
    assert_eq!(track.expect("kept").keys[0].value, 45.0);

    // Its size is the size of what is inside.
    let wide = Rect::new(group.x, group.y, group.width * 2.0, group.height);
    let after = apply(&base, &[set(5, wide)]);
    assert_eq!(bounds(&after, 5), wide);
    assert_eq!(bounds(&after, 3).x, bounds(&base, 3).x * 2.0);
    assert_eq!(bounds(&after, 3).width, bounds(&base, 3).width * 2.0);
}

#[test]
fn pages_are_copied_reordered_and_recolored() {
    let base = apply(
        &document(),
        &[
            key(2, 10.0),
            Operation::AddPage {
                name: "b".into(),
                background: None,
            },
            Operation::DuplicatePage {
                page: PAGE,
                name: "copia".into(),
            },
            Operation::SetPageBackground {
                page: PAGE,
                background: Color::rgb(9, 8, 7),
            },
        ],
    );
    let order: Vec<u64> = base.pages.iter().map(|page| page.id.0).collect();
    assert_eq!(order, [1, 3, 2]);
    let copy = &base.pages[1];
    assert_eq!(copy.name, "copia");
    assert_eq!(ids(&copy.nodes), [5, 8]);
    assert_eq!(copy.nodes[0].bounds, base.pages[0].nodes[0].bounds);
    assert!(copy.animation.track(NodeId(6), Property::X).is_some());
    assert_eq!(copy.animation.tracks.len(), 1);
    assert_eq!(base.pages[0].background, Color::rgb(9, 8, 7));
    assert_ne!(copy.background, Color::rgb(9, 8, 7));
    assert_eq!(base.pages[0].nodes, document().pages[0].nodes);
    base.validate().expect("valid as a whole");

    let to = |page, index| {
        let after = apply(
            &base,
            &[Operation::ReorderPage {
                page: PageId(page),
                index,
            }],
        );
        after.pages.iter().map(|p| p.id.0).collect::<Vec<_>>()
    };
    assert_eq!(to(1, 1), [3, 1, 2]);
    assert_eq!(to(2, 0), [2, 1, 3]);
    assert_eq!(to(1, 99), [3, 2, 1]);
    assert!(
        base.transact(&[Operation::ReorderPage {
            page: PageId(9),
            index: 0,
        }])
        .is_err()
    );
}
