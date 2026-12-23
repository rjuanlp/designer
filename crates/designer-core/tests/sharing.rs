//! What each step of the history keeps of its own.

use designer_core::{
    AutoLayout, Color, Document, NodeId, NodeLayout, Operation, PageId, Rect, SharedNode,
    StyleSlot, benchmark, sample_document,
};

const PAGE: PageId = PageId(1);

/// The layers of a version that it does not share with another, in order.
fn own(new: &Document, old: &Document) -> Vec<u64> {
    fn walk(new: &[SharedNode], old: &Document, found: &mut Vec<u64>) {
        for node in new {
            let shared = |other: &SharedNode| node.is_same(other);
            if !any(&old.page(PAGE).unwrap().nodes, &shared) {
                found.push(node.id.0);
                walk(&node.children, old, found);
            }
        }
    }
    fn any(nodes: &[SharedNode], wanted: &impl Fn(&SharedNode) -> bool) -> bool {
        nodes
            .iter()
            .any(|node| wanted(node) || any(&node.children, wanted))
    }
    let mut found = Vec::new();
    walk(&new.page(PAGE).unwrap().nodes, old, &mut found);
    found
}

fn edit(document: &Document, operation: Operation) -> Document {
    document.transact(&[operation]).unwrap().0
}

fn fill(node: NodeId) -> Operation {
    Operation::SetFill {
        page: PAGE,
        node,
        fill: Some(Color::rgb(1, 2, 3)),
    }
}

#[test]
fn an_edit_copies_only_its_layer_and_the_ones_around_it() {
    let base = sample_document();
    let frame = &base.page(PAGE).unwrap().nodes[0];
    let holder = frame.children.iter().find(|n| !n.children.is_empty());
    let holder = holder.expect("a layer with others inside");
    let leaf = holder.children[0].id;
    let after = edit(&base, fill(leaf));
    assert_eq!(own(&after, &base), [frame.id.0, holder.id.0, leaf.0]);
    assert_eq!(own(&base, &base), []);
}

#[test]
fn layouts_styles_and_instances_do_not_copy_what_they_leave_alone() {
    let scene = benchmark::scene(400).unwrap();
    let base = scene.document;
    // A layout, a style and a page full of instances to go through.
    let frame = base.page(PAGE).unwrap().nodes[1].id;
    let base = edit(
        &base,
        Operation::SetLayout {
            page: PAGE,
            node: frame,
            layout: NodeLayout {
                auto: Some(AutoLayout::default()),
                ..Default::default()
            },
        },
    );
    let styled = base.page(PAGE).unwrap().nodes[1].children[1].id;
    let base = edit(
        &base,
        Operation::AddColorStyle {
            name: "Marca".into(),
            color: Color::rgb(9, 9, 9),
            gradient: None,
        },
    );
    let style = *base.styles.colors.keys().next().unwrap();
    let base = edit(
        &base,
        Operation::LinkStyle {
            page: PAGE,
            node: styled,
            slot: StyleSlot::Fill,
            style: Some(style),
        },
    );
    let other = base.page(PAGE).unwrap().nodes[2].clone();
    let layer = other.children[0].id;
    let after = edit(&base, fill(layer));
    assert_eq!(own(&after, &base), [other.id.0, layer.0]);
    // The place of a layer among its siblings does not matter either.
    let after = edit(
        &base,
        Operation::ReorderNode {
            page: PAGE,
            node: frame,
            index: 9,
        },
    );
    assert_eq!(own(&after, &base), []);
    let after = edit(
        &base,
        Operation::SetBounds {
            page: PAGE,
            node: other.id,
            bounds: Rect::new(5.0, 6.0, other.bounds.width, other.bounds.height),
        },
    );
    assert_eq!(own(&after, &base), [other.id.0]);
}
