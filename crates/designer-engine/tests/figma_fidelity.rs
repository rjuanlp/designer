//! What a Figma import keeps: places after the first edit, vectors, pictures,
//! corners, borders and colors.
#![recursion_limit = "256"]
use std::collections::HashMap;

use designer_core::*;
use designer_engine::import::{ImportResult, import_figma_file, import_figma_json};
use serde_json::{Value, json};

fn bbox(x: f64, y: f64, w: f64, h: f64) -> Value {
    json!({"x": x, "y": y, "width": w, "height": h})
}

fn page(children: Value) -> Value {
    json!({"document": {"type": "DOCUMENT", "children": [{
        "type": "CANVAS", "name": "Página", "children": children,
        "backgroundColor": {"r": 1.0, "g": 0.0, "b": 0.2, "a": 1.0}
    }]}})
}

fn import(children: Value) -> ImportResult {
    import_figma_json(page(children).to_string().as_bytes()).expect("valid import")
}

fn places(document: &Document) -> HashMap<NodeId, (Rect, NodeKind)> {
    fn walk(nodes: &[SharedNode], out: &mut HashMap<NodeId, (Rect, NodeKind)>) {
        for node in nodes {
            out.insert(node.id, (node.bounds, node.kind.clone()));
            walk(&node.children, out);
        }
    }
    let mut out = HashMap::new();
    for page in &document.pages {
        walk(&page.nodes, &mut out);
    }
    out
}

/// The document after an edit that has nothing to do with its layers' places.
fn touched(document: &Document) -> Document {
    let page = &document.pages[0];
    document
        .transact(&[Operation::SetName {
            page: page.id,
            node: page.nodes[0].id,
            name: "Otro nombre".into(),
        }])
        .expect("a valid edit")
        .0
}

fn find<'a>(document: &'a Document, name: &str) -> &'a Node {
    fn walk<'a>(nodes: &'a [SharedNode], name: &str) -> Option<&'a Node> {
        nodes.iter().find_map(|node| {
            (node.name == name)
                .then_some(&**node)
                .or_else(|| walk(&node.children, name))
        })
    }
    walk(&document.pages[0].nodes, name).expect("the layer")
}

fn icon(id: &str, name: &str, x: f64, data: &str) -> Value {
    json!({
        "id": id, "type": "VECTOR", "name": name, "absoluteBoundingBox": bbox(x, 0.0, 10.0, 10.0),
        "strokes": [{"type": "SOLID", "color": {"r": 0.0, "g": 0.0, "b": 0.0}}],
        "strokeWeight": 2, "strokeAlign": "CENTER",
        "vectorPaths": [{"windingRule": "NONE", "data": data}]
    })
}

/// A card with an icon component inside, and an instance of the card that is
/// larger and holds another icon.
fn cards() -> Value {
    json!([
        {"id": "1:1", "type": "COMPONENT", "name": "Corazón",
         "absoluteBoundingBox": bbox(0.0, 0.0, 10.0, 10.0),
         "children": [icon("1:2", "Trazo", 0.0, "M 0 0 L 10 10")]},
        {"id": "1:3", "type": "COMPONENT", "name": "Bolsa",
         "absoluteBoundingBox": bbox(20.0, 0.0, 10.0, 10.0),
         "children": [icon("1:4", "Trazo", 20.0, "M 0 10 L 10 0 L 10 10")]},
        {"id": "2:1", "type": "COMPONENT", "name": "Tarjeta",
         "absoluteBoundingBox": bbox(40.0, 0.0, 100.0, 60.0),
         "layoutMode": "VERTICAL", "itemSpacing": 5, "children": [
            {"id": "2:2", "type": "RECTANGLE", "name": "Foto", "layoutAlign": "STRETCH",
             "absoluteBoundingBox": bbox(40.0, 0.0, 100.0, 40.0)},
            {"id": "2:3", "type": "INSTANCE", "name": "Icono", "componentId": "1:1",
             "absoluteBoundingBox": bbox(40.0, 45.0, 10.0, 10.0),
             "children": [icon("I2:3;1:2", "Trazo", 40.0, "M 0 0 L 10 10")]}
         ]},
        {"id": "3:1", "type": "INSTANCE", "name": "Copia", "componentId": "2:1",
         "absoluteBoundingBox": bbox(200.0, 0.0, 150.0, 120.0),
         "layoutMode": "VERTICAL", "itemSpacing": 5, "children": [
            {"id": "I3:1;2:2", "type": "RECTANGLE", "name": "Foto grande", "layoutAlign": "STRETCH",
             "absoluteBoundingBox": bbox(200.0, 0.0, 150.0, 90.0)},
            {"id": "I3:1;2:3", "type": "INSTANCE", "name": "Icono", "componentId": "1:3",
             "absoluteBoundingBox": bbox(200.0, 95.0, 10.0, 10.0),
             "children": [icon("I3:1;2:3;1:4", "Trazo", 200.0, "M 0 10 L 10 0 L 10 10")]}
         ]},
        {"id": "3:2", "type": "INSTANCE", "name": "Copia igual", "componentId": "2:1",
         "absoluteBoundingBox": bbox(400.0, 0.0, 100.0, 60.0),
         "layoutMode": "VERTICAL", "itemSpacing": 5, "children": [
            {"id": "I3:2;2:2", "type": "RECTANGLE", "name": "Foto", "layoutAlign": "STRETCH",
             "absoluteBoundingBox": bbox(400.0, 0.0, 100.0, 40.0)},
            {"id": "I3:2;2:3", "type": "INSTANCE", "name": "Icono", "componentId": "1:1",
             "absoluteBoundingBox": bbox(400.0, 45.0, 10.0, 10.0),
             "children": [icon("I3:2;2:3;1:2", "Trazo", 400.0, "M 0 0 L 10 10")]}
         ]}
    ])
}

#[test]
fn the_first_edit_moves_nothing_and_swapped_icons_stay() {
    let document = import(cards()).document;
    let large = &document.pages[0].nodes[3];
    assert_eq!(large.children[0].bounds.height, 90.0);
    let NodeKind::Path { path } = &large.children[1].children[0].kind else {
        panic!("the icon is a path")
    };
    assert_eq!(path.segments.len(), 2, "the bag, not the heart");
    let after = touched(&document);
    assert_eq!(places(&document), places(&after));
}

#[test]
fn an_edited_main_still_reaches_what_an_instance_does_not_change() {
    let document = import(cards()).document;
    let card = &document.pages[0].nodes[2];
    let (after, _) = document
        .transact(&[
            Operation::SetBounds {
                page: document.pages[0].id,
                node: card.children[0].id,
                bounds: Rect::new(0.0, 0.0, 100.0, 70.0),
            },
            Operation::SetFill {
                page: document.pages[0].id,
                node: card.children[0].id,
                fill: Some(Color::rgb(1, 2, 3)),
            },
        ])
        .unwrap();
    let height = |index: usize| after.pages[0].nodes[index].children[0].bounds.height;
    assert_eq!((height(3), height(4)), (90.0, 70.0));
    for index in [3, 4] {
        let photo = &after.pages[0].nodes[index].children[0];
        assert_eq!(photo.fill, Some(Color::rgb(1, 2, 3)));
    }
    // Giving up its own things brings back the main's, icon included.
    let (reset, _) = after
        .transact(&[Operation::ResetOverrides {
            page: after.pages[0].id,
            node: after.pages[0].nodes[3].id,
        }])
        .unwrap();
    let copy = &reset.pages[0].nodes[3];
    assert_eq!(copy.children[0].bounds.height, 70.0);
    let NodeKind::Path { path } = &copy.children[1].children[0].kind else {
        panic!("the icon is a path")
    };
    assert_eq!(path.segments.len(), 1, "the heart again");
}

#[test]
fn layouts_with_other_rules_keep_the_places() {
    let child = |id: &str, x: f64, y: f64| {
        json!({"id": id, "type": "RECTANGLE", "name": id,
               "absoluteBoundingBox": bbox(x, y, 40.0, 40.0)})
    };
    let result = import(json!([
        {"id": "1:1", "type": "FRAME", "name": "Varias filas", "layoutMode": "HORIZONTAL",
         "layoutWrap": "WRAP", "itemSpacing": 10,
         "absoluteBoundingBox": bbox(0.0, 0.0, 100.0, 100.0),
         "children": [child("a", 0.0, 0.0), child("b", 50.0, 0.0), child("c", 0.0, 50.0)]},
        {"id": "1:2", "type": "FRAME", "name": "Rara", "layoutMode": "HORIZONTAL",
         "itemSpacing": 10, "absoluteBoundingBox": bbox(0.0, 200.0, 100.0, 40.0),
         "children": [child("d", 0.0, 200.0), child("e", 60.0, 200.0)]},
        {"id": "1:3", "type": "FRAME", "name": "Normal", "layoutMode": "HORIZONTAL",
         "itemSpacing": 10, "absoluteBoundingBox": bbox(0.0, 300.0, 100.0, 40.0),
         "children": [child("f", 0.0, 300.0), child("g", 50.0, 300.0)]}
    ]));
    let auto = |name| find(&result.document, name).layout.auto.is_some();
    assert_eq!(
        (auto("Varias filas"), auto("Rara"), auto("Normal")),
        (false, false, true)
    );
    let warned = |path: &str| {
        result
            .report
            .warnings
            .iter()
            .any(|warning| warning.source_path.ends_with(path))
    };
    assert!(warned("Varias filas") && warned("Rara") && !warned("Normal"));
    assert_eq!(places(&result.document), places(&touched(&result.document)));
}

#[test]
fn vectors_are_drawn() {
    let black = json!([{"type": "SOLID", "color": {"r": 0.0, "g": 0.0, "b": 0.0}}]);
    let result = import(json!([
        icon("1:1", "Trazo", 0.0, "M 0 0 C 0 5 5 10 10 10"),
        {"id": "1:2", "type": "LINE", "name": "Línea", "strokes": black, "strokeWeight": 1,
         "absoluteBoundingBox": bbox(0.0, 20.0, 30.0, 0.0)},
        {"id": "1:3", "type": "BOOLEAN_OPERATION", "name": "Aro", "fills": black,
         "absoluteBoundingBox": bbox(0.0, 30.0, 10.0, 10.0),
         "fillGeometry": [{"windingRule": "EVENODD",
            "path": "M0 0L10 0L10 10L0 10ZM3 3L7 3L7 7L3 7Z"}],
         "children": [{"id": "1:4", "type": "ELLIPSE", "name": "Parte",
            "absoluteBoundingBox": bbox(0.0, 30.0, 10.0, 10.0)}]},
        {"id": "1:5", "type": "VECTOR", "name": "Contorno", "strokes": black, "strokeWeight": 2,
         "absoluteBoundingBox": bbox(0.0, 50.0, 10.0, 0.0),
         "strokeGeometry": [{"windingRule": "NONZERO", "path": "M0 -1L10 -1L10 1L0 1Z"}]},
        {"id": "1:6", "type": "STAR", "name": "Sin dibujo", "fills": black,
         "absoluteBoundingBox": bbox(0.0, 60.0, 10.0, 10.0)}
    ]));
    let document = &result.document;
    let stroke = find(document, "Trazo");
    assert!(matches!(stroke.kind, NodeKind::Path { .. }) && stroke.fill.is_none());
    assert_eq!(stroke.stroke.unwrap().width, 2.0);
    assert!(matches!(
        find(document, "Línea").kind,
        NodeKind::Path { .. }
    ));
    let ring = find(document, "Aro");
    let NodeKind::Path { path } = &ring.kind else {
        panic!("a path")
    };
    assert!(path.even_odd && path.more.len() == 1 && ring.children.is_empty());
    let outline = find(document, "Contorno");
    assert_eq!(outline.fill, Some(Color::rgb(0, 0, 0)));
    assert!(outline.stroke.is_none());
    assert_eq!(outline.bounds, Rect::new(0.0, 49.0, 10.0, 2.0));
    assert_eq!(find(document, "Sin dibujo").kind, NodeKind::Group);
    assert_eq!(result.report.warnings.len(), 1);
}

#[test]
fn corners_borders_and_the_page_color_are_kept() {
    let gray = json!([{"type": "SOLID", "color": {"r": 0.5, "g": 0.5, "b": 0.5}}]);
    let result = import(json!([
        {"id": "1:1", "type": "FRAME", "name": "Tarjeta", "cornerRadius": 12,
         "clipsContent": true, "strokes": gray, "strokeWeight": 1, "strokeAlign": "INSIDE",
         "individualStrokeWeights": {"top": 0, "right": 0, "bottom": 1, "left": 0},
         "absoluteBoundingBox": bbox(0.0, 0.0, 100.0, 50.0)},
        {"id": "1:2", "type": "RECTANGLE", "name": "Distintas",
         "rectangleCornerRadii": [4, 4, 0, 0],
         "absoluteBoundingBox": bbox(0.0, 0.0, 100.0, 50.0)}
    ]));
    let document = &result.document;
    assert_eq!(document.pages[0].background, Color::rgb(255, 0, 51));
    let card = find(document, "Tarjeta");
    assert_eq!(card.kind.corner_radius(), Some(12.0));
    let stroke = card.stroke.unwrap();
    assert_eq!(stroke.align, StrokeAlign::Inside);
    assert!(stroke.sides.bottom && !stroke.sides.top && !stroke.sides.left);
    assert_eq!(find(document, "Distintas").kind.corner_radius(), Some(4.0));
    assert_eq!(result.report.warnings.len(), 1, "only the uneven corners");
}

fn png() -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(4, 2)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

#[test]
fn pictures_come_from_the_folder_beside_the_file() {
    let folder = std::env::temp_dir().join(format!("designer-pictures-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(folder.join("kit-images")).unwrap();
    std::fs::write(folder.join("kit-images/abc123.png"), png()).unwrap();
    std::fs::write(folder.join("secreto.png"), png()).unwrap();
    let paint =
        |reference: &str| json!([{"type": "IMAGE", "scaleMode": "FIT", "imageRef": reference}]);
    let children = json!([
        {"id": "1:1", "type": "RECTANGLE", "name": "Foto", "cornerRadius": 8,
         "fills": paint("abc123"), "absoluteBoundingBox": bbox(0.0, 0.0, 40.0, 20.0)},
        {"id": "1:2", "type": "COMPONENT", "name": "Portada", "layoutMode": "VERTICAL",
         "fills": paint("abc123"), "absoluteBoundingBox": bbox(0.0, 50.0, 40.0, 20.0),
         "children": [{"id": "1:3", "type": "RECTANGLE", "name": "Encima",
            "absoluteBoundingBox": bbox(0.0, 50.0, 10.0, 10.0)}]},
        {"id": "1:4", "type": "INSTANCE", "name": "Copia", "componentId": "1:2",
         "layoutMode": "VERTICAL", "fills": paint("abc123"),
         "absoluteBoundingBox": bbox(100.0, 50.0, 40.0, 20.0),
         "children": [{"id": "I1:4;1:3", "type": "RECTANGLE", "name": "Encima",
            "absoluteBoundingBox": bbox(100.0, 50.0, 10.0, 10.0)}]},
        {"id": "1:5", "type": "RECTANGLE", "name": "Falta", "fills": paint("no-esta"),
         "absoluteBoundingBox": bbox(0.0, 90.0, 40.0, 20.0)},
        {"id": "1:6", "type": "RECTANGLE", "name": "Fuera", "fills": paint("../secreto"),
         "absoluteBoundingBox": bbox(0.0, 120.0, 40.0, 20.0)}
    ]);
    let file = folder.join("kit.json");
    std::fs::write(&file, page(children).to_string()).unwrap();
    let result = import_figma_file(&file).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    let document = &result.document;
    assert_eq!(document.assets.len(), 1);
    let photo = find(document, "Foto");
    assert!(matches!(
        photo.kind,
        NodeKind::Image { scale_mode: ImageScaleMode::Fit, corner_radius, .. } if corner_radius == 8.0
    ));
    let cover = find(document, "Portada");
    assert!(matches!(cover.children[0].kind, NodeKind::Image { .. }));
    assert_eq!(cover.children[1].name, "Encima");
    let copy = find(document, "Copia");
    let Some(ComponentRole::Instance { overridden, .. }) = &copy.component else {
        panic!("an instance")
    };
    assert!(overridden.is_empty(), "the picture is linked too");
    for name in ["Falta", "Fuera"] {
        let missing = find(document, name);
        assert!(matches!(missing.kind, NodeKind::Rectangle { .. }));
        assert_eq!(missing.fill, Some(Color::rgb(217, 217, 217)));
    }
    assert_eq!(result.report.warnings.len(), 2);
    assert_eq!(places(document), places(&touched(document)));
}
