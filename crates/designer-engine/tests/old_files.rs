//! The files of every version of the format, each one written by the program
//! of its time, open today with all they had.
//!
//! When the format changes, [`everything`] stops compiling or its file stops
//! being like the one kept. Raise `SCHEMA_VERSION`, tell here what is new, and
//! write the file of the new version with
//! `cargo test -p designer-engine --test old_files -- --ignored`. Those of the
//! versions before are never written again.

use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Cursor, Read},
    path::PathBuf,
};

use designer_core::{
    Animation, AutoLayout, Bend, Color, ColorStyle, ComponentRole, Document, Easing, Effect,
    EffectKind, FillOverride, Gradient, GradientKind, GradientStop, HorizontalConstraint,
    ImageScaleMode, Keyframe, LayoutAlign, LayoutDirection, LayoutJustify, LineHeight, Look, Mark,
    MorphKeyframe, MorphTrack, Node, NodeId, NodeKind, NodeLayout, NodeOverride, Overridable,
    Padding, Page, PageId, PaintKeyframe, PaintPart, PaintTrack, PaintValue, PathContour, PathData,
    PathPoint, PathSegment, Preset, Property, Prototype, PrototypeState, PrototypeStateId,
    PrototypeTransition, PrototypeTrigger, Rect, Route, Sequence, SequenceId, SharedNode, Stroke,
    StrokeAlign, StrokeOverride, StrokeSides, StyleId, StyleRefs, Styles, TextAlign, TextSizing,
    TextStyle, TextStyleDef, Track, VerticalConstraint,
};
use designer_engine::dsg;
use serde_json::Value;

fn place(version: u32) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("tests/files/v{version:02}.dsg"))
}

fn kept(version: u32) -> Vec<u8> {
    std::fs::read(place(version)).unwrap_or_else(|error| {
        panic!("there is no file of version {version} ({error}); see the top of this test")
    })
}

fn entry(bytes: &[u8], name: &str) -> Value {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).expect("archive");
    let mut text = String::new();
    (archive.by_name(name).expect("entry"))
        .read_to_string(&mut text)
        .expect("text");
    serde_json::from_str(&text).expect("json")
}

/// What is in `old` and not, or not the same, in `new`.
fn lost(old: &Value, new: &Value, path: &str, all: &mut Vec<String>) {
    match (old, new) {
        (Value::Object(old), Value::Object(new)) => {
            for (key, value) in old {
                let path = format!("{path}/{key}");
                match new.get(key) {
                    Some(new) => lost(value, new, &path, all),
                    None => all.push(path),
                }
            }
        }
        (Value::Array(old), Value::Array(new)) if old.len() == new.len() => {
            for (index, (old, new)) in old.iter().zip(new).enumerate() {
                lost(old, new, &format!("{path}/{index}"), all);
            }
        }
        (Value::Number(old), Value::Number(new)) if old.as_f64() == new.as_f64() => {}
        (old, new) if old == new => {}
        (old, new) => all.push(format!("{path}: {old} is now {new}")),
    }
}

#[test]
fn the_files_of_every_version_open_with_all_they_had() {
    for version in 1..=dsg::SCHEMA_VERSION {
        let bytes = kept(version);
        let manifest = entry(&bytes, "manifest.json");
        assert_eq!(manifest["schema_version"], version);
        let document = dsg::from_bytes(&bytes)
            .unwrap_or_else(|error| panic!("version {version} does not open: {error}"));
        let new = serde_json::to_value(&document).expect("json");
        let mut all = Vec::new();
        lost(&entry(&bytes, "document.json"), &new, "", &mut all);
        assert!(all.is_empty(), "version {version} loses {all:#?}");
        // And it is saved as one of today.
        let saved = dsg::to_bytes(&document).expect("writes");
        assert_eq!(dsg::from_bytes(&saved).expect("reads"), document);
    }
}

#[test]
fn the_file_of_this_version_has_everything_there_is() {
    let bytes = kept(dsg::SCHEMA_VERSION);
    let document = everything();
    assert!(
        dsg::from_bytes(&bytes).expect("opens") == document,
        "the kept file has not everything; see the top of this test"
    );
    // The same names too, which older programs look for.
    let now = dsg::to_bytes(&document).expect("writes");
    assert!(
        entry(&now, "document.json") == entry(&bytes, "document.json"),
        "the format has changed; see the top of this test"
    );
}

/// Run by hand once for each new version, and never over a file that is there.
#[test]
#[ignore = "writes the file of a new version"]
fn write_the_file_of_this_version() {
    let place = place(dsg::SCHEMA_VERSION);
    if !place.exists() {
        std::fs::write(place, dsg::to_bytes(&everything()).expect("writes")).expect("saves");
    }
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

fn color(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color { r, g, b, a }
}

fn point(x: f64, y: f64) -> PathPoint {
    PathPoint { x, y }
}

fn gradient(kind: GradientKind) -> Gradient {
    let stop = |position, color, x, y| GradientStop {
        position,
        color,
        x,
        y,
    };
    Gradient {
        kind,
        angle: 35.0,
        stops: vec![
            stop(0.0, color(255, 120, 60, 255), 0.1, 0.2),
            stop(0.4, color(200, 60, 160, 200), 0.7, 0.3),
            stop(1.0, color(40, 30, 120, 255), 0.6, 0.9),
        ],
    }
}

fn effect(kind: EffectKind, visible: bool) -> Effect {
    Effect {
        kind,
        visible,
        blur: 12.0,
        color: color(10, 20, 30, 90),
        x: 3.0,
        y: 5.0,
        spread: 2.0,
    }
}

/// The keys of a part of the look: with it, and with nothing.
fn painted(node: NodeId, part: PaintPart) -> PaintTrack {
    let fill = gradient(GradientKind::Angular);
    let (with, without) = match part {
        PaintPart::Fill => (
            PaintValue::Fill {
                color: Some(fill.first_color()),
                gradient: Some(fill),
            },
            PaintValue::Fill {
                color: None,
                gradient: None,
            },
        ),
        PaintPart::Stroke => (
            PaintValue::Stroke {
                stroke: Some(stroke(StrokeAlign::Outside)),
            },
            PaintValue::Stroke { stroke: None },
        ),
        PaintPart::Effects => (
            PaintValue::Effects {
                effects: vec![effect(EffectKind::DropShadow, true)],
            },
            PaintValue::Effects {
                effects: Vec::new(),
            },
        ),
    };
    let key = |time_ms, value| PaintKeyframe {
        time_ms,
        value,
        easing: Easing::EaseInOut,
    };
    PaintTrack {
        node,
        part,
        keys: vec![key(0, with), key(400, without)],
    }
}

fn route(node: NodeId, faces: bool) -> Route {
    let bend = Bend {
        time_ms: 0,
        before: (-4.0, 2.0),
        after: (30.0, -12.5),
    };
    Route {
        node,
        bends: vec![bend],
        faces,
    }
}

fn stroke(align: StrokeAlign) -> Stroke {
    Stroke {
        color: color(20, 90, 80, 255),
        width: 2.5,
        align,
        sides: StrokeSides {
            top: true,
            right: false,
            bottom: true,
            left: false,
        },
    }
}

fn text_style(align: TextAlign, sizing: TextSizing, line_height: LineHeight) -> TextStyle {
    TextStyle {
        family: "Marea Sans".to_owned(),
        size: 21.0,
        weight: 700,
        italic: true,
        line_height,
        letter_spacing: 0.5,
        align,
        sizing,
    }
}

/// A closed shape, with a hole or not. Every `turn` has as many points, so
/// that one can become another.
fn shape(turn: f64, hole: bool) -> PathData {
    let line = |x, y| PathSegment::LineTo { end: point(x, y) };
    PathData {
        start: point(0.0, 0.0),
        segments: vec![
            line(0.9, turn),
            PathSegment::CubicTo {
                control1: point(1.0, 0.3),
                control2: point(0.8, 0.8),
                end: point(0.5, 1.0),
            },
        ],
        closed: true,
        more: if hole {
            vec![PathContour {
                start: point(0.25, 0.25),
                segments: vec![line(0.5, 0.25), line(0.4, 0.6)],
                closed: true,
            }]
        } else {
            Vec::new()
        },
        even_odd: hole,
    }
}

fn layout(auto: Option<AutoLayout>) -> NodeLayout {
    NodeLayout {
        auto,
        horizontal: HorizontalConstraint::Scale,
        vertical: VerticalConstraint::TopBottom,
        fill_width: true,
        fill_height: true,
        absolute: true,
    }
}

/// A layer of which only the kind and the place are said.
fn plain(id: u64, name: &str, kind: NodeKind, bounds: Rect) -> Node {
    Node {
        id: NodeId(id),
        name: name.to_owned(),
        kind,
        bounds,
        rotation: 0.0,
        fill: Some(color(240, 230, 210, 255)),
        gradient: None,
        stroke: None,
        effects: Vec::new(),
        opacity: 1.0,
        visible: true,
        locked: false,
        mark: None,
        layout: NodeLayout::default(),
        component: None,
        styles: StyleRefs::default(),
        children: Vec::new(),
    }
}

fn keys(values: [f64; 3]) -> Vec<Keyframe> {
    let bezier = Easing::CubicBezier {
        x1: 0.2,
        y1: 0.1,
        x2: 0.3,
        y2: 1.0,
    };
    let easings = [bezier, Easing::Constant, Easing::EaseOut];
    (values.into_iter().zip(easings).enumerate())
        .map(|(at, (value, easing))| Keyframe {
            time_ms: at as u32 * 300,
            value,
            easing,
        })
        .collect()
}

fn morph(node: u64) -> MorphTrack {
    MorphTrack {
        node: NodeId(node),
        keys: [(0, 0.0), (500, 0.4)]
            .map(|(time_ms, turn)| MorphKeyframe {
                time_ms,
                path: shape(turn, false),
                easing: Easing::EaseInOut,
            })
            .to_vec(),
    }
}

/// A document with everything that can be saved. No field takes its usual
/// value here by not being named, so a new one has to be added.
fn everything() -> Document {
    let (picture, asset) =
        designer_core::images::inspect(include_bytes!("files/picture.png")).expect("a picture");
    // The start of a font, which is all that is looked at to save it.
    let (font_id, font) =
        designer_core::fonts::inspect_font("Marea Sans", b"\0\x01\0\0 only its start")
            .expect("a font");
    let frame = NodeKind::Frame {
        clips_content: true,
        corner_radius: 8.0,
    };

    // One with every field of its own.
    let full = Node {
        id: NodeId(10),
        name: "Todo ñ 日本".to_owned(),
        kind: NodeKind::Rectangle {
            corner_radius: 14.0,
        },
        bounds: rect(20.0, 30.5, 200.0, 120.0),
        rotation: 30.0,
        fill: Some(color(255, 120, 60, 255)),
        gradient: Some(gradient(GradientKind::Linear)),
        stroke: Some(stroke(StrokeAlign::Inside)),
        effects: vec![
            effect(EffectKind::DropShadow, true),
            effect(EffectKind::InnerShadow, false),
            effect(EffectKind::LayerBlur, true),
            effect(EffectKind::BackgroundBlur, true),
        ],
        opacity: 0.6,
        visible: false,
        locked: true,
        mark: Some(Mark::Green),
        layout: layout(None),
        component: None,
        styles: StyleRefs {
            fill: None,
            stroke: None,
            text: None,
            preset: Some(StyleId(103)),
        },
        children: Vec::new(),
    };
    let mut nodes = vec![full];

    for (at, kind) in [
        GradientKind::Radial,
        GradientKind::Angular,
        GradientKind::Free,
    ]
    .into_iter()
    .enumerate()
    {
        let id = 11 + at as u64;
        let mut circle = plain(id, "Círculo", NodeKind::Ellipse, rect(0.0, 0.0, 40.0, 40.0));
        circle.fill = Some(gradient(kind).stops[0].color);
        circle.gradient = Some(gradient(kind));
        circle.stroke = Some(stroke([StrokeAlign::Center, StrokeAlign::Outside][at % 2]));
        circle.mark = Some([Mark::Pink, Mark::Yellow, Mark::Blue][at]);
        nodes.push(circle);
    }

    for (id, hole) in [(14, false), (37, true)] {
        let path = NodeKind::Path {
            path: shape(0.0, hole),
        };
        nodes.push(plain(id, "Trazado", path, rect(300.0, 20.0, 90.0, 60.0)));
    }

    let texts = [
        (TextAlign::Left, TextSizing::AutoWidth, LineHeight::Auto),
        (
            TextAlign::Center,
            TextSizing::AutoHeight,
            LineHeight::Percent(130.0),
        ),
        (
            TextAlign::Right,
            TextSizing::Fixed,
            LineHeight::Pixels(30.0),
        ),
        (
            TextAlign::Justify,
            TextSizing::Fixed,
            LineHeight::Pixels(28.0),
        ),
    ];
    for (at, (align, sizing, height)) in texts.into_iter().enumerate() {
        let kind = NodeKind::Text {
            content: "Café que\nsabe a costa".to_owned(),
            style: text_style(align, sizing, height),
        };
        let bounds = rect(20.0, 300.0 + 70.0 * at as f64, 240.0, 60.0);
        nodes.push(plain(15 + at as u64, "Texto", kind, bounds));
    }

    let modes = [
        ImageScaleMode::Fill,
        ImageScaleMode::Fit,
        ImageScaleMode::Stretch,
    ];
    for (at, scale_mode) in modes.into_iter().enumerate() {
        let kind = NodeKind::Image {
            asset: picture.clone(),
            scale_mode,
            corner_radius: 6.0,
        };
        let bounds = rect(300.0, 100.0 + 70.0 * at as f64, 90.0, 60.0);
        let mut image = plain(19 + at as u64, "Foto", kind, bounds);
        image.fill = None;
        nodes.push(image);
    }

    // Used by layers with nothing else, so that they look as their styles.
    let rectangle = NodeKind::Rectangle { corner_radius: 0.0 };
    let mut styled = plain(22, "Con estilos", rectangle, rect(420.0, 20.0, 60.0, 60.0));
    styled.fill = Some(gradient(GradientKind::Radial).stops[0].color);
    styled.gradient = Some(gradient(GradientKind::Radial));
    styled.stroke = Some(stroke(StrokeAlign::Center));
    styled.styles.fill = Some(StyleId(100));
    styled.styles.stroke = Some(StyleId(101));
    nodes.push(styled);
    let style = text_style(
        TextAlign::Left,
        TextSizing::AutoWidth,
        LineHeight::Pixels(26.0),
    );
    let kind = NodeKind::Text {
        content: "Con estilo".to_owned(),
        style: style.clone(),
    };
    let mut styled = plain(23, "Texto con estilo", kind, rect(420.0, 90.0, 120.0, 30.0));
    styled.styles.text = Some(StyleId(102));
    nodes.push(styled);

    let mut group = plain(24, "Grupo", NodeKind::Group, rect(420.0, 200.0, 80.0, 40.0));
    group.fill = None;
    group.children = vec![SharedNode::from(plain(
        25,
        "Dentro",
        NodeKind::Ellipse,
        rect(0.0, 0.0, 80.0, 40.0),
    ))];
    nodes.push(group);

    // Places itself what it has inside.
    let mut row = plain(26, "Fila", frame.clone(), rect(420.0, 260.0, 200.0, 60.0));
    row.layout = NodeLayout {
        auto: Some(AutoLayout {
            direction: LayoutDirection::Horizontal,
            gap: 8.0,
            padding: Padding {
                top: 4.0,
                right: 6.0,
                bottom: 8.0,
                left: 10.0,
            },
            align: LayoutAlign::Center,
            justify: LayoutJustify::SpaceBetween,
            hug_width: false,
            hug_height: false,
        }),
        ..layout(None)
    };
    row.children = [27, 28]
        .map(|id| {
            let kind = NodeKind::Rectangle { corner_radius: 4.0 };
            let x = if id == 27 { 10.0 } else { 154.0 };
            SharedNode::from(plain(id, "Ficha", kind, rect(x, 8.0, 40.0, 40.0)))
        })
        .to_vec();
    nodes.push(row);

    // A component with a variant, and one use of it with something changed.
    let button = NodeKind::Rectangle { corner_radius: 9.0 };
    let main = |id: u64, state: &str, y: f64| {
        let mut main = plain(id, "Botón", frame.clone(), rect(10.0, y, 100.0, 40.0));
        main.component = Some(ComponentRole::Main {
            properties: BTreeMap::from([("Estado".to_owned(), state.to_owned())]),
        });
        main.children = vec![SharedNode::from(plain(
            id + 1,
            "Fondo",
            button.clone(),
            rect(0.0, 0.0, 100.0, 40.0),
        ))];
        main
    };
    let mut set = plain(
        30,
        "Botones",
        frame.clone(),
        rect(20.0, 620.0, 120.0, 110.0),
    );
    set.component = Some(ComponentRole::Set);
    set.children = vec![
        SharedNode::from(main(31, "Normal", 10.0)),
        SharedNode::from(main(33, "Pulsado", 60.0)),
    ];
    nodes.push(set);
    let mut used = plain(35, "Botón", frame, rect(200.0, 620.0, 100.0, 40.0));
    used.component = Some(ComponentRole::Instance {
        main: NodeId(31),
        overridden: BTreeSet::from([Overridable::Opacity]),
    });
    used.opacity = 0.9;
    let mut copy = plain(36, "Fondo", button, rect(0.0, 0.0, 100.0, 40.0));
    copy.fill = Some(color(1, 2, 3, 255));
    copy.component = Some(ComponentRole::Copy {
        source: NodeId(32),
        overridden: BTreeSet::from([Overridable::Fill]),
    });
    used.children = vec![SharedNode::from(copy)];
    nodes.push(used);

    let moving = [
        (Property::X, [20.0, 60.0, 20.0]),
        (Property::Y, [30.0, 90.0, 40.0]),
        (Property::Width, [200.0, 100.0, 220.0]),
        (Property::Height, [120.0, 60.0, 90.0]),
        (Property::Opacity, [0.0, 1.0, 0.5]),
        (Property::Rotation, [0.0, 400.0, -30.0]),
        (Property::Radius, [0.0, 12.0, 4.0]),
    ];
    let animation = Animation {
        duration_ms: 1500,
        tracks: moving
            .map(|(property, values)| Track {
                node: NodeId(10),
                property,
                keys: keys(values),
            })
            .to_vec(),
        morph_tracks: vec![morph(14)],
        paint_tracks: PaintPart::ALL
            .map(|part| painted(NodeId(10), part))
            .to_vec(),
        routes: vec![route(NodeId(10), true)],
        sequences: vec![Sequence {
            id: SequenceId(1),
            name: "Entrada".to_owned(),
            offset_ms: 100,
            duration_ms: 900,
            tracks: vec![Track {
                node: NodeId(11),
                property: Property::X,
                keys: keys([1.0, 2.0, 3.0]),
            }],
            morph_tracks: Vec::new(),
            paint_tracks: vec![painted(NodeId(11), PaintPart::Fill)],
            routes: vec![route(NodeId(11), false)],
            children: vec![Sequence {
                id: SequenceId(2),
                name: "Dentro".to_owned(),
                offset_ms: 50,
                duration_ms: 700,
                tracks: vec![Track {
                    node: NodeId(12),
                    property: Property::Y,
                    keys: keys([4.0, 5.0, 6.0]),
                }],
                morph_tracks: Vec::new(),
                paint_tracks: Vec::new(),
                routes: Vec::new(),
                children: Vec::new(),
            }],
        }],
    };

    let state = |id, name: &str, overrides| PrototypeState {
        id: PrototypeStateId(id),
        name: name.to_owned(),
        overrides,
    };
    let change = |from, trigger, to, easing| PrototypeTransition {
        node: NodeId(11),
        from: PrototypeStateId(from),
        trigger,
        to: PrototypeStateId(to),
        duration_ms: 240,
        easing,
    };
    let prototype = Prototype {
        initial: PrototypeStateId(0),
        states: vec![
            state(0, "Inicio", Vec::new()),
            state(
                1,
                "Encima",
                vec![
                    NodeOverride {
                        bounds: Some(rect(5.0, 6.0, 50.0, 52.0)),
                        fill: Some(FillOverride::Set(color(9, 8, 7, 255))),
                        opacity: Some(0.7),
                        visible: Some(true),
                        rotation: Some(45.0),
                        gradient: Some(gradient(GradientKind::Linear)),
                        stroke: Some(StrokeOverride::Set(stroke(StrokeAlign::Inside))),
                        effects: Some(vec![effect(EffectKind::LayerBlur, true)]),
                        corner_radius: Some(9.0),
                        ..NodeOverride::new(NodeId(11))
                    },
                    NodeOverride {
                        fill: Some(FillOverride::Clear),
                        stroke: Some(StrokeOverride::Clear),
                        ..NodeOverride::new(NodeId(12))
                    },
                ],
            ),
        ],
        transitions: vec![
            change(0, PrototypeTrigger::Hover, 1, Easing::EaseIn),
            change(1, PrototypeTrigger::HoverLeave, 0, Easing::Linear),
            change(0, PrototypeTrigger::Click, 1, Easing::EaseOut),
        ],
    };

    let color_style = |name: &str, color, gradient| ColorStyle {
        name: name.to_owned(),
        color,
        gradient,
    };
    let styles = Styles {
        colors: BTreeMap::from([
            (
                StyleId(100),
                color_style(
                    "Marca",
                    gradient(GradientKind::Radial).stops[0].color,
                    Some(gradient(GradientKind::Radial)),
                ),
            ),
            (
                StyleId(101),
                color_style("Borde", stroke(StrokeAlign::Center).color, None),
            ),
        ]),
        texts: BTreeMap::from([(
            StyleId(102),
            TextStyleDef {
                name: "Título".to_owned(),
                style,
            },
        )]),
        presets: BTreeMap::from([(
            StyleId(103),
            Preset {
                name: "Tarjeta".to_owned(),
                look: Look {
                    fill: Some(color(255, 120, 60, 255)),
                    gradient: Some(gradient(GradientKind::Linear)),
                    stroke: Some(stroke(StrokeAlign::Inside)),
                    corner_radius: Some(14.0),
                    effects: vec![effect(EffectKind::DropShadow, true)],
                    opacity: 0.6,
                    text: Some(text_style(
                        TextAlign::Center,
                        TextSizing::Fixed,
                        LineHeight::Auto,
                    )),
                },
            },
        )]),
    };

    let second = Page {
        id: PageId(2),
        name: "Vacía".to_owned(),
        background: color(20, 20, 24, 255),
        nodes: Vec::new(),
        animation: Animation {
            duration_ms: 2000,
            tracks: Vec::new(),
            morph_tracks: Vec::new(),
            paint_tracks: Vec::new(),
            routes: Vec::new(),
            sequences: Vec::new(),
        },
        prototype: Prototype::default(),
    };
    let first = Page {
        id: PageId(1),
        name: "Todo".to_owned(),
        background: color(233, 230, 236, 255),
        nodes: nodes.into_iter().map(SharedNode::from).collect(),
        animation,
        prototype,
    };
    Document {
        assets: BTreeMap::from([(picture, asset)]),
        fonts: BTreeMap::from([(font_id, font)]),
        styles,
        name: "Todo".to_owned(),
        pages: vec![first.into(), second.into()],
        next_node_id: 200,
    }
}
