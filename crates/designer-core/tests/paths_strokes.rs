//! Geometry, validation and operation contracts.
use designer_core::*;
fn document(kind: NodeKind) -> Document {
    Document::empty("test")
        .transact(&[Operation::AddNode {
            page: PageId(1),
            parent: None,
            name: "shape".into(),
            kind,
            bounds: Rect::new(10.0, 20.0, 100.0, 50.0),
            fill: None,
        }])
        .unwrap()
        .0
}
#[test]
fn conversions_preserve_properties_and_have_deterministic_topology() {
    for (kind, lines, curves) in [
        (NodeKind::Rectangle { corner_radius: 0.0 }, 4, 0),
        (
            NodeKind::Rectangle {
                corner_radius: 10.0,
            },
            4,
            4,
        ),
        (
            NodeKind::Rectangle {
                corner_radius: 100.0,
            },
            2,
            4,
        ),
        (NodeKind::Ellipse, 0, 4),
    ] {
        let doc = document(kind);
        let (out, _) = doc
            .transact(&[Operation::ConvertToPath {
                page: PageId(1),
                node: NodeId(1),
            }])
            .unwrap();
        let node = &out.pages[0].nodes[0];
        let NodeKind::Path { path } = &node.kind else {
            panic!()
        };
        assert!(path.closed && path.is_valid());
        assert_eq!(
            path.segments
                .iter()
                .filter(|s| matches!(s, PathSegment::LineTo { .. }))
                .count(),
            lines
        );
        assert_eq!(path.segments.len(), lines + curves);
        let mut restored = node.clone();
        restored.kind = doc.pages[0].nodes[0].kind.clone();
        assert_eq!(restored, doc.pages[0].nodes[0]);
        assert!(
            out.transact(&[Operation::ConvertToPath {
                page: PageId(1),
                node: NodeId(1)
            }])
            .unwrap_err()
            .to_string()
            .contains("already a path")
        );
    }
}
#[test]
fn rejects_unsupported_conversions_and_invalid_strokes() {
    let convert = Operation::ConvertToPath {
        page: PageId(1),
        node: NodeId(1),
    };
    for kind in [
        NodeKind::Group,
        NodeKind::Text {
            style: Default::default(),
            content: String::new(),
        },
        NodeKind::Frame {
            clips_content: false,
            corner_radius: 0.0,
        },
    ] {
        assert!(
            document(kind)
                .transact(std::slice::from_ref(&convert))
                .is_err()
        );
    }
    let mut doc = document(NodeKind::Ellipse);
    for (w, h) in [(0.0, 50.0), (100.0, 0.0)] {
        doc.pages[0].nodes[0].bounds.width = w;
        doc.pages[0].nodes[0].bounds.height = h;
        assert!(doc.transact(std::slice::from_ref(&convert)).is_err());
    }
    let doc = document(NodeKind::Ellipse);
    for width in [0.0, -1.0, 1000.1, f64::NAN, f64::INFINITY, 1.0, 1000.0] {
        let stroke = Stroke {
            color: Color::rgb(0, 0, 0),
            width,
            align: Default::default(),
            sides: Default::default(),
        };
        let mut invalid = doc.clone();
        invalid.pages[0].nodes[0].stroke = Some(stroke);
        assert_eq!(invalid.validate().is_ok(), stroke.is_valid());
        assert_eq!(
            doc.transact(&[Operation::SetStroke {
                page: PageId(1),
                node: NodeId(1),
                stroke: Some(stroke)
            }])
            .is_ok(),
            stroke.is_valid()
        );
    }
    assert!(
        document(NodeKind::Group)
            .transact(&[Operation::SetStroke {
                page: PageId(1),
                node: NodeId(1),
                stroke: None
            }])
            .is_err()
    );
}

#[test]
fn invalid_easing_rejected_by_page_and_sequence_operations() {
    let doc = document(NodeKind::Ellipse);
    let mut doc = doc;
    doc.pages[0].animation.sequences.push(Sequence {
        id: SequenceId(1),
        name: String::new(),
        offset_ms: 0,
        duration_ms: 1000,
        tracks: vec![],
        morph_tracks: vec![],
        paint_tracks: Vec::new(),
        routes: Vec::new(),
        children: vec![],
    });
    let easing = Easing::CubicBezier {
        x1: 2.0,
        y1: 0.0,
        x2: 1.0,
        y2: 1.0,
    };
    assert!(
        doc.transact(&[Operation::SetSequenceKeyframe {
            page: PageId(1),
            sequence: SequenceId(1),
            node: NodeId(1),
            property: Property::X,
            time_ms: 0,
            value: 1.0,
            easing,
        }])
        .is_err()
    );
    assert!(
        doc.transact(&[Operation::SetKeyframe {
            page: PageId(1),
            node: NodeId(1),
            property: Property::X,
            time_ms: 0,
            value: 1.0,
            easing
        }])
        .is_err()
    );
}
