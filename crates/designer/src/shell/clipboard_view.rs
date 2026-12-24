//! Copying, cutting and pasting layers, also between documents.
//!
//! The layers travel in the clipboard as the operations that would add them,
//! next to a plain text with their names, so another window of Designer can
//! paste them too.

use super::*;
use designer_core::{ComponentRole, Placement};
use designer_ui::ClipboardItem;
use serde_json::{Value, json};

/// Distance of a pasted layer from the one it would cover.
const STEP: f64 = 10.0;

/// Whether layers can be added to one that already holds some.
fn is_open(node: &Node) -> bool {
    !node.locked
        && !matches!(
            node.component,
            Some(ComponentRole::Set | ComponentRole::Instance { .. } | ComponentRole::Copy { .. })
        )
}

/// Leave a layer without links to the document it comes from.
fn unlink(node: &mut Node) {
    node.component = None;
    node.styles = Default::default();
    node.children.iter_mut().for_each(|child| unlink(child));
}

/// The images and fonts some layers use.
fn resources(document: &Document, nodes: &[&Node]) -> Vec<Operation> {
    fn walk(node: &Node, images: &mut Vec<designer_core::AssetId>, families: &mut Vec<String>) {
        match &node.kind {
            NodeKind::Image { asset, .. } => images.push(asset.clone()),
            NodeKind::Text { style, .. } => families.push(style.family.clone()),
            _ => {}
        }
        for child in &node.children {
            walk(child, images, families);
        }
    }
    let (mut images, mut families) = (Vec::new(), Vec::new());
    for node in nodes {
        walk(node, &mut images, &mut families);
    }
    let images = document
        .assets
        .iter()
        .filter(|(id, _)| images.contains(id))
        .map(|(_, asset)| Operation::AddImageAsset {
            data: asset.data.to_vec(),
        });
    let fonts = document
        .fonts
        .values()
        .filter(|font| families.contains(&font.family))
        .map(|font| Operation::AddFontAsset {
            family: font.family.clone(),
            data: font.data.to_vec(),
        });
    images.chain(fonts).collect()
}

/// The operations that paste what the clipboard holds. `here` identifies the
/// document and `middle` is the point of the page in view.
fn paste_operations(
    copied: &Value,
    here: &str,
    page: &Page,
    middle: (f64, f64),
) -> Option<Vec<Operation>> {
    let same = copied["source"].as_str() == Some(here);
    let layers: Vec<Operation> = serde_json::from_value(copied["layers"].clone()).ok()?;
    // Text from elsewhere only gets to add layers and what they use.
    let mut operations = if same {
        Vec::new()
    } else {
        let resources: Vec<Operation> = serde_json::from_value(copied["resources"].clone()).ok()?;
        let known = resources.iter().all(|operation| {
            matches!(
                operation,
                Operation::AddImageAsset { .. } | Operation::AddFontAsset { .. }
            )
        });
        known.then_some(resources)?
    };
    let mut nodes = Vec::new();
    for layer in layers {
        let Operation::InsertNode {
            page: from,
            parent,
            node,
        } = layer
        else {
            return None;
        };
        nodes.push((from, parent, *node));
    }
    let beside = same
        && nodes.iter().all(|(from, parent, _)| {
            *from == page.id && parent.is_none_or(|id| page.node(id).is_some_and(is_open))
        });
    if beside {
        for (_, parent, mut node) in nodes {
            let siblings = parent
                .and_then(|id| page.node(id))
                .map_or(&page.nodes[..], |parent| &parent.children[..]);
            // As many steps as layers are enough. Without a limit it would not
            // end for a layer so far away that a step does not move it.
            for _ in siblings {
                if !siblings.iter().any(|other| other.bounds == node.bounds) {
                    break;
                }
                node.bounds = node.bounds.translated(STEP, STEP);
            }
            operations.push(Operation::InsertNode {
                page: page.id,
                parent,
                node: Box::new(node),
            });
        }
        return Some(operations);
    }
    // Elsewhere, in the middle of the view, inside the frame that is there.
    let places: Vec<(f64, f64)> = serde_json::from_value(copied["places"].clone()).ok()?;
    if places.len() != nodes.len() {
        return None;
    }
    let ends = nodes.iter().zip(&places).map(|((.., node), at)| {
        let end = (at.0 + node.bounds.width, at.1 + node.bounds.height);
        (at.0, at.1, end.0, end.1)
    });
    let all = ends.reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))?;
    let (dx, dy) = (
        (middle.0 - (all.0 + all.2) / 2.0).round(),
        (middle.1 - (all.1 + all.3) / 2.0).round(),
    );
    let frames = nodes
        .iter()
        .any(|(.., node)| matches!(node.kind, NodeKind::Frame { .. }));
    let parent = crate::text_edit::frame_at(page, middle)
        .filter(|(id, ..)| !frames && page.node(*id).is_some_and(is_open));
    let place = parent.map_or(Placement::PAGE, |(_, place, _)| place);
    for ((.., mut node), at) in nodes.into_iter().zip(places) {
        if !same {
            unlink(&mut node);
        }
        let area = node.bounds;
        let area = Rect::new(at.0 + dx, at.1 + dy, area.width, area.height);
        (node.bounds, _) = place.relative(Placement { area, angle: 0.0 });
        operations.push(Operation::InsertNode {
            page: page.id,
            parent: parent.map(|(id, ..)| id),
            node: Box::new(node),
        });
    }
    Some(operations)
}

/// What to put in the clipboard for some layers: their names and themselves.
fn copied(document: &Document, page: &Page, nodes: &[&Node], here: &str) -> (String, Value) {
    let names: Vec<&str> = nodes.iter().map(|node| node.name.as_str()).collect();
    let places: Vec<(f64, f64)> = nodes
        .iter()
        .filter_map(|node| page.placement(node.id))
        .map(|at| (at.area.x, at.area.y))
        .collect();
    let layers: Vec<Operation> = nodes
        .iter()
        .map(|node| Operation::InsertNode {
            page: page.id,
            parent: crate::inspector::parent_of(page, node.id).map(|parent| parent.id),
            node: Box::new((*node).clone()),
        })
        .collect();
    let value = json!({
        "source": here,
        "places": places,
        "layers": layers,
        "resources": resources(document, nodes),
    });
    (names.join("\n"), value)
}

impl Shell {
    /// Tells this document from any other, also in other windows.
    fn document_mark(&self) -> String {
        format!("{}-{}", std::process::id(), self.view_epoch)
    }

    pub(super) fn copy_layers(&mut self, cx: &mut Context<Self>) -> bool {
        let document = self.session.document();
        let Some(page) = document.page(self.page) else {
            return false;
        };
        let nodes = crate::layers::roots(&page.nodes, &self.selected_set());
        if nodes.is_empty() {
            return false;
        }
        let (names, value) = copied(document, page, &nodes, &self.document_mark());
        cx.write_to_clipboard(ClipboardItem::new_string_with_metadata(
            names,
            value.to_string(),
        ));
        true
    }

    pub(super) fn cut_layers(&mut self, cx: &mut Context<Self>) {
        if self.copy_layers(cx) {
            self.delete_layers(cx);
        }
    }

    pub(super) fn paste_layers(&mut self, window: &Window, cx: &mut Context<Self>) {
        let value: Option<Value> = cx
            .read_from_clipboard()
            .and_then(|item| serde_json::from_str(item.metadata()?).ok());
        let view = self.canvas.borrow().visible_page_rect();
        let middle = view.map_or((0.0, 0.0), |view| {
            (view.x + view.width / 2.0, view.y + view.height / 2.0)
        });
        let operations = value.and_then(|value| {
            let page = self.session.document().page(self.page)?;
            paste_operations(&value, &self.document_mark(), page, middle)
        });
        let Some(operations) = operations.filter(|operations| !operations.is_empty()) else {
            if self.paste_pictures(window.mouse_position(), cx) {
                return;
            }
            self.status = Some(strings::nothing_to_paste().into());
            return cx.notify();
        };
        self.add_layers(&operations, cx);
    }

    /// Paste the image files or the picture copied in another program.
    /// They go where the pointer is, or in the middle of what is seen if it is
    /// not over the canvas. Returns whether there was something.
    fn paste_pictures(&mut self, pointer: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let at = (self.canvas.borrow())
            .page_point(f32::from(pointer.x), f32::from(pointer.y))
            .filter(|_| self.over_canvas(pointer));
        let files = cx.read_files_from_clipboard();
        if !files.is_empty() {
            self.insert_images(files, at, cx);
            return true;
        }
        let Some(picture) = cx.read_picture_from_clipboard() else {
            return false;
        };
        let image = picture.and_then(|data| {
            designer_engine::images::import_image_data(data).map_err(|error| error.to_string())
        });
        match image {
            Ok(image) => {
                let name = strings::pasted_image().to_owned();
                self.place_images(&[(name, image)], at, None, cx);
            }
            Err(error) => {
                self.status = Some(Notice::lasting(strings::paste_image_failed(&error)));
                cx.notify();
            }
        }
        true
    }

    fn commands_here(&self) -> bool {
        self.screen.edits() && self.commands_reach()
    }

    pub(super) fn copy_action(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if self.commands_here() {
            self.copy_layers(cx);
        }
    }

    pub(super) fn cut_action(&mut self, _: &Cut, _: &mut Window, cx: &mut Context<Self>) {
        if self.commands_here() {
            self.cut_layers(cx);
        }
    }

    pub(super) fn paste_action(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if self.commands_here() {
            self.paste_layers(window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: PageId = PageId(1);

    fn add(parent: Option<u64>, kind: NodeKind, bounds: Rect) -> Operation {
        Operation::AddNode {
            page: PAGE,
            parent: parent.map(NodeId),
            name: "n".into(),
            kind,
            bounds,
            fill: None,
        }
    }

    /// Frame 1 at (100, 100) with rectangle 2 inside, at (10, 20).
    fn document() -> Document {
        let frame = NodeKind::Frame {
            clips_content: true,
            corner_radius: 0.0,
        };
        let rectangle = NodeKind::Rectangle { corner_radius: 0.0 };
        let operations = [
            add(None, frame, Rect::new(100.0, 100.0, 200.0, 200.0)),
            add(Some(1), rectangle, Rect::new(10.0, 20.0, 40.0, 40.0)),
        ];
        Document::empty("d").transact(&operations).unwrap().0
    }

    fn paste(value: &Value, here: &str, document: &Document) -> Document {
        let page = document.page(PAGE).unwrap();
        let operations = paste_operations(value, here, page, (200.0, 200.0)).unwrap();
        document.transact(&operations).unwrap().0
    }

    fn copy(document: &Document, id: u64) -> Value {
        let page = document.page(PAGE).unwrap();
        copied(document, page, &[page.node(NodeId(id)).unwrap()], "a").1
    }

    #[test]
    fn pasting_beside_the_original_never_covers_a_layer() {
        let doc = document();
        let value = copy(&doc, 2);
        let doc = paste(&value, "a", &paste(&value, "a", &doc));
        let frame = doc.page(PAGE).unwrap().node(NodeId(1)).unwrap();
        let x: Vec<f64> = frame.children.iter().map(|n| n.bounds.x).collect();
        assert_eq!(x, [10.0, 20.0, 30.0]);
        // After cutting, it goes back to its place.
        let (cut, _) = document()
            .transact(&[Operation::DeleteNode {
                page: PAGE,
                node: NodeId(2),
            }])
            .unwrap();
        let back = paste(&value, "a", &cut);
        let frame = back.page(PAGE).unwrap().node(NodeId(1)).unwrap();
        assert_eq!(frame.children[0].bounds.x, 10.0);
    }

    #[test]
    fn pasting_a_layer_that_is_extremely_far_away_ends() {
        let far = add(
            None,
            NodeKind::Rectangle { corner_radius: 0.0 },
            Rect::new(1e300, 1e300, 40.0, 40.0),
        );
        let doc = Document::empty("d").transact(&[far]).unwrap().0;
        let pasted = paste(&copy(&doc, 1), "a", &doc);
        assert_eq!(pasted.page(PAGE).unwrap().nodes.len(), 2);
    }

    #[test]
    fn another_document_gets_it_in_the_middle_of_the_view() {
        let value = copy(&document(), 2);
        let empty = paste(&value, "b", &Document::empty("other"));
        let node = &empty.page(PAGE).unwrap().nodes[0];
        assert_eq!(node.bounds, Rect::new(180.0, 180.0, 40.0, 40.0));
        // Inside the frame that is there, but a frame goes on the page.
        let other = paste(&value, "b", &document());
        let frame = other.page(PAGE).unwrap().node(NodeId(1)).unwrap();
        assert_eq!(frame.children[1].bounds, Rect::new(80.0, 80.0, 40.0, 40.0));
        let other = paste(&copy(&document(), 1), "b", &document());
        assert_eq!(other.page(PAGE).unwrap().nodes.len(), 2);
    }

    #[test]
    fn a_clipboard_with_other_operations_is_refused() {
        let doc = document();
        let page = doc.page(PAGE).unwrap();
        let delete = [Operation::DeletePage { page: PAGE }];
        let mut value = copy(&doc, 2);
        value["resources"] = json!(delete);
        assert_eq!(paste_operations(&value, "b", page, (0.0, 0.0)), None);
        value["layers"] = json!(delete);
        assert_eq!(paste_operations(&value, "a", page, (0.0, 0.0)), None);
        assert_eq!(paste_operations(&json!("x"), "a", page, (0.0, 0.0)), None);
    }
}
