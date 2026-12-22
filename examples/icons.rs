//! Regenerate the platform assets after exporting assets/icon.png.
use image::{
    ExtendedColorType, ImageEncoder,
    codecs::{
        ico::{IcoEncoder, IcoFrame},
        png::PngEncoder,
    },
    imageops::{FilterType, resize},
};
use std::{fs, path::Path};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = image::open("assets/icon.png")?.into_rgba8();
    assert_eq!(source.width(), source.height(), "Use square artwork");
    let output = Path::new("assets/generated");
    fs::create_dir_all(output)?;
    let mut windows = Vec::new();
    let mut mac = b"icns\0\0\0\0".to_vec();
    for size in [16, 24, 32, 48, 64, 128, 256, 512, 1024] {
        let filter = if size < source.width() {
            FilterType::Triangle
        } else {
            FilterType::Nearest
        };
        let pixels = resize(&source, size, size, filter);
        let mut png = Vec::new();
        PngEncoder::new(&mut png).write_image(&pixels, size, size, ExtendedColorType::Rgba8)?;
        if size <= 512 {
            fs::write(output.join(format!("{size}.png")), &png)?;
        }
        if size <= 256 {
            windows.push(IcoFrame::with_encoded(
                png.clone(),
                size,
                size,
                ExtendedColorType::Rgba8,
            )?);
        }
        // ICNS records have a four-byte type and big-endian length including the header.
        let types: &[&[u8; 4]] = match size {
            16 => &[b"icp4"],
            32 => &[b"icp5", b"ic11"],
            64 => &[b"icp6", b"ic12"],
            128 => &[b"ic07"],
            256 => &[b"ic08", b"ic13"],
            512 => &[b"ic09", b"ic14"],
            1024 => &[b"ic10"],
            _ => &[],
        };
        for &kind in types {
            mac.extend(kind);
            mac.extend((png.len() as u32 + 8).to_be_bytes());
            mac.extend(&png);
        }
    }
    let length = mac.len() as u32;
    mac[4..8].copy_from_slice(&length.to_be_bytes());
    fs::write(output.join("Rensance.icns"), mac)?;
    IcoEncoder::new(fs::File::create(output.join("Rensance.ico"))?).encode_images(&windows)?;
    Ok(())
}
