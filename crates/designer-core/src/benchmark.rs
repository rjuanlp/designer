//! Generated documents for the hardware benchmark.
//!
//! A scene is a grid of small cards, each five layers: a frame with a
//! stroke, a rounded rectangle, an ellipse, a stroked rectangle and a line of
//! text. One card in ten is an instance of a main component, so the
//! benchmark also pays for keeping instances in step with their main.

use crate::{
    Color, ComponentRole, Document, Node, NodeId, NodeKind, Operation, PageId, Rect, SharedNode,
    Stroke, TextSizing, TextStyle,
};

/// Layers in one card.
pub const LAYERS_PER_CARD: usize = 5;
/// One card in this many is an instance of the main component.
pub const INSTANCE_EVERY: usize = 10;

const CARD: (f64, f64) = (160.0, 96.0);
const GAP: f64 = 24.0;
const PAPER: Color = Color::rgb(242, 244, 248);
const INK: Color = Color::rgb(24, 25, 29);
const ACCENT: Color = Color::rgb(105, 87, 235);
const WARM: Color = Color::rgb(240, 138, 93);
const MINT: Color = Color::rgb(92, 200, 165);
const SOFT: Color = Color::rgb(222, 226, 235);

/// A generated scene and the layers the benchmark edits.
#[derive(Clone, Debug)]
pub struct Scene {
    /// The document, already validated.
    pub document: Document,
    /// Its only page.
    pub page: PageId,
    /// Layers in the document, counting the layers inside instances.
    pub layers: usize,
    /// Number of instances of the main component.
    pub instances: usize,
    /// The main component card.
    pub main: NodeId,
    /// A layer inside the main; editing it reaches every instance.
    pub main_layer: NodeId,
    /// A layer of an ordinary card; editing it reaches no instance.
    pub plain_layer: NodeId,
}

/// Errors building a scene.
#[derive(Debug, PartialEq, Eq)]
pub enum SceneError {
    /// The requested size is below one card or above the supported maximum.
    Size(usize),
    /// A generated transaction was refused, which is a bug.
    Refused(String),
}

impl std::fmt::Display for SceneError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Size(layers) => write!(
                f,
                "a benchmark scene needs {LAYERS_PER_CARD} to {MAX_LAYERS} layers, got {layers}"
            ),
            Self::Refused(error) => write!(f, "the generated scene was refused: {error}"),
        }
    }
}

impl std::error::Error for SceneError {}

/// Largest scene the benchmark builds.
pub const MAX_LAYERS: usize = 50_000;

/// Build a scene of about `layers` layers (rounded down to whole cards).
pub fn scene(layers: usize) -> Result<Scene, SceneError> {
    if !(LAYERS_PER_CARD..=MAX_LAYERS).contains(&layers) {
        return Err(SceneError::Size(layers));
    }
    let cards = layers / LAYERS_PER_CARD;
    let instances = cards / INSTANCE_EVERY;
    let plain = cards - instances;
    let columns = (cards as f64).sqrt().ceil().max(1.0) as usize;
    let slot = |index: usize| {
        (
            (index % columns) as f64 * (CARD.0 + GAP),
            (index / columns) as f64 * (CARD.1 + GAP),
        )
    };

    let mut document = Document::empty("Benchmark");
    let page = document.pages[0].id;
    let mut next = 0u64;
    let mut id = || {
        next += 1;
        NodeId(next)
    };
    let mut nodes = Vec::with_capacity(plain);
    for index in 0..plain {
        nodes.push(card(&mut id, index, slot(index)));
    }
    let main = nodes[0].id;
    let main_layer = nodes[0].children[0].id;
    let plain_layer = nodes.get(1).map_or(main_layer, |n| n.children[0].id);
    document.pages[0].nodes = nodes;
    document.next_node_id = next + 1;

    let refused = |error: crate::CommandError| SceneError::Refused(error.to_string());
    document = document
        .transact(&[Operation::CreateComponent { page, node: main }])
        .map_err(refused)?
        .0;
    let adds: Vec<Operation> = (plain..cards)
        .map(|index| {
            let (x, y) = slot(index);
            Operation::AddInstance {
                page,
                parent: None,
                main,
                x,
                y,
            }
        })
        .collect();
    for batch in adds.chunks(crate::MAX_OPERATIONS) {
        document = document.transact(batch).map_err(refused)?.0;
    }
    debug_assert!(matches!(
        document.pages[0]
            .node(main)
            .and_then(|n| n.component.as_ref()),
        Some(ComponentRole::Main { .. })
    ));
    Ok(Scene {
        layers: document.pages[0].node_count(),
        document,
        page,
        instances,
        main,
        main_layer,
        plain_layer,
    })
}

fn layer(
    id: NodeId,
    name: String,
    kind: NodeKind,
    bounds: Rect,
    fill: Option<Color>,
) -> SharedNode {
    SharedNode::from(Node {
        id,
        name,
        kind,
        bounds,
        fill,
        stroke: None,
        gradient: None,
        effects: Vec::new(),
        opacity: 1.0,
        visible: true,
        locked: false,
        rotation: 0.0,
        mark: None,
        styles: Default::default(),
        component: None,
        layout: Default::default(),
        children: Vec::new(),
    })
}

fn card(id: &mut impl FnMut() -> NodeId, index: usize, (x, y): (f64, f64)) -> SharedNode {
    let number = index + 1;
    let mut frame = layer(
        id(),
        format!("Tarjeta {number}"),
        NodeKind::Frame {
            clips_content: true,
            corner_radius: 0.0,
        },
        Rect::new(x, y, CARD.0, CARD.1),
        Some(PAPER),
    );
    frame.stroke = Some(Stroke {
        color: SOFT,
        width: 1.0,
        align: Default::default(),
        sides: Default::default(),
    });
    let mut outline = layer(
        id(),
        "Contorno".into(),
        NodeKind::Rectangle { corner_radius: 4.0 },
        Rect::new(56.0, 52.0, 92.0, 32.0),
        None,
    );
    outline.stroke = Some(Stroke {
        color: ACCENT,
        width: 2.0,
        align: Default::default(),
        sides: Default::default(),
    });
    frame.children = vec![
        layer(
            id(),
            "Banda".into(),
            NodeKind::Rectangle { corner_radius: 8.0 },
            Rect::new(8.0, 8.0, 144.0, 32.0),
            Some(if index.is_multiple_of(2) {
                ACCENT
            } else {
                MINT
            }),
        ),
        layer(
            id(),
            "Punto".into(),
            NodeKind::Ellipse,
            Rect::new(12.0, 52.0, 32.0, 32.0),
            Some(WARM),
        ),
        outline,
        layer(
            id(),
            "Título".into(),
            NodeKind::Text {
                content: format!("Tarjeta {number}"),
                style: TextStyle {
                    size: 12.0,
                    sizing: TextSizing::Fixed,
                    ..TextStyle::default()
                },
            },
            Rect::new(64.0, 60.0, 80.0, 16.0),
            Some(INK),
        ),
    ];
    frame
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scenes_have_the_requested_layers_and_one_instance_in_ten_cards() {
        for layers in [100, 1_000, 5_000] {
            let scene = scene(layers).expect("a scene");
            assert_eq!(scene.layers, layers);
            assert_eq!(scene.instances, layers / LAYERS_PER_CARD / INSTANCE_EVERY);
            let page = &scene.document.pages[0];
            let instances = page
                .nodes
                .iter()
                .filter(|n| matches!(n.component, Some(ComponentRole::Instance { .. })))
                .count();
            assert_eq!(instances, scene.instances);
            assert!(page.node(scene.main_layer).is_some());
            assert_ne!(scene.main_layer, scene.plain_layer);
        }
    }

    #[test]
    fn an_edit_to_the_main_reaches_every_instance() {
        let scene = scene(1_000).expect("a scene");
        let (after, _) = scene
            .document
            .transact(&[Operation::SetFill {
                page: scene.page,
                node: scene.main_layer,
                fill: Some(Color::rgb(1, 2, 3)),
            }])
            .expect("an edit");
        let page = &after.pages[0];
        let reached = page
            .nodes
            .iter()
            .filter(|n| matches!(n.component, Some(ComponentRole::Instance { .. })))
            .filter(|n| n.children[0].fill == Some(Color::rgb(1, 2, 3)))
            .count();
        assert_eq!(reached, scene.instances);
    }

    #[test]
    fn sizes_outside_the_range_are_refused() {
        assert_eq!(scene(4).unwrap_err(), SceneError::Size(4));
        assert_eq!(
            scene(MAX_LAYERS + 1).unwrap_err(),
            SceneError::Size(MAX_LAYERS + 1)
        );
    }
}
