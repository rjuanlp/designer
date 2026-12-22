//! Page operations through the public transaction API.

use designer_core::{
    Color, CommandError, Document, MAX_PAGES, ModelError, NodeKind, Operation, PageId, Rect,
};

fn add(name: &str) -> Operation {
    Operation::AddPage {
        name: name.into(),
        background: None,
    }
}

#[test]
fn pages_are_added_renamed_and_deleted() {
    let document = Document::empty("doc");
    let (next, affected) = document
        .transact(&[
            add("Tienda"),
            Operation::AddPage {
                name: "Carrito".into(),
                background: Some(Color::rgb(1, 2, 3)),
            },
            Operation::RenamePage {
                page: PageId(2),
                name: "Inicio".into(),
            },
            // The new page takes nodes in the same transaction.
            Operation::AddNode {
                page: PageId(3),
                parent: None,
                name: "r".into(),
                kind: NodeKind::Ellipse,
                bounds: Rect::new(0.0, 0.0, 10.0, 10.0),
                fill: None,
            },
        ])
        .expect("valid");
    assert_eq!(affected.len(), 1);
    let names: Vec<_> = next.pages.iter().map(|p| (p.id.0, &p.name[..])).collect();
    assert_eq!(names, [(1, "1"), (2, "Inicio"), (3, "Carrito")]);
    assert_eq!(next.pages[1].background, document.pages[0].background);
    assert_eq!(next.pages[2].background, Color::rgb(1, 2, 3));

    let (next, _) = next
        .transact(&[Operation::DeletePage { page: PageId(2) }, add("Nueva")])
        .expect("valid");
    let ids: Vec<_> = next.pages.iter().map(|p| p.id.0).collect();
    assert_eq!(ids, [1, 3, 4]);
}

#[test]
fn page_operations_reject_what_would_break_the_document() {
    let mut document = Document::empty("doc");
    assert_eq!(
        document
            .transact(&[Operation::DeletePage { page: PageId(1) }])
            .unwrap_err(),
        CommandError::Invalid(ModelError::NoPages)
    );
    for operation in [
        Operation::DeletePage { page: PageId(9) },
        Operation::RenamePage {
            page: PageId(9),
            name: "x".into(),
        },
    ] {
        assert_eq!(
            document.transact(&[operation]).unwrap_err(),
            CommandError::UnknownPage(PageId(9))
        );
    }
    for _ in 1..MAX_PAGES {
        document = document.transact(&[add("p")]).expect("below the limit").0;
    }
    assert_eq!(
        document.transact(&[add("p")]).unwrap_err(),
        CommandError::TooManyPages
    );
}
