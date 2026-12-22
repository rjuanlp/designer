//! Components, instances, overrides and variants.
use designer_core::*;

const PAGE: PageId = PageId(1);

fn add(parent: Option<NodeId>, name: &str, kind: NodeKind, bounds: Rect) -> Operation {
    Operation::AddNode {
        page: PAGE,
        parent,
        name: name.into(),
        kind,
        bounds,
        fill: Some(Color::rgb(200, 200, 200)),
    }
}

fn frame_kind() -> NodeKind {
    NodeKind::Frame {
        clips_content: true,
        corner_radius: 0.0,
    }
}

/// A main component "Botón" (id 1) with a background (2) and a label (3),
/// and one instance (4) placed at 300, 0.
fn setup() -> (Document, NodeId, NodeId, NodeId, NodeId) {
    let doc = Document::empty("components");
    let (doc, _) = doc
        .transact(&[
            add(
                None,
                "Botón",
                frame_kind(),
                Rect::new(0.0, 0.0, 120.0, 40.0),
            ),
            add(
                Some(NodeId(1)),
                "Fondo",
                NodeKind::Rectangle { corner_radius: 8.0 },
                Rect::new(0.0, 0.0, 120.0, 40.0),
            ),
            add(
                Some(NodeId(1)),
                "Etiqueta",
                NodeKind::Text {
                    content: "Aceptar".into(),
                    style: TextStyle::default(),
                },
                Rect::new(10.0, 10.0, 80.0, 20.0),
            ),
            Operation::CreateComponent {
                page: PAGE,
                node: NodeId(1),
            },
            Operation::AddInstance {
                page: PAGE,
                parent: None,
                main: NodeId(1),
                x: 300.0,
                y: 0.0,
            },
        ])
        .unwrap();
    (doc, NodeId(1), NodeId(2), NodeId(3), NodeId(4))
}

fn copy_of(doc: &Document, instance: NodeId, source: NodeId) -> Node {
    fn find(node: &Node, source: NodeId) -> Option<&Node> {
        if matches!(&node.component, Some(ComponentRole::Copy { source: s, .. }) if *s == source) {
            return Some(node);
        }
        node.children.iter().find_map(|c| find(c, source))
    }
    let instance = doc.pages[0].node(instance).unwrap();
    find(instance, source).unwrap().clone()
}

fn apply(doc: &Document, ops: &[Operation]) -> Document {
    doc.transact(ops).unwrap().0
}

#[test]
fn instances_copy_their_main_and_follow_its_changes() {
    let (doc, main, background, label, instance) = setup();
    let node = doc.pages[0].node(instance).unwrap();
    assert_eq!(node.bounds, Rect::new(300.0, 0.0, 120.0, 40.0));
    assert_eq!(node.children.len(), 2);
    let copy = copy_of(&doc, instance, label);
    assert_ne!(copy.id, label, "copies have their own identifiers");
    assert_eq!(copy.bounds, Rect::new(10.0, 10.0, 80.0, 20.0));
    // A change to the main reaches the instance; copy ids stay.
    let doc = apply(
        &doc,
        &[Operation::SetFill {
            page: PAGE,
            node: background,
            fill: Some(Color::rgb(0, 0, 255)),
        }],
    );
    let copy_bg = copy_of(&doc, instance, background);
    assert_eq!(copy_bg.fill, Some(Color::rgb(0, 0, 255)));
    assert_eq!(copy_of(&doc, instance, label).id, copy.id);
    // A layer added to the main appears in the instance; a deleted one goes.
    let doc = apply(
        &doc,
        &[add(
            Some(main),
            "Icono",
            NodeKind::Ellipse,
            Rect::new(95.0, 10.0, 20.0, 20.0),
        )],
    );
    assert_eq!(doc.pages[0].node(instance).unwrap().children.len(), 3);
    let doc = apply(
        &doc,
        &[Operation::DeleteNode {
            page: PAGE,
            node: label,
        }],
    );
    assert_eq!(doc.pages[0].node(instance).unwrap().children.len(), 2);
    doc.validate().unwrap();
}

#[test]
fn overrides_survive_main_changes_until_reset() {
    let (doc, _, background, label, instance) = setup();
    let copy_label = copy_of(&doc, instance, label).id;
    let copy_bg = copy_of(&doc, instance, background).id;
    let doc = apply(
        &doc,
        &[
            Operation::SetText {
                page: PAGE,
                node: copy_label,
                content: "Cancelar".into(),
            },
            Operation::SetFill {
                page: PAGE,
                node: copy_bg,
                fill: Some(Color::rgb(255, 0, 0)),
            },
        ],
    );
    // The main changes its text, fill and opacity.
    let doc = apply(
        &doc,
        &[
            Operation::SetText {
                page: PAGE,
                node: label,
                content: "Enviar".into(),
            },
            Operation::SetFill {
                page: PAGE,
                node: background,
                fill: Some(Color::rgb(0, 255, 0)),
            },
            Operation::SetOpacity {
                page: PAGE,
                node: background,
                opacity: 0.5,
            },
        ],
    );
    let text = |doc: &Document| match copy_of(doc, instance, label).kind {
        NodeKind::Text { content, .. } => content,
        _ => unreachable!(),
    };
    assert_eq!(text(&doc), "Cancelar");
    let bg = copy_of(&doc, instance, background);
    assert_eq!(bg.fill, Some(Color::rgb(255, 0, 0)));
    assert_eq!(bg.opacity, 0.5, "properties not overridden still follow");
    let doc = apply(
        &doc,
        &[Operation::ResetOverrides {
            page: PAGE,
            node: instance,
        }],
    );
    assert_eq!(text(&doc), "Enviar");
    assert_eq!(
        copy_of(&doc, instance, background).fill,
        Some(Color::rgb(0, 255, 0))
    );
}

#[test]
fn instance_structure_is_protected() {
    let (doc, main, _, label, instance) = setup();
    let copy = copy_of(&doc, instance, label).id;
    for op in [
        Operation::SetBounds {
            page: PAGE,
            node: copy,
            bounds: Rect::new(0.0, 0.0, 1.0, 1.0),
        },
        Operation::DeleteNode {
            page: PAGE,
            node: copy,
        },
        Operation::SetName {
            page: PAGE,
            node: copy,
            name: "x".into(),
        },
        add(
            Some(instance),
            "x",
            NodeKind::Ellipse,
            Rect::new(0.0, 0.0, 1.0, 1.0),
        ),
        add(
            Some(copy),
            "x",
            NodeKind::Ellipse,
            Rect::new(0.0, 0.0, 1.0, 1.0),
        ),
        // An instance inside its own main would never end.
        Operation::AddInstance {
            page: PAGE,
            parent: Some(main),
            main,
            x: 0.0,
            y: 0.0,
        },
        Operation::CreateComponent {
            page: PAGE,
            node: copy,
        },
    ] {
        assert!(
            doc.transact(std::slice::from_ref(&op)).is_err(),
            "{op:?} was accepted"
        );
    }
    // The instance itself can move, and be deleted.
    let doc = apply(
        &doc,
        &[Operation::SetBounds {
            page: PAGE,
            node: instance,
            bounds: Rect::new(500.0, 50.0, 120.0, 40.0),
        }],
    );
    apply(
        &doc,
        &[Operation::DeleteNode {
            page: PAGE,
            node: instance,
        }],
    );
}

#[test]
fn detached_and_orphaned_instances_keep_their_content() {
    let (doc, main, background, _, instance) = setup();
    let detached = apply(
        &doc,
        &[Operation::DetachInstance {
            page: PAGE,
            node: instance,
        }],
    );
    let node = detached.pages[0].node(instance).unwrap();
    assert!(node.component.is_none());
    assert!(node.children.iter().all(|c| c.component.is_none()));
    let changed = apply(
        &detached,
        &[Operation::SetFill {
            page: PAGE,
            node: background,
            fill: Some(Color::rgb(1, 2, 3)),
        }],
    );
    assert_ne!(
        changed.pages[0].node(instance).unwrap().children[0].fill,
        Some(Color::rgb(1, 2, 3))
    );
    // Deleting the main leaves a valid instance with a missing dependency.
    let orphan = apply(
        &doc,
        &[Operation::DeleteNode {
            page: PAGE,
            node: main,
        }],
    );
    assert_eq!(orphan.pages[0].node(instance).unwrap().children.len(), 2);
    orphan.validate().unwrap();
}

#[test]
fn variants_wrap_in_a_set_and_instances_swap_keeping_named_overrides() {
    let (doc, main, _, label, instance) = setup();
    let copy_label = copy_of(&doc, instance, label).id;
    let doc = apply(
        &doc,
        &[Operation::SetText {
            page: PAGE,
            node: copy_label,
            content: "Mío".into(),
        }],
    );
    let doc = apply(
        &doc,
        &[Operation::AddVariant {
            page: PAGE,
            node: main,
        }],
    );
    let set = doc.pages[0]
        .nodes
        .iter()
        .find(|n| matches!(n.component, Some(ComponentRole::Set)))
        .expect("a component set");
    assert_eq!(set.children.len(), 2);
    let props = |n: &Node| match &n.component {
        Some(ComponentRole::Main { properties }) => properties.clone(),
        _ => panic!("not a main"),
    };
    assert_eq!(props(&set.children[0])["Variante"], "1");
    assert_eq!(props(&set.children[1])["Variante"], "2");
    let second = set.children[1].id;
    // Change the second variant's label, then swap the instance to it.
    let second_label = set.children[1].children[1].id;
    let doc = apply(
        &doc,
        &[
            Operation::SetText {
                page: PAGE,
                node: second_label,
                content: "Variante dos".into(),
            },
            Operation::SetVariantProperties {
                page: PAGE,
                node: second,
                properties: [("Estado".to_owned(), "Hover".to_owned())].into(),
            },
            Operation::SetInstanceMain {
                page: PAGE,
                node: instance,
                main: second,
            },
        ],
    );
    let swapped = copy_of(&doc, instance, second_label);
    assert_eq!(swapped.id, copy_label, "the same-named layer keeps its id");
    assert!(matches!(&swapped.kind, NodeKind::Text { content, .. } if content == "Mío"));
    doc.validate().unwrap();
    // Roles survive JSON.
    let json = serde_json::to_string(&doc).unwrap();
    let back: Document = serde_json::from_str(&json).unwrap();
    assert_eq!(back, doc);
}

#[test]
fn instances_nested_in_a_main_propagate_to_its_instances() {
    let (doc, main, background, _, _) = setup();
    // A card component containing an instance of the button.
    let doc = apply(
        &doc,
        &[
            add(
                None,
                "Tarjeta",
                frame_kind(),
                Rect::new(0.0, 200.0, 300.0, 200.0),
            ),
            Operation::AddInstance {
                page: PAGE,
                parent: Some(NodeId(doc.next_node_id)),
                main,
                x: 20.0,
                y: 20.0,
            },
        ],
    );
    let card = NodeId(doc.next_node_id - 4);
    let card = doc.pages[0]
        .nodes
        .iter()
        .find(|n| n.name == "Tarjeta")
        .map_or(card, |n| n.id);
    let doc = apply(
        &doc,
        &[
            Operation::CreateComponent {
                page: PAGE,
                node: card,
            },
            Operation::AddInstance {
                page: PAGE,
                parent: None,
                main: card,
                x: 400.0,
                y: 200.0,
            },
        ],
    );
    let doc = apply(
        &doc,
        &[Operation::SetFill {
            page: PAGE,
            node: background,
            fill: Some(Color::rgb(9, 9, 9)),
        }],
    );
    let outer = doc.pages[0].nodes.last().unwrap();
    // card instance > copy of button instance > copy of background
    let deep = &outer.children[0].children[0];
    assert_eq!(deep.fill, Some(Color::rgb(9, 9, 9)));
    doc.validate().unwrap();
}
