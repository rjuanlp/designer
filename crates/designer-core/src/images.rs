//! Bounded image headers and content-addressed assets; never decodes pixels.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::Arc;

/// Maximum encoded size of one image.
pub const MAX_IMAGE_BYTES: usize = 64 * 1024 * 1024;
/// Maximum pixel dimension.
pub const MAX_IMAGE_SIDE: u32 = 8192;
/// Maximum assets in a document.
pub const MAX_ASSETS: usize = 1024;
/// Lowercase SHA-256 of encoded file bytes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct AssetId(String);
impl<'de> Deserialize<'de> for AssetId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .try_into()
            .map_err(serde::de::Error::custom)
    }
}
impl TryFrom<String> for AssetId {
    type Error = String;
    fn try_from(value: String) -> Result<Self, String> {
        if value.len() == 64
            && value
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        {
            Ok(Self(value))
        } else {
            Err("asset id must be 64 lowercase hexadecimal characters".into())
        }
    }
}
impl From<AssetId> for String {
    fn from(id: AssetId) -> Self {
        id.0
    }
}
impl std::fmt::Display for AssetId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}
/// Supported encoded formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageFormat {
    /// PNG file.
    Png,
    /// JPEG file.
    Jpeg,
}
impl ImageFormat {
    /// Archive extension.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
        }
    }
}
/// Image placement within node bounds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageScaleMode {
    /// Cover the bounds.
    #[default]
    Fill,
    /// Contain the entire image.
    Fit,
    /// Stretch to both dimensions.
    Stretch,
}
/// Metadata and shared encoded bytes. JSON contains only metadata.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImageAsset {
    /// Encoded format.
    pub format: ImageFormat,
    /// Pixel width.
    pub width: u32,
    /// Pixel height.
    pub height: u32,
    /// Original file bytes, stored separately in archives.
    #[serde(skip)]
    pub data: Arc<[u8]>,
}
impl PartialEq for ImageAsset {
    fn eq(&self, other: &Self) -> bool {
        self.format == other.format
            && self.width == other.width
            && self.height == other.height
            && (Arc::ptr_eq(&self.data, &other.data) || self.data == other.data)
    }
}
/// Validate an encoded image header and compute its content identifier.
pub fn inspect(data: &[u8]) -> Result<(AssetId, ImageAsset), String> {
    if data.len() > MAX_IMAGE_BYTES {
        return Err("image exceeds 64 MiB".into());
    }
    let format = if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        ImageFormat::Png
    } else if data.starts_with(&[0xff, 0xd8, 0xff]) {
        ImageFormat::Jpeg
    } else {
        return Err("image must be PNG or JPEG".into());
    };
    let size = imagesize::blob_size(data).map_err(|e| format!("invalid image header: {e}"))?;
    if size.width == 0
        || size.height == 0
        || size.width > MAX_IMAGE_SIDE as usize
        || size.height > MAX_IMAGE_SIDE as usize
    {
        return Err("image dimensions must be 1 through 8192".into());
    }
    let id = AssetId(format!("{:x}", Sha256::digest(data)));
    Ok((
        id,
        ImageAsset {
            format,
            width: size.width as u32,
            height: size.height as u32,
            data: Arc::from(data),
        },
    ))
}
pub(crate) mod base64_bytes {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(bytes))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(deserializer)?;
        if text.len() > super::MAX_IMAGE_BYTES.div_ceil(3) * 4 {
            return Err(serde::de::Error::custom("image exceeds 64 MiB"));
        }
        STANDARD.decode(text).map_err(serde::de::Error::custom)
    }
}
pub(crate) mod base64_fonts {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(bytes))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(deserializer)?;
        if text.len() > crate::MAX_FONT_BYTES.div_ceil(3) * 4 {
            return Err(serde::de::Error::custom("font exceeds 16 MiB"));
        }
        STANDARD.decode(text).map_err(serde::de::Error::custom)
    }
}
