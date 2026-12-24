//! Placing inserted or dropped image files on the page.

use std::path::Path;

use designer_core::{ImageScaleMode, NodeId, NodeKind, Operation, Page, PageId, Placement, Rect};
use designer_engine::images::ImportedImage;

/// Images inserted together are offset by this much, in document units.
pub(crate) const DROP_OFFSET: f64 = 20.0;
/// An inserted image takes at most this share of the visible canvas.
pub(crate) const VIEWPORT_SHARE: f64 = 0.8;

/// Whether a path has an extension Designer can insert as an image.
pub(crate) fn is_image_path(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        ["png", "jpg", "jpeg"]
            .iter()
            .any(|x| e.eq_ignore_ascii_case(x))
    })
}

/// Natural pixel size, scaled down to fit the share of the viewport,
/// centered on `center` and snapped to whole units.
pub(crate) fn image_bounds(width: u32, height: u32, viewport: Rect, center: (f64, f64)) -> Rect {
    let (w, h) = (f64::from(width.max(1)), f64::from(height.max(1)));
    let limit_w = (viewport.width * VIEWPORT_SHARE).max(1.0);
    let limit_h = (viewport.height * VIEWPORT_SHARE).max(1.0);
    let scale = (limit_w / w).min(limit_h / h).min(1.0);
    let (w, h) = ((w * scale).round().max(1.0), (h * scale).round().max(1.0));
    Rect::new(
        (center.0 - w / 2.0).round(),
        (center.1 - h / 2.0).round(),
        w,
        h,
    )
}

/// The frame new images go into: the selected frame, if it can be edited.
pub(crate) fn insertion_parent(
    page: &Page,
    selection: Option<NodeId>,
) -> Option<(NodeId, Placement)> {
    let id = selection?;
    let node = page.node(id)?;
    if !matches!(node.kind, NodeKind::Frame { .. }) || !crate::inspector::editable(&page.nodes, id)
    {
        return None;
    }
    Some((id, page.placement(id)?))
}

/// One transaction that registers every image and adds a node for each,
/// offset by [`DROP_OFFSET`]. Bounds are page coordinates before the parent
/// offset is applied.
pub(crate) fn insert_operations(
    page: &Page,
    page_id: PageId,
    selection: Option<NodeId>,
    images: &[(String, ImportedImage)],
    viewport: Rect,
    center: (f64, f64),
) -> Vec<Operation> {
    // What is put out of the frame would be cut, and nobody would see it.
    let parent = insertion_parent(page, selection).filter(|(_, place)| {
        let area = Rect::new(center.0, center.1, 0.0, 0.0);
        let (at, _) = place.relative(Placement { area, angle: 0.0 });
        (0.0..=place.area.width).contains(&at.x) && (0.0..=place.area.height).contains(&at.y)
    });
    let mut operations = Vec::with_capacity(images.len() * 2);
    for (index, (name, image)) in images.iter().enumerate() {
        let offset = DROP_OFFSET * index as f64;
        let mut bounds = image_bounds(
            image.width,
            image.height,
            viewport,
            (center.0 + offset, center.1 + offset),
        );
        if let Some((_, place)) = parent {
            bounds = place
                .relative(Placement {
                    area: bounds,
                    angle: 0.0,
                })
                .0;
        }
        operations.push(image.operation.clone());
        operations.push(Operation::AddNode {
            page: page_id,
            parent: parent.map(|(id, _)| id),
            name: name.clone(),
            kind: NodeKind::Image {
                asset: image.id.clone(),
                scale_mode: ImageScaleMode::Fill,
                corner_radius: 0.0,
            },
            bounds,
            fill: None,
        });
    }
    operations
}

/// Layer name for an image file: its stem, or a generic name.
pub(crate) fn layer_name(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().chars().take(100).collect::<String>())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| crate::strings::image_name().into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use designer_core::{Color, Document, Node};

    fn png(width: u32, height: u32) -> ImportedImage {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(width, height)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        let data = bytes.into_inner();
        let (id, _) = designer_core::images::inspect(&data).unwrap();
        ImportedImage {
            operation: Operation::AddImageAsset { data },
            id,
            width,
            height,
        }
    }

    #[test]
    fn recognizes_image_extensions() {
        assert!(is_image_path(Path::new("a/b.PNG")));
        assert!(is_image_path(Path::new("c.jpeg")));
        assert!(is_image_path(Path::new("c.Jpg")));
        assert!(!is_image_path(Path::new("c.gif")));
        assert!(!is_image_path(Path::new("noext")));
        assert_eq!(layer_name(Path::new("C:/x/Foto 1.png")), "Foto 1");
    }

    #[test]
    fn large_images_fit_eighty_percent_of_the_view_and_small_ones_keep_their_size() {
        let view = Rect::new(0.0, 0.0, 1000.0, 500.0);
        let big = image_bounds(4000, 1000, view, (500.0, 250.0));
        assert_eq!((big.width, big.height), (800.0, 200.0));
        assert_eq!((big.x, big.y), (100.0, 150.0));
        let tall = image_bounds(100, 2000, view, (500.0, 250.0));
        assert_eq!((tall.width, tall.height), (20.0, 400.0));
        let small = image_bounds(30, 20, view, (10.0, 10.0));
        assert_eq!(small, Rect::new(-5.0, 0.0, 30.0, 20.0));
    }

    #[test]
    fn images_go_into_a_selected_frame_and_are_offset() {
        let mut document = Document::empty("t");
        let frame = Node {
            id: NodeId(1),
            name: "F".into(),
            kind: NodeKind::Frame {
                clips_content: true,
                corner_radius: 0.0,
            },
            bounds: Rect::new(100.0, 50.0, 400.0, 400.0),
            fill: Some(Color::rgb(255, 255, 255)),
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
            children: vec![],
        };
        document.pages[0].nodes.push(frame.into());
        document.next_node_id = 2;
        let page = document.pages[0].clone();
        let images = vec![("a".to_owned(), png(10, 10)), ("b".to_owned(), png(10, 10))];
        let view = Rect::new(0.0, 0.0, 1000.0, 1000.0);
        let ops = insert_operations(
            &page,
            page.id,
            Some(NodeId(1)),
            &images,
            view,
            (200.0, 200.0),
        );
        assert_eq!(ops.len(), 4);
        let Operation::AddNode { parent, bounds, .. } = &ops[3] else {
            panic!("expected a node");
        };
        assert_eq!(*parent, Some(NodeId(1)));
        assert_eq!(*bounds, Rect::new(115.0, 165.0, 10.0, 10.0));
        // Nor out of the frame, that would cut them.
        let ops = insert_operations(&page, page.id, Some(NodeId(1)), &images, view, (40.0, 9.0));
        assert!(matches!(&ops[1], Operation::AddNode { parent: None, .. }));
        // Without a selected frame the images are top level.
        let ops = insert_operations(&page, page.id, None, &images, view, (200.0, 200.0));
        assert!(
            matches!(&ops[1], Operation::AddNode { parent: None, bounds, .. }
            if *bounds == Rect::new(195.0, 195.0, 10.0, 10.0))
        );
        // The whole insertion is one valid transaction.
        let mut session = designer_engine::Session::new(document);
        session.apply(&ops).unwrap();
        assert_eq!(session.document().pages[0].node_count(), 3);
        session.undo();
        assert_eq!(session.document().pages[0].node_count(), 1);
        assert!(session.document().assets.is_empty());
    }
}
