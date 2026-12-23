//! What to take out of a document, and how.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{NodeId, PageId};

/// Kind of file an export makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    /// Pixels, at a scale.
    Png,
    /// Shapes, at any size.
    Svg,
    /// Sheets with shapes and letters, one after another.
    Pdf,
}

/// A page, or one of its layers, to be made into a picture.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExportOrder {
    /// The page.
    pub page: PageId,
    /// The layer to take out alone. Without it, the page with its background.
    #[serde(default)]
    pub layer: Option<NodeId>,
    /// A moment of the animation. Without it, the page as it is designed.
    #[serde(default)]
    pub time_ms: Option<u32>,
    /// Pixels for each unit of the document, in a PNG.
    #[serde(default)]
    pub scale: Option<f64>,
    /// Keep the text as text in an SVG or a PDF, instead of its outlines.
    #[serde(default)]
    pub editable_text: bool,
    /// In a PDF, the layers that are its sheets, in this order. Without them
    /// nor `layer`, each frame of the page is one, as they are read.
    #[serde(default)]
    pub sheets: Vec<NodeId>,
    /// In a PDF, put everything together in one sheet.
    #[serde(default)]
    pub one_sheet: bool,
    /// The file to write. Its extension tells the format. Without it, the
    /// answer has the PNG.
    #[serde(default)]
    pub path: Option<PathBuf>,
    /// Whether the file may take the place of another.
    #[serde(default)]
    pub overwrite: bool,
}

impl ExportOrder {
    /// The format it asks for.
    ///
    /// # Errors
    ///
    /// When the file has another extension, so that no other file can be
    /// written over.
    pub fn format(&self) -> Result<ExportFormat, String> {
        let Some(path) = &self.path else {
            return Ok(ExportFormat::Png);
        };
        let extension = path.extension().unwrap_or_default().to_ascii_lowercase();
        match extension.to_str() {
            Some("png") => Ok(ExportFormat::Png),
            Some("svg") => Ok(ExportFormat::Svg),
            Some("pdf") => Ok(ExportFormat::Pdf),
            _ => Err("the path must end in .png, .svg or .pdf".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_extension_tells_the_format() {
        let order = |path: Option<&str>| ExportOrder {
            page: PageId(1),
            layer: None,
            time_ms: None,
            scale: None,
            editable_text: false,
            sheets: Vec::new(),
            one_sheet: false,
            path: path.map(PathBuf::from),
            overwrite: false,
        };
        assert_eq!(order(None).format(), Ok(ExportFormat::Png));
        assert_eq!(order(Some("a/b.PNG")).format(), Ok(ExportFormat::Png));
        assert_eq!(order(Some("b.svg")).format(), Ok(ExportFormat::Svg));
        assert_eq!(order(Some("b.pdf")).format(), Ok(ExportFormat::Pdf));
        for wrong in ["b", "b.exe", "b.svg.dsg"] {
            assert!(order(Some(wrong)).format().is_err(), "{wrong}");
        }
    }
}
