//! Figma import of auto layout, constraints, components, variants,
//! instances with overrides and local styles.
#![recursion_limit = "256"]
use designer_core::*;
use designer_engine::import::import_figma_json;
use serde_json::json;

fn bbox(x: f64, y: f64, w: f64, h: f64) -> serde_json::Value {
    json!({"x": x, "y": y, "width": w, "height": h})
}

fn file() -> serde_json::Value {
    let red = json!([{"type": "SOLID", "color": {"r": 1.0, "g": 0.0, "b": 0.0}}]);
    let blue = json!([{"type": "SOLID", "color": {"r": 0.0, "g": 0.0, "b": 1.0}}]);
    json!({
        "name": "Sistema",
        "styles": {
            "S:rojo": {"name": "Marca/Rojo", "styleType": "FILL"},
            "S:titulo": {"name": "Título", "styleType": "TEXT"}
        },
        "document": {"type": "DOCUMENT", "children": [{
            "type": "CANVAS", "name": "Página", "children": [
                {
                    "id": "1:1", "type": "COMPONENT_SET", "name": "Botón",
                    "absoluteBoundingBox": bbox(0.0, 0.0, 300.0, 100.0),
                    "children": [
                        {
                            "id": "1:2", "type": "COMPONENT", "name": "Estado=Normal",
                            "absoluteBoundingBox": bbox(10.0, 10.0, 120.0, 40.0),
                            "layoutMode": "HORIZONTAL", "itemSpacing": 8,
                            "paddingTop": 4, "paddingRight": 12, "paddingBottom": 4, "paddingLeft": 12,
                            "primaryAxisAlignItems": "CENTER", "counterAxisAlignItems": "CENTER",
                            "primaryAxisSizingMode": "AUTO", "counterAxisSizingMode": "FIXED",
                            "fills": red, "styles": {"fill": "S:rojo"},
                            "children": [{
                                "id": "1:3", "type": "TEXT", "name": "Etiqueta",
                                "absoluteBoundingBox": bbox(22.0, 14.0, 60.0, 20.0),
                                "characters": "Aceptar", "layoutGrow": 1,
                                "style": {"fontFamily": "Inter", "fontSize": 14},
                                "styles": {"text": "S:titulo"}
                            }]
                        },
                        {
                            "id": "1:4", "type": "COMPONENT", "name": "Estado=Hover",
                            "absoluteBoundingBox": bbox(150.0, 10.0, 120.0, 40.0),
                            "fills": blue,
                            "children": [{
                                "id": "1:5", "type": "TEXT", "name": "Etiqueta",
                                "absoluteBoundingBox": bbox(162.0, 14.0, 60.0, 20.0),
                                "characters": "Aceptar"
                            }]
                        }
                    ]
                },
                {
                    "id": "2:1", "type": "FRAME", "name": "Pantalla",
                    "absoluteBoundingBox": bbox(0.0, 200.0, 400.0, 300.0),
                    "children": [
                        {
                            "id": "2:2", "type": "INSTANCE", "name": "Botón", "componentId": "1:2",
                            "absoluteBoundingBox": bbox(20.0, 220.0, 120.0, 40.0),
                            "constraints": {"horizontal": "RIGHT", "vertical": "TOP_BOTTOM"},
                            "fills": red,
                            "children": [{
                                "id": "I2:2;1:3", "type": "TEXT", "name": "Etiqueta",
                                "absoluteBoundingBox": bbox(32.0, 224.0, 60.0, 20.0),
                                "characters": "Enviar",
                                "style": {"fontFamily": "Inter", "fontSize": 14}
                            }]
                        },
                        {
                            "id": "2:3", "type": "INSTANCE", "name": "Externo", "componentId": "99:9",
                            "absoluteBoundingBox": bbox(200.0, 220.0, 50.0, 50.0)
                        }
                    ]
                }
            ]
        }]}
    })
}

#[test]
fn components_layout_and_styles_survive_import() {
    let result = import_figma_json(file().to_string().as_bytes()).expect("valid import");
    let doc = result.document;
    let page = &doc.pages[0];
    let set = &page.nodes[0];
    assert!(matches!(set.component, Some(ComponentRole::Set)));
    let normal = &set.children[0];
    let Some(ComponentRole::Main { properties }) = &normal.component else {
        panic!("variant is a main component")
    };
    assert_eq!(properties["Estado"], "Normal");
    let auto = normal.layout.auto.expect("auto layout");
    assert_eq!(auto.direction, LayoutDirection::Horizontal);
    assert_eq!(auto.gap, 8.0);
    assert_eq!((auto.padding.left, auto.padding.top), (12.0, 4.0));
    assert_eq!(auto.justify, LayoutJustify::Center);
    assert_eq!(auto.align, LayoutAlign::Center);
    assert!(auto.hug_width && !auto.hug_height);
    assert!(
        normal.children[0].layout.fill_width,
        "layoutGrow fills the row"
    );

    // The instance follows the Normal variant and keeps its own label.
    let screen = &page.nodes[1];
    let instance = &screen.children[0];
    assert!(matches!(
        instance.component,
        Some(ComponentRole::Instance { main, .. }) if main == normal.id
    ));
    assert_eq!(instance.layout.horizontal, HorizontalConstraint::Right);
    assert_eq!(instance.layout.vertical, VerticalConstraint::TopBottom);
    let label = &instance.children[0];
    let Some(ComponentRole::Copy { source, overridden }) = &label.component else {
        panic!("instance layer is a copy")
    };
    assert_eq!(*source, normal.children[0].id);
    assert!(overridden.contains(&Overridable::Text));
    // A component that is not in the file leaves a plain frame and a warning.
    assert!(screen.children[1].component.is_none());
    assert!(
        result
            .report
            .warnings
            .iter()
            .any(|w| w.detail.contains("no está en el archivo"))
    );

    // Styles were created from their first use and linked.
    let fill_style = normal.styles.fill.expect("fill linked");
    assert_eq!(doc.styles.colors[&fill_style].name, "Marca/Rojo");
    assert_eq!(doc.styles.colors[&fill_style].color, Color::rgb(255, 0, 0));
    let text_style = normal.children[0].styles.text.expect("text linked");
    assert_eq!(doc.styles.texts[&text_style].style.family, "Inter");
    doc.validate().unwrap();

    // The imported document keeps working: editing the main updates the
    // instance and the override survives.
    let page_id = page.id;
    let (after, _) = doc
        .transact(&[Operation::SetFill {
            page: page_id,
            node: normal.id,
            fill: Some(Color::rgb(0, 128, 0)),
        }])
        .unwrap();
    let instance = &after.pages[0].nodes[1].children[0];
    assert_eq!(instance.fill, Some(Color::rgb(0, 128, 0)));
    assert!(matches!(
        &instance.children[0].kind,
        NodeKind::Text { content, .. } if content == "Enviar"
    ));
}
