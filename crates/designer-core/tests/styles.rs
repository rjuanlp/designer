//! Local color and text styles.
use designer_core::*;

const PAGE: PageId = PageId(1);

fn doc() -> Document {
    let (doc, _) = Document::empty("styles")
        .transact(&[
            Operation::AddNode {
                page: PAGE,
                parent: None,
                name: "Caja".into(),
                kind: NodeKind::Rectangle { corner_radius: 0.0 },
                bounds: Rect::new(0.0, 0.0, 50.0, 50.0),
                fill: Some(Color::rgb(1, 1, 1)),
            },
            Operation::AddNode {
                page: PAGE,
                parent: None,
                name: "Título".into(),
                kind: NodeKind::Text {
                    content: "Hola".into(),
                    style: TextStyle {
                        sizing: TextSizing::Fixed,
                        ..TextStyle::default()
                    },
                },
                bounds: Rect::new(0.0, 60.0, 100.0, 20.0),
                fill: None,
            },
            Operation::AddColorStyle {
                name: "Primario".into(),
                color: Color::rgb(10, 20, 30),
                gradient: None,
            },
            Operation::AddTextStyle {
                name: "Título/Grande".into(),
                style: TextStyle {
                    size: 32.0,
                    weight: 700,
                    ..TextStyle::default()
                },
            },
        ])
        .unwrap();
    doc
}

fn apply(doc: &Document, ops: &[Operation]) -> Document {
    doc.transact(ops).unwrap().0
}

#[test]
fn linked_layers_follow_their_styles_until_edited_by_hand() {
    let doc = doc();
    let color = StyleId(1);
    let text = StyleId(2);
    assert_eq!(doc.styles.colors[&color].name, "Primario");
    let doc = apply(
        &doc,
        &[
            Operation::LinkStyle {
                page: PAGE,
                node: NodeId(1),
                slot: StyleSlot::Fill,
                style: Some(color),
            },
            Operation::LinkStyle {
                page: PAGE,
                node: NodeId(2),
                slot: StyleSlot::Text,
                style: Some(text),
            },
        ],
    );
    let page = &doc.pages[0];
    assert_eq!(
        page.node(NodeId(1)).unwrap().fill,
        Some(Color::rgb(10, 20, 30))
    );
    let NodeKind::Text { style, .. } = &page.node(NodeId(2)).unwrap().kind else {
        unreachable!()
    };
    assert_eq!((style.size, style.weight), (32.0, 700));
    assert_eq!(
        style.sizing,
        TextSizing::Fixed,
        "the box mode is the layer's"
    );
    // Changing the style updates the layer.
    let doc = apply(
        &doc,
        &[Operation::UpdateColorStyle {
            style: color,
            name: "Primario/500".into(),
            color: Color::rgb(200, 0, 0),
            gradient: None,
        }],
    );
    assert_eq!(
        doc.pages[0].node(NodeId(1)).unwrap().fill,
        Some(Color::rgb(200, 0, 0))
    );
    // A fill set by hand unlinks.
    let doc = apply(
        &doc,
        &[Operation::SetFill {
            page: PAGE,
            node: NodeId(1),
            fill: Some(Color::rgb(0, 0, 0)),
        }],
    );
    assert_eq!(doc.pages[0].node(NodeId(1)).unwrap().styles.fill, None);
    let doc = apply(
        &doc,
        &[Operation::UpdateColorStyle {
            style: color,
            name: "Primario/500".into(),
            color: Color::rgb(0, 200, 0),
            gradient: None,
        }],
    );
    assert_eq!(
        doc.pages[0].node(NodeId(1)).unwrap().fill,
        Some(Color::rgb(0, 0, 0))
    );
    // Deleting a style keeps values and drops links; the file stays valid.
    let doc = apply(&doc, &[Operation::DeleteStyle { style: text }]);
    let node = doc.pages[0].node(NodeId(2)).unwrap();
    assert_eq!(node.styles.text, None);
    assert!(matches!(&node.kind, NodeKind::Text { style, .. } if style.size == 32.0));
    doc.validate().unwrap();
    let json = serde_json::to_string(&doc).unwrap();
    assert_eq!(serde_json::from_str::<Document>(&json).unwrap(), doc);
}

#[test]
fn links_are_checked() {
    let doc = doc();
    for op in [
        // A text style on a fill, a color on text, a missing style.
        Operation::LinkStyle {
            page: PAGE,
            node: NodeId(1),
            slot: StyleSlot::Fill,
            style: Some(StyleId(2)),
        },
        Operation::LinkStyle {
            page: PAGE,
            node: NodeId(1),
            slot: StyleSlot::Text,
            style: Some(StyleId(2)),
        },
        Operation::LinkStyle {
            page: PAGE,
            node: NodeId(1),
            slot: StyleSlot::Fill,
            style: Some(StyleId(99)),
        },
        // No stroke to link.
        Operation::LinkStyle {
            page: PAGE,
            node: NodeId(1),
            slot: StyleSlot::Stroke,
            style: Some(StyleId(1)),
        },
        Operation::AddColorStyle {
            name: " ".into(),
            color: Color::rgb(0, 0, 0),
            gradient: None,
        },
        Operation::DeleteStyle { style: StyleId(42) },
    ] {
        assert!(
            doc.transact(std::slice::from_ref(&op)).is_err(),
            "{op:?} was accepted"
        );
    }
}

#[test]
fn instances_follow_styles_and_keep_linked_overrides() {
    let doc = doc();
    let (doc, _) = doc
        .transact(&[
            Operation::AddNode {
                page: PAGE,
                parent: None,
                name: "Chip".into(),
                kind: NodeKind::Frame {
                    clips_content: false,
                    corner_radius: 0.0,
                },
                bounds: Rect::new(200.0, 0.0, 40.0, 40.0),
                fill: None,
            },
            Operation::AddNode {
                page: PAGE,
                parent: Some(NodeId(3)),
                name: "Punto".into(),
                kind: NodeKind::Ellipse,
                bounds: Rect::new(0.0, 0.0, 10.0, 10.0),
                fill: Some(Color::rgb(5, 5, 5)),
            },
            Operation::LinkStyle {
                page: PAGE,
                node: NodeId(4),
                slot: StyleSlot::Fill,
                style: Some(StyleId(1)),
            },
            Operation::CreateComponent {
                page: PAGE,
                node: NodeId(3),
            },
            Operation::AddInstance {
                page: PAGE,
                parent: None,
                main: NodeId(3),
                x: 300.0,
                y: 0.0,
            },
        ])
        .unwrap();
    let copy = |doc: &Document| doc.pages[0].nodes.last().unwrap().children[0].clone();
    assert_eq!(copy(&doc).fill, Some(Color::rgb(10, 20, 30)));
    let doc = apply(
        &doc,
        &[Operation::UpdateColorStyle {
            style: StyleId(1),
            name: "Primario".into(),
            color: Color::rgb(9, 9, 9),
            gradient: None,
        }],
    );
    assert_eq!(copy(&doc).fill, Some(Color::rgb(9, 9, 9)));
    doc.validate().unwrap();
}

fn look(doc: &Document, id: u64) -> Look {
    Look::of(doc.pages[0].node(NodeId(id)).unwrap())
}

#[test]
fn a_saved_gradient_fills_the_layers_that_link_to_it() {
    let (red, blue) = (Color::rgb(200, 0, 0), Color::rgb(0, 0, 200));
    let gradient = Gradient::between(GradientKind::Linear, 90.0, red, blue);
    let doc = apply(
        &doc(),
        &[
            Operation::AddColorStyle {
                name: "Atardecer".into(),
                color: Color::rgb(9, 9, 9),
                gradient: Some(gradient.clone()),
            },
            Operation::LinkStyle {
                page: PAGE,
                node: NodeId(1),
                slot: StyleSlot::Fill,
                style: Some(StyleId(3)),
            },
        ],
    );
    let node = doc.pages[0].node(NodeId(1)).unwrap();
    assert_eq!(node.gradient, Some(gradient));
    assert_eq!(node.fill, Some(red), "the color is where it starts");
    // Turning it into a color takes the gradient away from the layers too.
    let update = Operation::UpdateColorStyle {
        style: StyleId(3),
        name: "Atardecer".into(),
        color: blue,
        gradient: None,
    };
    let doc = apply(&doc, &[update]);
    let node = doc.pages[0].node(NodeId(1)).unwrap();
    assert_eq!((node.fill, &node.gradient), (Some(blue), &None));
    doc.validate().unwrap();
}

#[test]
fn a_preset_gives_its_look_and_nothing_else() {
    let mut wanted = look(&doc(), 1);
    wanted.fill = Some(Color::rgb(7, 7, 7));
    wanted.corner_radius = Some(12.0);
    wanted.opacity = 0.5;
    let (page, preset) = (PAGE, StyleId(3));
    let give = |node| Operation::ApplyPreset {
        page,
        node: NodeId(node),
        preset,
    };
    let before = doc();
    let doc = apply(
        &before,
        &[
            Operation::AddPreset {
                name: "Tarjeta".into(),
                look: wanted.clone(),
            },
            give(1),
            give(2),
        ],
    );
    assert_eq!(look(&doc, 1), wanted);
    let text = doc.pages[0].node(NodeId(2)).unwrap();
    let old = before.pages[0].node(NodeId(2)).unwrap();
    // A text has no corners, and keeps its typography and its box.
    assert_eq!((text.fill, text.opacity), (wanted.fill, 0.5));
    assert_eq!((&text.kind, text.bounds), (&old.kind, old.bounds));
    let users = |doc: &Document| styles::preset_users(doc, preset).len();
    assert_eq!(users(&doc), 2);

    // Writing the same value changes nothing; another one lets it go.
    let opacity = |opacity| Operation::SetOpacity {
        page,
        node: NodeId(1),
        opacity,
    };
    assert_eq!(users(&apply(&doc, &[opacity(0.5)])), 2);
    assert_eq!(users(&apply(&doc, &[opacity(0.9)])), 1);

    // Changing the preset leaves the layers alone, unless they are asked to.
    let mut other = wanted.clone();
    other.fill = Some(Color::rgb(90, 0, 0));
    let update = Operation::UpdatePreset {
        preset,
        name: "Tarjeta".into(),
        look: other.clone(),
    };
    let alone = apply(&doc, std::slice::from_ref(&update));
    assert_eq!(look(&alone, 1), wanted);
    assert_eq!(users(&alone), 0);
    let all = apply(&doc, &[update, give(1), give(2)]);
    assert_eq!(look(&all, 1), other);
    assert_eq!(users(&all), 2);

    let renamed = Operation::UpdatePreset {
        preset,
        name: "Ficha".into(),
        look: wanted,
    };
    assert_eq!(users(&apply(&doc, &[renamed])), 2);
    let deleted = apply(&doc, &[Operation::DeleteStyle { style: preset }]);
    assert_eq!(users(&deleted), 0);
    deleted.validate().unwrap();
    let json = serde_json::to_string(&doc).unwrap();
    assert_eq!(serde_json::from_str::<Document>(&json).unwrap(), doc);
}
