//! Regenerates `assets/logo.ico` from the logo:
//! `cargo run -p designer --example app_icon`.

use std::path::Path;

use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg::{Options, Tree},
};

/// Sizes Windows picks from.
const SIZES: [u32; 7] = [16, 20, 24, 32, 48, 64, 256];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let logo = Tree::from_data(
        &std::fs::read(assets.join("logo.svg"))?,
        &Options::default(),
    )?;
    let mut images = Vec::new();
    for size in SIZES {
        let scale = size as f32 / logo.size().width();
        let mut pixels = Pixmap::new(size, size).ok_or("invalid icon size")?;
        resvg::render(
            &logo,
            Transform::from_scale(scale, scale),
            &mut pixels.as_mut(),
        );
        images.push((size, pixels.encode_png()?));
    }

    // ICO: a header, one 16-byte entry per image, then the PNG files.
    let mut file = Vec::new();
    for value in [0u16, 1, images.len() as u16] {
        file.extend(value.to_le_bytes());
    }
    let mut offset = 6 + 16 * images.len() as u32;
    for (size, png) in &images {
        let side = u8::try_from(*size).unwrap_or(0); // 0 means 256.
        file.extend([side, side, 0, 0]);
        file.extend(1u16.to_le_bytes());
        file.extend(32u16.to_le_bytes());
        file.extend((png.len() as u32).to_le_bytes());
        file.extend(offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for (_, png) in &images {
        file.extend(png);
    }
    std::fs::write(assets.join("logo.ico"), file)?;
    Ok(())
}
