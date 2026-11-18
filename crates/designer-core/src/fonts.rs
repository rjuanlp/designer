//! Font files embedded in a document, so text renders the same on machines
//! that do not have the family installed. Glyphs are never parsed here.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::Arc;

use crate::AssetId;

/// Largest accepted font file.
pub const MAX_FONT_BYTES: usize = 16 * 1024 * 1024;
/// Most font files a document may embed.
pub const MAX_FONTS: usize = 256;
/// Longest family name.
pub const MAX_FAMILY_CHARS: usize = 200;

/// Supported font file formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontFormat {
    /// TrueType outlines (`.ttf`).
    Ttf,
    /// CFF outlines (`.otf`).
    Otf,
}

impl FontFormat {
    /// Archive extension.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Ttf => "ttf",
            Self::Otf => "otf",
        }
    }
}

/// One font file of a family. JSON holds only the metadata; the bytes are
/// stored separately in archives and shared by `Arc` between snapshots.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FontAsset {
    /// Family name the file provides, as text styles refer to it.
    pub family: String,
    /// File format.
    pub format: FontFormat,
    /// Original file bytes.
    #[serde(skip)]
    pub data: Arc<[u8]>,
}

impl PartialEq for FontAsset {
    fn eq(&self, other: &Self) -> bool {
        self.family == other.family
            && self.format == other.format
            && (Arc::ptr_eq(&self.data, &other.data) || self.data == other.data)
    }
}

/// Whether a family name is acceptable.
pub fn valid_family(family: &str) -> bool {
    !family.trim().is_empty() && family.chars().count() <= MAX_FAMILY_CHARS
}

/// Check a font file's signature and size and compute its identifier.
pub fn inspect_font(family: &str, data: &[u8]) -> Result<(AssetId, FontAsset), String> {
    if !valid_family(family) {
        return Err("font family name is empty or too long".into());
    }
    if data.len() > MAX_FONT_BYTES {
        return Err("font file exceeds 16 MiB".into());
    }
    let format = match data.get(..4) {
        Some([0, 1, 0, 0]) | Some(b"true") => FontFormat::Ttf,
        Some(b"OTTO") => FontFormat::Otf,
        _ => return Err("font must be a TrueType or OpenType file".into()),
    };
    let id = AssetId::try_from(format!("{:x}", Sha256::digest(data)))?;
    Ok((
        id,
        FontAsset {
            family: family.trim().to_owned(),
            format,
            data: Arc::from(data),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures_sizes_and_names_are_checked() {
        let mut ttf = vec![0, 1, 0, 0];
        ttf.extend_from_slice(b"rest of a font");
        let (id, font) = inspect_font(" Lobster ", &ttf).unwrap();
        assert_eq!(font.family, "Lobster");
        assert_eq!(font.format, FontFormat::Ttf);
        assert_eq!(id.to_string().len(), 64);
        assert_eq!(
            inspect_font("A", b"OTTO....").unwrap().1.format,
            FontFormat::Otf
        );
        assert!(inspect_font("A", b"\x89PNG").is_err());
        assert!(inspect_font("", &ttf).is_err());
        assert!(inspect_font(&"x".repeat(201), &ttf).is_err());
        let mut big = vec![0, 1, 0, 0];
        big.resize(MAX_FONT_BYTES + 1, 0);
        assert!(inspect_font("A", &big).is_err());
    }
}
