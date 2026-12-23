//! Color marks of layers: kept by copies, not shared with what follows a main
//! component, and taken back in one step.

use designer_core::{Color, Document, Mark, Node, NodeId, NodeKind, Operation, PageId, Rect};

const PAGE: PageId = PageId(1);

fn frame(parent: Option<u64>) -> Operation {
    Operation::AddNode {
        page: PAGE,
        parent: parent.map(NodeId),
        name: "n".into(),
        kind: NodeKind::Frame {
            clips_content: false,
            corner_radius: 0.0,
        },
        bounds: Rect::new(0.0, 0.0, 50.0, 50.0),
        fill: Some(Color::rgb(0, 0, 0)),
    }
}

fn mark(node: u64, mark: Option<Mark>) -> Operation {
    Operation::SetMark {
        page: PAGE,
        node: NodeId(node),
        mark,
    }
}

fn node(document: &Document, id: u64) -> &Node {
    document
        .page(PAGE)
        .unwrap()
        .node(NodeId(id))
        .expect("a layer")
}

fn after(document: &Document, operations: &[Operation]) -> Document {
    document.transact(operations).expect("valid").0
}

/// Frame 1 with 2 inside.
fn document() -> Document {
    after(&Document::empty("d"), &[frame(None), frame(Some(1))])
}

#[test]
fn a_mark_is_of_one_layer_and_can_be_taken_out() {
    let marked = after(&document(), &[mark(1, Some(Mark::Blue))]);
    assert_eq!(node(&marked, 1).mark, Some(Mark::Blue));
    assert_eq!(node(&marked, 2).mark, None);
    assert_eq!(after(&marked, &[mark(1, None)]), document());
    // Also in a locked layer: nothing of the design changes.
    let locked = Operation::SetLocked {
        page: PAGE,
        node: NodeId(1),
        locked: true,
    };
    let locked = after(&document(), &[locked]);
    assert!(locked.transact(&[mark(1, Some(Mark::Pink))]).is_ok());
}

#[test]
fn a_document_without_marks_says_nothing_of_them() {
    let text = serde_json::to_string(&document()).unwrap();
    assert!(!text.contains("mark"));
    let text = serde_json::to_string(&after(&document(), &[mark(2, Some(Mark::Green))])).unwrap();
    assert!(text.contains(r#""mark":"green""#));
}

#[test]
fn copies_keep_their_marks() {
    let marked = after(
        &document(),
        &[mark(1, Some(Mark::Blue)), mark(2, Some(Mark::Pink))],
    );
    let twice = after(
        &marked,
        &[Operation::DuplicateNode {
            page: PAGE,
            node: NodeId(1),
            dx: 0.0,
            dy: 0.0,
        }],
    );
    let copy = &twice.pages[0].nodes[1];
    assert_eq!(copy.mark, Some(Mark::Blue));
    assert_eq!(copy.children[0].mark, Some(Mark::Pink));
}

#[test]
fn the_layers_of_an_instance_have_their_own_marks() {
    let main = after(
        &document(),
        &[
            Operation::CreateComponent {
                page: PAGE,
                node: NodeId(1),
            },
            mark(2, Some(Mark::Pink)),
        ],
    );
    let placed = after(
        &main,
        &[Operation::AddInstance {
            page: PAGE,
            parent: None,
            main: NodeId(1),
            x: 100.0,
            y: 0.0,
        }],
    );
    let instance = &placed.pages[0].nodes[1];
    let copy = instance.children[0].id.0;
    assert_eq!((instance.mark, node(&placed, copy).mark), (None, None));
    let own = [
        mark(instance.id.0, Some(Mark::Blue)),
        mark(copy, Some(Mark::Yellow)),
    ];
    // Another change of the main component builds the instance again.
    let own = after(&after(&placed, &own), &[mark(2, None), frame(Some(1))]);
    assert_eq!(own.pages[0].nodes[1].mark, Some(Mark::Blue));
    assert_eq!(node(&own, copy).mark, Some(Mark::Yellow));
}
