//! Inserting whole trees of nodes, as pasting does.
use designer_core::*;

const PAGE: PageId = PageId(1);

fn add(parent: Option<u64>, kind: NodeKind) -> Operation {
    Operation::AddNode {
        page: PAGE,
        parent: parent.map(NodeId),
        name: "n".into(),
        kind,
        bounds: Rect::new(5.0, 6.0, 50.0, 40.0),
        fill: Some(Color::rgb(1, 2, 3)),
    }
}

fn frame() -> NodeKind {
    NodeKind::Frame {
        clips_content: true,
        corner_radius: 0.0,
    }
}

fn insert(parent: Option<u64>, node: &Node) -> Operation {
    Operation::InsertNode {
        page: PAGE,
        parent: parent.map(NodeId),
        node: Box::new(node.clone()),
    }
}

/// A frame with a rectangle inside: nodes 1 and 2.
fn document() -> Document {
    let rectangle = NodeKind::Rectangle { corner_radius: 0.0 };
    let operations = [add(None, frame()), add(Some(1), rectangle)];
    Document::empty("d").transact(&operations).unwrap().0
}

#[test]
fn a_tree_gets_new_identifiers_and_goes_on_top() {
    let doc = document();
    let tree = doc.page(PAGE).unwrap().node(NodeId(1)).unwrap().clone();
    let (doc, affected) = doc
        .transact(&[insert(None, &tree), insert(Some(1), &tree)])
        .unwrap();
    assert_eq!(affected, [NodeId(3), NodeId(5)]);
    let page = doc.page(PAGE).unwrap();
    assert_eq!(page.nodes.last().unwrap().id, NodeId(3));
    let inside = page.node(NodeId(5)).unwrap();
    assert_eq!(inside.children[0].id, NodeId(6));
    assert_eq!(inside.bounds, tree.bounds);
    assert_eq!(doc.next_node_id, 7);
}

#[test]
fn links_to_what_the_document_lacks_are_undone() {
    let (doc, _) = document()
        .transact(&[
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
        ])
        .unwrap();
    let page = doc.page(PAGE).unwrap();
    let instance = page.nodes.last().unwrap().clone();
    let main = page.node(NodeId(1)).unwrap().clone();
    assert!(instance.component.is_some());

    // Here the instance stays linked, and a main is only defined once.
    let (here, new) = doc
        .transact(&[insert(None, &instance), insert(None, &main)])
        .unwrap();
    let page = here.page(PAGE).unwrap();
    assert!(page.node(new[0]).unwrap().component.is_some());
    assert!(page.nodes.last().unwrap().component.is_none());

    // Another document has neither the component nor the style.
    let mut styled = instance;
    styled.styles.fill = Some(StyleId(9));
    let (there, new) = Document::empty("other")
        .transact(&[insert(None, &styled)])
        .unwrap();
    let node = there.page(PAGE).unwrap().node(new[0]).unwrap();
    assert!(node.component.is_none() && node.children[0].component.is_none());
    assert!(node.styles.is_empty());
}

#[test]
fn only_containers_take_a_tree() {
    let doc = document();
    let tree = doc.page(PAGE).unwrap().node(NodeId(2)).unwrap().clone();
    for (parent, error) in [
        (2, CommandError::WrongNodeKind(NodeId(2))),
        (99, CommandError::UnknownNode(NodeId(99))),
    ] {
        assert_eq!(doc.transact(&[insert(Some(parent), &tree)]), Err(error));
    }
}
