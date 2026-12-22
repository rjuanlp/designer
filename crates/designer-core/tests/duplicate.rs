//! Duplicating nodes.
use designer_core::*;

const PAGE: PageId = PageId(1);

fn add(parent: Option<u64>, kind: NodeKind) -> Operation {
    Operation::AddNode {
        page: PAGE,
        parent: parent.map(NodeId),
        name: "n".into(),
        kind,
        bounds: Rect::new(5.0, 6.0, 50.0, 40.0),
        fill: None,
    }
}

fn frame() -> NodeKind {
    NodeKind::Frame {
        clips_content: true,
        corner_radius: 0.0,
    }
}

fn copy(node: u64) -> Operation {
    Operation::DuplicateNode {
        page: PAGE,
        node: NodeId(node),
        dx: 10.0,
        dy: 20.0,
    }
}

#[test]
fn a_copy_goes_above_with_its_children_and_animation() {
    let doc = Document::empty("d");
    let key = |node, property, value| Operation::SetKeyframe {
        page: PAGE,
        node: NodeId(node),
        property,
        time_ms: 0,
        value,
        easing: Easing::Linear,
    };
    let (doc, affected) = doc
        .transact(&[
            add(None, frame()),
            add(Some(1), NodeKind::Ellipse),
            add(None, NodeKind::Ellipse),
            key(1, Property::X, 5.0),
            key(2, Property::X, 7.0),
            copy(1),
        ])
        .expect("duplicates");
    let page = &doc.pages[0];
    let order: Vec<u64> = page.nodes.iter().map(|n| n.id.0).collect();
    assert_eq!(order, [1, 4, 3]);
    assert!(affected.contains(&NodeId(4)));
    let new = &page.nodes[1];
    assert_eq!((new.bounds.x, new.bounds.y), (15.0, 26.0));
    assert_eq!(new.children[0].id, NodeId(5));
    assert_eq!(new.children[0].bounds, page.nodes[0].children[0].bounds);
    let first = |id| page.animation.track(NodeId(id), Property::X).unwrap().keys[0].value;
    assert_eq!((first(4), first(5)), (15.0, 7.0));
    assert_eq!(doc.next_node_id, 6);
}

#[test]
fn a_copy_of_a_main_is_a_plain_frame_and_nested_copies_work() {
    let doc = Document::empty("d");
    let (doc, _) = doc
        .transact(&[
            add(None, frame()),
            add(Some(1), NodeKind::Ellipse),
            Operation::CreateComponent {
                page: PAGE,
                node: NodeId(1),
            },
            copy(1),
            copy(2),
        ])
        .expect("duplicates");
    let page = &doc.pages[0];
    assert!(page.nodes[1].component.is_none());
    assert_eq!(page.nodes[0].children.len(), 2);
    assert!(doc.transact(&[copy(99)]).is_err());
}
