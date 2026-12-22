//! Text, image, archive, and session contracts.
use designer_core::*;
use designer_engine::{Session, TextMeasurer, dsg};
use std::{
    io::{Cursor, Read, Write},
    sync::Arc,
};

fn encoded(format: image::ImageFormat, w: u32, h: u32) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image::RgbImage::new(w, h))
        .write_to(&mut out, format)
        .unwrap();
    out.into_inner()
}
fn add(kind: NodeKind) -> Operation {
    Operation::AddNode {
        page: PageId(1),
        parent: None,
        name: "layer".into(),
        kind,
        bounds: Rect::new(3.0, 4.0, 25.0, 30.0),
        fill: None,
    }
}
fn image_doc() -> Document {
    let data = encoded(image::ImageFormat::Png, 2, 3);
    let (id, _) = images::inspect(&data).unwrap();
    Document::empty("images")
        .transact(&[
            Operation::AddImageAsset { data },
            add(NodeKind::Image {
                asset: id,
                scale_mode: ImageScaleMode::Fill,
                corner_radius: 0.0,
            }),
        ])
        .unwrap()
        .0
}
#[test]
fn styles_legacy_roundtrip_and_validation() {
    let kind: NodeKind = serde_json::from_str(r#"{"type":"text","content":"Hola"}"#).unwrap();
    assert_eq!(
        kind,
        NodeKind::Text {
            content: "Hola".into(),
            style: TextStyle {
                sizing: TextSizing::Fixed,
                ..TextStyle::default()
            }
        }
    );
    assert_eq!(TextStyle::default().sizing, TextSizing::AutoWidth);
    let mut session = Session::new(Document::empty("legacy"));
    session.set_text_measurer(Arc::new(Measure));
    session.apply(&[add(kind)]).unwrap();
    assert_eq!(
        session.document().pages[0].nodes[0].bounds,
        Rect::new(3.0, 4.0, 25.0, 30.0)
    );
    let style = TextStyle {
        family: "Example".into(),
        size: 22.5,
        weight: 700,
        italic: true,
        line_height: LineHeight::Percent(120.0),
        letter_spacing: -2.5,
        align: TextAlign::Justify,
        sizing: TextSizing::AutoHeight,
    };
    let kind = NodeKind::Text {
        content: "Hola".into(),
        style: style.clone(),
    };
    assert_eq!(
        serde_json::from_str::<NodeKind>(&serde_json::to_string(&kind).unwrap()).unwrap(),
        kind
    );
    let mut bad = Vec::new();
    for size in [0.0, 1001.0, f64::NAN, f64::INFINITY] {
        bad.push(TextStyle {
            size,
            ..style.clone()
        });
    }
    for weight in [0, 1001] {
        bad.push(TextStyle {
            weight,
            ..style.clone()
        });
    }
    for family in [String::new(), "x".repeat(201)] {
        bad.push(TextStyle {
            family,
            ..style.clone()
        });
    }
    for letter_spacing in [-1001.0, 1001.0, f64::NAN] {
        bad.push(TextStyle {
            letter_spacing,
            ..style.clone()
        });
    }
    for line_height in [
        LineHeight::Percent(0.0),
        LineHeight::Percent(1001.0),
        LineHeight::Pixels(0.0),
        LineHeight::Pixels(10001.0),
        LineHeight::Pixels(f64::INFINITY),
    ] {
        bad.push(TextStyle {
            line_height,
            ..style.clone()
        });
    }
    for style in bad {
        assert!(
            Document::empty("bad")
                .transact(&[add(NodeKind::Text {
                    content: "a".into(),
                    style
                })])
                .is_err()
        );
    }
}
#[test]
fn image_registration_limits_idempotence_and_undo() {
    for (format, expected, w, h) in [
        (image::ImageFormat::Png, ImageFormat::Png, 2, 3),
        (image::ImageFormat::Jpeg, ImageFormat::Jpeg, 4, 1),
    ] {
        let data = encoded(format, w, h);
        let (id, asset) = images::inspect(&data).unwrap();
        assert_eq!((asset.format, asset.width, asset.height), (expected, w, h));
        assert_eq!(id.to_string().len(), 64);
        let op = Operation::AddImageAsset { data };
        assert_eq!(
            serde_json::from_value::<Operation>(serde_json::to_value(&op).unwrap()).unwrap(),
            op
        );
        let mut session = Session::new(Document::empty("before"));
        assert!(
            session
                .apply(&[add(NodeKind::Image {
                    asset: id.clone(),
                    scale_mode: ImageScaleMode::Fit,
                    corner_radius: 0.0,
                })])
                .is_err()
        );
        session
            .apply(&[
                op.clone(),
                add(NodeKind::Image {
                    asset: id,
                    scale_mode: ImageScaleMode::Fit,
                    corner_radius: 0.0,
                }),
            ])
            .unwrap();
        let revision = session.revision();
        session.apply(&[op]).unwrap();
        assert_eq!(session.revision(), revision);
        assert!(session.undo());
        assert_eq!(session.document(), &Document::empty("before"));
    }
    for data in [
        vec![0; 100],
        vec![0; MAX_IMAGE_BYTES + 1],
        encoded(image::ImageFormat::Png, MAX_IMAGE_SIDE + 1, 1),
    ] {
        assert!(
            Document::empty("bad")
                .transact(&[Operation::AddImageAsset { data }])
                .is_err()
        );
    }
}
fn rewrite(bytes: &[u8], mode: u8) -> Vec<u8> {
    let mut reader = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..reader.len() {
        let mut entry = reader.by_index(i).unwrap();
        let name = entry.name().unwrap().into_owned();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).unwrap();
        if name.starts_with("assets/") {
            if mode == 0 {
                continue;
            }
            data[20] ^= 1;
        }
        if mode == 2 && name == "manifest.json" {
            let mut value: serde_json::Value = serde_json::from_slice(&data).unwrap();
            value["schema_version"] = 5.into();
            data = serde_json::to_vec(&value).unwrap();
        }
        writer
            .start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(&data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}
#[test]
fn archives_collect_unused_and_reject_corruption() {
    let expected = image_doc();
    let mut document = expected.clone();
    let (id, asset) = images::inspect(&encoded(image::ImageFormat::Jpeg, 4, 1)).unwrap();
    document.assets.insert(id, asset);
    let bytes = dsg::to_bytes(&document).unwrap();
    assert_eq!(dsg::from_bytes(&bytes).unwrap(), expected);
    let mut archive = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
    assert_eq!(archive.len(), 3);
    let name = archive
        .file_names()
        .map(|name| name.unwrap().into_owned())
        .find(|s| s.starts_with("assets/"))
        .unwrap();
    assert_eq!(
        archive.by_name(&name).unwrap().compression(),
        zip::CompressionMethod::Stored
    );
    assert!(matches!(
        dsg::from_bytes(&rewrite(&bytes, 0)),
        Err(dsg::DsgError::BadAsset(_))
    ));
    assert!(matches!(
        dsg::from_bytes(&rewrite(&bytes, 1)),
        Err(dsg::DsgError::BadAsset(_))
    ));
    let empty = Document::empty("v5");
    assert_eq!(
        dsg::from_bytes(&rewrite(&dsg::to_bytes(&empty).unwrap(), 2)).unwrap(),
        empty
    );
}
struct Measure;
struct NonFinite;
impl TextMeasurer for NonFinite {
    fn measure(&self, _: &str, _: &TextStyle, _: Option<f64>) -> (f64, f64) {
        (f64::NAN, 10.0)
    }
}
#[test]
fn edits_measure_only_touched_text_and_reject_wrong_kinds() {
    let mut session = Session::new(Document::empty("text"));
    session.set_text_measurer(Arc::new(Measure));
    session
        .apply(&[
            add(NodeKind::Text {
                content: "Hola".into(),
                style: TextStyle::default(),
            }),
            add(NodeKind::Ellipse),
        ])
        .unwrap();
    session
        .apply(&[Operation::SetText {
            page: PageId(1),
            node: NodeId(1),
            content: "abcdef".into(),
        }])
        .unwrap();
    assert_eq!(session.document().pages[0].nodes[0].bounds.width, 48.0);
    session
        .apply(&[Operation::SetTextStyle {
            page: PageId(1),
            node: NodeId(1),
            style: TextStyle {
                size: 20.0,
                ..Default::default()
            },
        }])
        .unwrap();
    assert_eq!(session.document().pages[0].nodes[0].bounds.width, 60.0);
    session.set_text_measurer(Arc::new(NonFinite));
    let bounds = Rect::new(9.0, 8.0, 7.0, 6.0);
    session
        .apply(&[Operation::SetBounds {
            page: PageId(1),
            node: NodeId(1),
            bounds,
        }])
        .unwrap();
    assert_eq!(session.document().pages[0].nodes[0].bounds, bounds);
    let before = session.document().clone();
    for op in [
        Operation::SetText {
            page: PageId(1),
            node: NodeId(2),
            content: "x".into(),
        },
        Operation::SetTextStyle {
            page: PageId(1),
            node: NodeId(2),
            style: Default::default(),
        },
        Operation::SetText {
            page: PageId(1),
            node: NodeId(1),
            content: "x".repeat(MAX_TEXT_CHARS + 1),
        },
    ] {
        assert!(session.apply(&[op]).is_err());
        assert_eq!(session.document(), &before);
    }
}
#[test]
fn recovery_preserves_image_bytes() {
    let directory =
        std::env::temp_dir().join(format!("text-images-recovery-{}", std::process::id()));
    let mut store = designer_engine::recovery::RecoveryStore::new(&directory);
    let target = store.prepare().unwrap();
    let document = image_doc();
    target.write(&document, None).unwrap();
    drop(store);
    let store = designer_engine::recovery::RecoveryStore::new(&directory);
    let orphans = store.orphans();
    assert_eq!(orphans.len(), 1);
    assert_eq!(orphans[0].document.as_ref().unwrap(), &document);
    drop(store);
    std::fs::remove_dir_all(directory).unwrap();
}
#[test]
fn figma_import_preserves_style_and_clamps() {
    let json = serde_json::json!({"document": {"name":"import", "children":[{"type":"CANVAS", "children":[{
        "id":"text", "name":"text", "type":"TEXT", "characters":"Hola",
        "absoluteBoundingBox":{"x":0,"y":0,"width":100,"height":40},
        "style":{"fontFamily":"Example", "fontSize":24, "fontWeight":700, "italic":true,
            "lineHeightUnit":"FONT_SIZE_%", "lineHeightPercentFontSize":125,
            "letterSpacing":2, "textAlignHorizontal":"CENTER", "textAutoResize":"HEIGHT"}
    }]}]}});
    let result =
        designer_engine::import::import_figma_json(&serde_json::to_vec(&json).unwrap()).unwrap();
    let NodeKind::Text { style, .. } = &result.document.pages[0].nodes[0].kind else {
        panic!("text");
    };
    assert_eq!(
        style,
        &TextStyle {
            family: "Example".into(),
            size: 24.0,
            weight: 700,
            italic: true,
            line_height: LineHeight::Percent(125.0),
            letter_spacing: 2.0,
            align: TextAlign::Center,
            sizing: TextSizing::AutoHeight
        }
    );
    let mut json = json;
    for (resize, expected) in [
        (None, TextSizing::Fixed),
        (Some("WIDTH_AND_HEIGHT"), TextSizing::AutoWidth),
        (Some("HEIGHT"), TextSizing::AutoHeight),
        (Some("NONE"), TextSizing::Fixed),
        (Some("TRUNCATE"), TextSizing::Fixed),
        (Some("UNKNOWN"), TextSizing::Fixed),
    ] {
        let style = json["document"]["children"][0]["children"][0]["style"]
            .as_object_mut()
            .unwrap();
        style.remove("textAutoResize");
        if let Some(resize) = resize {
            style.insert("textAutoResize".into(), resize.into());
        }
        let result =
            designer_engine::import::import_figma_json(&serde_json::to_vec(&json).unwrap())
                .unwrap();
        let NodeKind::Text { style, .. } = &result.document.pages[0].nodes[0].kind else {
            panic!("text");
        };
        assert_eq!(style.sizing, expected, "textAutoResize: {resize:?}");
    }
    json["document"]["children"][0]["children"][0]["style"]["fontSize"] = 2000.into();
    let result =
        designer_engine::import::import_figma_json(&serde_json::to_vec(&json).unwrap()).unwrap();
    assert!(
        result
            .report
            .warnings
            .iter()
            .any(|w| w.detail.contains("se limitó a"))
    );
}
impl TextMeasurer for Measure {
    fn measure(&self, content: &str, style: &TextStyle, max_width: Option<f64>) -> (f64, f64) {
        let width = content.chars().count() as f64 * style.size * 0.5;
        (
            max_width.unwrap_or(width),
            (width / max_width.unwrap_or(width)).ceil() * style.size * 1.2,
        )
    }
}
#[test]
fn measurement_modes_and_bridge_commit() {
    for (sizing, expected) in [
        (TextSizing::AutoWidth, (32.0, 19.2)),
        (TextSizing::AutoHeight, (25.0, 38.4)),
        (TextSizing::Fixed, (25.0, 30.0)),
    ] {
        let mut session = Session::new(Document::empty("text"));
        let op = add(NodeKind::Text {
            content: "Hola".into(),
            style: TextStyle {
                sizing,
                ..Default::default()
            },
        });
        session.apply(std::slice::from_ref(&op)).unwrap();
        assert_eq!(session.document().pages[0].nodes[0].bounds.width, 25.0);
        session.undo();
        session.set_text_measurer(Arc::new(Measure));
        let revision = session.revision();
        designer_engine::bridge::execute_session_request(
            &mut session,
            designer_engine::bridge::SessionRequest::ApplyTransaction {
                expected_revision: revision,
                operations: vec![op],
            },
        )
        .unwrap();
        let bounds = session.document().pages[0].nodes[0].bounds;
        assert_eq!(
            (bounds.x, bounds.y, bounds.width, bounds.height),
            (3.0, 4.0, expected.0, expected.1)
        );
    }
}

#[test]
fn archives_embed_only_used_fonts_and_verify_them() {
    let mut font = vec![0, 1, 0, 0];
    font.extend_from_slice(b"pretend glyph tables");
    let mut other = vec![0, 1, 0, 0];
    other.extend_from_slice(b"another family");
    let text = NodeKind::Text {
        content: "Hola".into(),
        style: TextStyle {
            family: "lobster".into(),
            ..TextStyle::default()
        },
    };
    let (document, _) = Document::empty("fonts")
        .transact(&[
            Operation::AddFontAsset {
                family: "Lobster".into(),
                data: font.clone(),
            },
            Operation::AddFontAsset {
                family: "Unused Sans".into(),
                data: other,
            },
            add(text),
        ])
        .unwrap();
    assert_eq!(document.fonts.len(), 2);
    assert_eq!(document.used_fonts().len(), 1);
    // The same file twice is one font.
    let (again, _) = document
        .transact(&[Operation::AddFontAsset {
            family: "Lobster".into(),
            data: font.clone(),
        }])
        .unwrap();
    assert_eq!(again.fonts.len(), 2);
    let bytes = dsg::to_bytes(&document).unwrap();
    let read = dsg::from_bytes(&bytes).unwrap();
    assert_eq!(read.fonts.len(), 1);
    let only = read.fonts.values().next().unwrap();
    assert_eq!(only.family, "Lobster");
    assert_eq!(&*only.data, &font[..]);
    let mut archive = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
    let name = archive
        .file_names()
        .map(|name| name.unwrap().into_owned())
        .find(|s| s.starts_with("fonts/"))
        .unwrap();
    assert!(name.ends_with(".ttf"));
    // A tampered font is rejected.
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).unwrap();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).unwrap();
        let name = entry.name().unwrap().into_owned();
        if name.starts_with("fonts/") {
            data.push(1);
        }
        out.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        out.write_all(&data).unwrap();
    }
    let tampered = out.finish().unwrap().into_inner();
    assert!(matches!(
        dsg::from_bytes(&tampered),
        Err(dsg::DsgError::BadAsset(_))
    ));
    // Garbage is not a font.
    assert!(
        document
            .transact(&[Operation::AddFontAsset {
                family: "X".into(),
                data: b"nope".to_vec(),
            }])
            .is_err()
    );
}
