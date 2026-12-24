//! Bounded image file import for UI hosts.
use designer_core::{AssetId, MAX_IMAGE_BYTES, Operation};
use std::{
    io::{self, Read},
    path::Path,
};
/// Prepared registration operation and intrinsic pixel dimensions.
#[derive(Debug)]
pub struct ImportedImage {
    /// Operation to include in the node creation transaction.
    pub operation: Operation,
    /// Content identifier for the new image node.
    pub id: AssetId,
    /// Pixel width.
    pub width: u32,
    /// Pixel height.
    pub height: u32,
}
/// Read a PNG/JPEG with a strict encoded-byte limit, without decoding pixels.
pub fn import_image_file(path: &Path) -> io::Result<ImportedImage> {
    let file = std::fs::File::open(path)?;
    if file.metadata()?.len() > MAX_IMAGE_BYTES as u64 {
        return Err(io::Error::other("image exceeds 64 MiB"));
    }
    let mut data = Vec::new();
    file.take(MAX_IMAGE_BYTES as u64 + 1)
        .read_to_end(&mut data)?;
    import_image_data(data)
}
/// Prepare a PNG/JPEG that is already in memory.
pub fn import_image_data(data: Vec<u8>) -> io::Result<ImportedImage> {
    if data.len() > MAX_IMAGE_BYTES {
        return Err(io::Error::other("image exceeds 64 MiB"));
    }
    let (id, asset) = designer_core::images::inspect(&data).map_err(io::Error::other)?;
    Ok(ImportedImage {
        operation: Operation::AddImageAsset { data },
        id,
        width: asset.width,
        height: asset.height,
    })
}
