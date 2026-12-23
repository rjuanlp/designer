//! Delivers what was made from a document: to a file, or in the answer.

use std::path::Path;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use designer_core::ExportOrder;
use serde_json::{Value, json};

/// A picture made from a document.
pub struct Made {
    /// The file.
    pub bytes: Vec<u8>,
    /// Width and height, in pixels or in units of the document.
    pub size: (u32, u32),
    /// Pixels for each unit of the document.
    pub scale: f64,
    /// Sheets of a PDF.
    pub sheets: Option<usize>,
    /// What it could not have just as it is on the canvas.
    pub notes: Vec<String>,
}

/// Write a file whole, or leave what there was.
///
/// # Errors
///
/// When the folder does not let it, or another file has the name and
/// `overwrite` does not say it can go.
pub fn write(path: &Path, bytes: &[u8], overwrite: bool) -> Result<(), String> {
    if !overwrite && path.exists() {
        return Err(format!("{} already exists", path.display()));
    }
    crate::dsg::write_atomic(path, bytes)
        .map_err(|error| format!("write {}: {error}", path.display()))
}

/// Deliver a picture as its order asked, and tell how it is.
///
/// # Errors
///
/// When the file cannot be written.
pub fn deliver(order: &ExportOrder, made: &Made) -> Result<Value, String> {
    let mut answer = json!({
        "width": made.size.0,
        "height": made.size.1,
        "scale": made.scale,
        "notes": made.notes,
    });
    if let Some(sheets) = made.sheets {
        answer["sheets"] = sheets.into();
    }
    match &order.path {
        Some(path) => {
            write(path, &made.bytes, order.overwrite)?;
            answer["path"] = path.to_string_lossy().into();
        }
        None => answer["png"] = STANDARD.encode(&made.bytes).into(),
    }
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use designer_core::PageId;

    #[test]
    fn a_file_is_only_replaced_when_it_was_asked() {
        let folder = std::env::temp_dir().join(format!("designer-export-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        let made = |bytes: &[u8]| Made {
            bytes: bytes.to_vec(),
            size: (2, 1),
            scale: 2.0,
            sheets: None,
            notes: vec!["note".into()],
        };
        let mut order = ExportOrder {
            page: PageId(1),
            layer: None,
            time_ms: None,
            scale: None,
            editable_text: false,
            sheets: Vec::new(),
            one_sheet: false,
            path: Some(folder.join("a.png")),
            overwrite: false,
        };
        let answer = deliver(&order, &made(b"one")).expect("written");
        assert_eq!(
            (&answer["width"], &answer["notes"][0]),
            (&json!(2), &json!("note"))
        );
        assert!(answer.get("png").is_none());
        assert!(deliver(&order, &made(b"two")).is_err());
        assert_eq!(std::fs::read(folder.join("a.png")).expect("read"), b"one");
        order.overwrite = true;
        deliver(&order, &made(b"two")).expect("replaced");
        assert_eq!(std::fs::read(folder.join("a.png")).expect("read"), b"two");
        order.path = None;
        let answer = deliver(&order, &made(b"abc")).expect("in the answer");
        assert_eq!(answer["png"], "YWJj");
        std::fs::remove_dir_all(folder).expect("clean");
    }
}
