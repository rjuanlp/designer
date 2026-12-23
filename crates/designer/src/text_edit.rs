//! Editing text layers on the canvas: the session state and the single
//! transaction it commits.

use designer_core::{
    Color, Document, NodeId, NodeKind, Operation, Page, PageId, Placement, Rect, TextSizing,
    TextStyle,
};

use crate::text_field::EditState;

/// Text color on the dark canvas or inside a dark frame.
pub(crate) const LIGHT_INK: Color = Color::rgb(230, 230, 230);
/// Text color inside a light frame.
pub(crate) const DARK_INK: Color = Color::rgb(30, 30, 30);
/// Longest layer name taken from the content.
const NAME_CHARS: usize = 30;

/// A text layer being typed on the canvas.
#[derive(Clone, Debug)]
pub(crate) struct TextEdit {
    /// The layer being edited, or `None` for a new one.
    pub(crate) node: Option<NodeId>,
    /// Parent of a new layer.
    pub(crate) parent: Option<NodeId>,
    /// Bounds relative to the parent.
    pub(crate) bounds: Rect,
    /// Page position of the parent's origin.
    pub(crate) parent_origin: (f64, f64),
    pub(crate) style: TextStyle,
    pub(crate) fill: Color,
    pub(crate) state: EditState,
}

impl TextEdit {
    /// Start a new text at a page point. A `width` makes it wrap.
    pub(crate) fn new_text(
        point: (f64, f64),
        width: Option<f64>,
        parent: Option<(NodeId, Placement, Option<Color>)>,
    ) -> Self {
        let style = TextStyle {
            sizing: if width.is_some() {
                TextSizing::AutoHeight
            } else {
                TextSizing::AutoWidth
            },
            ..TextStyle::default()
        };
        let place = parent.map_or(Placement::PAGE, |(_, place, _)| place);
        // In a turned frame it is as turned as the rest.
        let point = place.turn().undo().apply(point);
        let parent_origin = (place.area.x, place.area.y);
        let height = style.size * 1.3;
        Self {
            node: None,
            parent: parent.map(|(id, _, _)| id),
            bounds: Rect::new(
                (point.0 - parent_origin.0).round(),
                (point.1 - parent_origin.1).round(),
                width.unwrap_or(1.0).max(1.0),
                height,
            ),
            parent_origin,
            fill: default_ink(parent.and_then(|(_, _, fill)| fill)),
            style,
            state: EditState::multiline(String::new()),
        }
    }

    /// Edit an existing text layer, with all of its content selected.
    pub(crate) fn existing(page: &Page, id: NodeId, absolute: Rect) -> Option<Self> {
        let node = page.node(id)?;
        let NodeKind::Text { content, style } = &node.kind else {
            return None;
        };
        let mut state = EditState::multiline(content.clone());
        state.select_all();
        Some(Self {
            node: Some(id),
            parent: None,
            bounds: node.bounds,
            parent_origin: (absolute.x - node.bounds.x, absolute.y - node.bounds.y),
            style: style.clone(),
            fill: node.fill.unwrap_or(LIGHT_INK),
            state,
        })
    }

    /// Take the style, color and box that an operation gives the text in a
    /// document that shows it, for a new text that is not in one yet.
    pub(crate) fn change(
        &mut self,
        shown: &Document,
        page: PageId,
        id: NodeId,
        change: impl FnOnce(&Page, NodeId) -> Result<Operation, ()>,
    ) -> Result<(), ()> {
        let operation = change(shown.page(page).ok_or(())?, id)?;
        let moved = matches!(operation, Operation::SetBounds { .. });
        let (changed, _) = shown.transact(&[operation]).map_err(|_| ())?;
        let node = changed
            .page(page)
            .and_then(|page| page.node(id))
            .ok_or(())?;
        if let NodeKind::Text { style, .. } = &node.kind {
            self.style = style.clone();
        }
        self.fill = node.fill.unwrap_or(self.fill);
        if moved {
            self.bounds = node.bounds;
        }
        Ok(())
    }

    /// Top-left of the text box on the page.
    pub(crate) fn origin(&self) -> (f64, f64) {
        (
            self.parent_origin.0 + self.bounds.x,
            self.parent_origin.1 + self.bounds.y,
        )
    }

    /// The wrapping width the renderer uses for this text.
    pub(crate) fn layout_width(&self) -> Option<f64> {
        (self.style.sizing != TextSizing::AutoWidth).then_some(self.bounds.width)
    }

    /// The single transaction that ends the edit, if anything changed.
    /// A new text left empty creates nothing; an existing text emptied is
    /// deleted.
    pub(crate) fn commit_operations(&self, page: PageId) -> Option<Vec<Operation>> {
        let content = self.state.text();
        match self.node {
            None if content.trim().is_empty() => None,
            None => Some(vec![Operation::AddNode {
                page,
                parent: self.parent,
                name: layer_name(content),
                kind: NodeKind::Text {
                    content: content.to_owned(),
                    style: self.style.clone(),
                },
                bounds: self.bounds,
                fill: Some(self.fill),
            }]),
            Some(node) if content.is_empty() => Some(vec![Operation::DeleteNode { page, node }]),
            Some(node) => Some(vec![Operation::SetText {
                page,
                node,
                content: content.to_owned(),
            }]),
        }
    }

    /// The document as it would look with the text typed so far, so the
    /// canvas shows exactly what will be committed. `measure` gives the
    /// laid-out size for automatic boxes.
    pub(crate) fn preview(
        &self,
        document: &Document,
        page: PageId,
        measure: impl FnOnce(&str, &TextStyle, Option<f64>) -> (f64, f64),
    ) -> Option<(Document, NodeId)> {
        let content = self.state.text();
        let mut bounds = self.bounds;
        if self.style.sizing != TextSizing::Fixed {
            let (w, h) = measure(content, &self.style, self.layout_width());
            if self.style.sizing == TextSizing::AutoWidth {
                bounds.width = w.max(1.0);
            }
            bounds.height = h.max(1.0);
        }
        let (operations, id) = match self.node {
            None => (
                vec![Operation::AddNode {
                    page,
                    parent: self.parent,
                    name: layer_name(content),
                    kind: NodeKind::Text {
                        content: content.to_owned(),
                        style: self.style.clone(),
                    },
                    bounds,
                    fill: Some(self.fill),
                }],
                NodeId(document.next_node_id),
            ),
            Some(node) => (
                vec![
                    Operation::SetText {
                        page,
                        node,
                        content: content.to_owned(),
                    },
                    Operation::SetBounds { page, node, bounds },
                ],
                node,
            ),
        };
        let (document, _) = document.transact(&operations).ok()?;
        Some((document, id))
    }
}

/// The innermost visible, unlocked frame under a page point: its id,
/// place and fill. New text goes inside it.
pub(crate) fn frame_at(
    page: &Page,
    point: (f64, f64),
) -> Option<(NodeId, Placement, Option<Color>)> {
    fn find(
        nodes: &[designer_core::SharedNode],
        parent: Placement,
        point: (f64, f64),
    ) -> Option<(NodeId, Placement, Option<Color>)> {
        nodes.iter().rev().find_map(|node| {
            if !node.visible || node.locked {
                return None;
            }
            let place = parent.child(node);
            let inside = place.contains(point);
            let clips = matches!(
                node.kind,
                NodeKind::Frame {
                    clips_content: true,
                    corner_radius: 0.0,
                }
            );
            if clips && !inside {
                return None;
            }
            find(&node.children, place, point).or_else(|| {
                (inside && matches!(node.kind, NodeKind::Frame { .. }))
                    .then_some((node.id, place, node.fill))
            })
        })
    }
    find(&page.nodes, Placement::PAGE, point)
}

/// Layer name for a new text: its first line, shortened.
pub(crate) fn layer_name(content: &str) -> String {
    let name: String = content
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .chars()
        .take(NAME_CHARS)
        .collect();
    if name.is_empty() {
        crate::strings::kind_label(&NodeKind::Text {
            content: String::new(),
            style: TextStyle::default(),
        })
        .to_owned()
    } else {
        name
    }
}

/// Readable default text color over a parent fill (the dark canvas when
/// there is none).
pub(crate) fn default_ink(background: Option<Color>) -> Color {
    let Some(c) = background.filter(|c| c.a > 127) else {
        return LIGHT_INK;
    };
    let luminance =
        (0.2126 * f64::from(c.r) + 0.7152 * f64::from(c.g) + 0.0722 * f64::from(c.b)) / 255.0;
    if luminance > 0.5 { DARK_INK } else { LIGHT_INK }
}

#[cfg(test)]
mod tests {
    use super::*;
    use designer_core::sample_document;

    fn measure(content: &str, style: &TextStyle, width: Option<f64>) -> (f64, f64) {
        let w = content.chars().count() as f64 * style.size * 0.5;
        (
            width.unwrap_or(w).min(w.max(1.0)),
            (content.lines().count().max(1)) as f64 * 20.0,
        )
    }

    #[test]
    fn names_and_ink_follow_the_content_and_background() {
        assert_eq!(layer_name("\n  Hola mundo  \nsegunda"), "Hola mundo");
        assert_eq!(layer_name("   "), "Texto");
        assert_eq!(layer_name(&"x".repeat(40)).chars().count(), 30);
        assert_eq!(default_ink(None), LIGHT_INK);
        assert_eq!(default_ink(Some(Color::rgb(255, 255, 255))), DARK_INK);
        assert_eq!(default_ink(Some(Color::rgb(20, 20, 30))), LIGHT_INK);
    }

    #[test]
    fn new_text_goes_into_the_innermost_frame_under_the_pointer() {
        let doc = sample_document();
        let page = &doc.pages[0];
        // Outside every frame: top level.
        assert_eq!(frame_at(page, (-5000.0, -5000.0)), None);
        // Inside some frame of the sample: that frame or a nested one.
        let frame = page
            .nodes
            .iter()
            .find(|n| matches!(n.kind, NodeKind::Frame { .. }) && !n.locked && n.visible)
            .expect("the sample has a frame");
        let inside = (frame.bounds.x + 1.0, frame.bounds.y + 1.0);
        let bounds = frame_at(page, inside).unwrap().1.area;
        assert!(bounds.x <= inside.0 && bounds.y <= inside.1);
        let edit = TextEdit::new_text(inside, None, frame_at(page, inside));
        assert_eq!(edit.origin().0.round(), inside.0.round());
    }

    #[test]
    fn new_text_commits_one_add_or_nothing() {
        let doc = sample_document();
        let page = &doc.pages[0];
        let mut edit = TextEdit::new_text((10.4, 20.6), None, None);
        assert_eq!(edit.commit_operations(page.id), None);
        edit.state.replace(None, "  ", false);
        assert_eq!(edit.commit_operations(page.id), None);
        edit.state.replace(None, "Hola", false);
        let ops = edit.commit_operations(page.id).unwrap();
        assert!(
            matches!(&ops[..], [Operation::AddNode { name, bounds, kind: NodeKind::Text { style, .. }, .. }]
            if name == "Hola" && bounds.x == 10.0 && bounds.y == 21.0
                && style.sizing == TextSizing::AutoWidth)
        );
        let (preview, id) = edit.preview(&doc, page.id, measure).unwrap();
        assert_eq!(id, NodeId(doc.next_node_id));
        assert!(preview.pages[0].node(id).unwrap().bounds.width > 1.0);
        let wrapped = TextEdit::new_text((0.0, 0.0), Some(120.0), None);
        assert_eq!(wrapped.style.sizing, TextSizing::AutoHeight);
        assert_eq!(wrapped.layout_width(), Some(120.0));
    }

    #[test]
    fn existing_text_commits_set_text_or_delete() {
        let mut doc = sample_document();
        let id = doc.pages[0].nodes[0].id;
        let n = &mut doc.pages[0].nodes[0];
        n.locked = false;
        n.kind = NodeKind::Text {
            content: "Viejo".into(),
            style: TextStyle::default(),
        };
        let page = doc.pages[0].clone();
        let absolute = page.nodes[0].bounds;
        let mut edit = TextEdit::existing(&page, id, absolute).unwrap();
        assert_eq!(edit.state.selection(), 0..5);
        edit.state.replace(None, "Nuevo", false);
        assert!(matches!(&edit.commit_operations(page.id).unwrap()[..],
            [Operation::SetText { content, .. }] if content == "Nuevo"));
        let (preview, _) = edit.preview(&doc, page.id, measure).unwrap();
        assert!(matches!(&preview.pages[0].node(id).unwrap().kind,
            NodeKind::Text { content, .. } if content == "Nuevo"));
        edit.state.select_all();
        edit.state.delete(false);
        assert!(matches!(&edit.commit_operations(page.id).unwrap()[..],
            [Operation::DeleteNode { node, .. }] if *node == id));
        assert!(TextEdit::existing(&sample_document().pages[0], NodeId(9999), absolute).is_none());
    }

    #[test]
    fn a_new_text_takes_a_font_before_it_is_in_the_document() {
        use crate::inspector::{self, Field};
        let document = Document::empty("t");
        let page = document.pages[0].id;
        for typed in ["", "Hola"] {
            let mut edit = TextEdit::new_text((10.0, 20.0), None, None);
            edit.state.replace(None, typed, false);
            let (shown, id) = edit
                .preview(&document, page, |_, _, _| (50.0, 20.0))
                .unwrap();
            // The document knows nothing about it, which is why choosing a
            // font used to fail.
            let family =
                |page: &Page, id| inspector::operation(page, id, Field::FontFamily, "Montserrat");
            assert!(family(document.page(page).unwrap(), id).is_err());
            edit.change(&shown, page, id, family).unwrap();
            assert_eq!(edit.style.family, "Montserrat");
            assert_eq!(edit.bounds.x, 10.0);
        }
        let mut edit = TextEdit::new_text((10.0, 20.0), None, None);
        edit.state.replace(None, "Hola", false);
        edit.style.family = "Montserrat".into();
        let (document, _) = document
            .transact(&edit.commit_operations(page).unwrap())
            .unwrap();
        let NodeKind::Text { style, .. } = &document.pages[0].nodes[0].kind else {
            panic!("a text");
        };
        assert_eq!(style.family, "Montserrat");
    }
}
