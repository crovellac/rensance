use crate::{document::Document, project};
use image::{DynamicImage, ExtendedColorType, ImageDecoder, ImageFormat, ImageReader};
use std::{
    fs::File,
    io::{BufReader, BufWriter, Write},
    path::Path,
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub const EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "tif", "tiff"];

pub fn validate(width: u32, height: u32, texture_limit: usize) -> Result<()> {
    let limit = texture_limit.min(8192);
    if width == 0
        || height == 0
        || width as usize > limit
        || height as usize > limit
        || width as u64 * height as u64 > 16 * 1024 * 1024
    {
        return Err(format!(
            "Choose dimensions from 1 to {limit} pixels per side, up to 16,777,216 pixels total."
        )
        .into());
    }
    Ok(())
}

pub fn format(path: &Path) -> Result<ImageFormat> {
    match ImageFormat::from_path(path) {
        Ok(f @ (ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Gif | ImageFormat::Tiff)) => {
            Ok(f)
        }
        _ => Err("Use a .png, .jpg, .jpeg, .gif, .tif or .tiff extension.".into()),
    }
}

pub struct Opened {
    pub document: Document,
    pub multiple: bool,
}

pub fn open(path: &Path, limit: usize) -> Result<Opened> {
    if project::is_project(path) {
        return Ok(Opened {
            document: project::open(path, limit)?,
            multiple: false,
        });
    }
    let expected = format(path)?;
    let reader = ImageReader::open(path)?.with_guessed_format()?;
    if reader.format() != Some(expected) {
        return Err("The file contents do not match its extension.".into());
    }
    let mut decoder = reader.into_decoder()?;
    let (w, h) = decoder.dimensions();
    validate(w, h, limit)?;
    let source = || File::open(path).map(BufReader::new);
    let multiple = match expected {
        ImageFormat::Tiff => tiff::decoder::Decoder::new(source()?)?.more_images(),
        ImageFormat::Gif => {
            let mut options = gif::DecodeOptions::new();
            options.skip_frame_decoding(true);
            let mut gif = options.read_info(source()?)?;
            gif.read_next_frame()?;
            gif.next_frame_info()?.is_some()
        }
        ImageFormat::Png => image::codecs::png::PngDecoder::new(source()?)?.is_apng()?,
        _ => false,
    };
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    let rgba = image.into_rgba8();
    let document = Document::from_pixels(
        rgba.width() as usize,
        rgba.height() as usize,
        rgba.pixels().map(|p| p.0).collect(),
    );
    Ok(Opened { document, multiple })
}

/// Encode beside the destination and only replace it after all writes succeed.
pub fn save(path: &Path, doc: &Document) -> Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    if project::is_project(path) {
        project::write(temp.as_file_mut(), doc)?;
    } else {
        let format = format(path)?;
        // Preserve RGB under transparent pixels when a single layer already
        // represents the complete image.
        let flattened;
        let composite =
            if doc.layers.len() == 1 && doc.layers[0].visible && doc.layers[0].opacity == 100 {
                doc.pixels()
            } else {
                flattened = doc.flattened();
                &flattened
            };
        let (w, h) = (doc.width as u32, doc.height as u32);
        {
            let mut out = BufWriter::new(temp.as_file_mut());
            let bytes = composite.as_flattened();
            match format {
                ImageFormat::Jpeg => {
                    let mut rgb = Vec::with_capacity(composite.len() * 3);
                    for p in composite {
                        let alpha = u16::from(p[3]);
                        for c in &p[..3] {
                            rgb.push((255 - ((255 - u16::from(*c)) * alpha + 127) / 255) as u8);
                        }
                    }
                    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92).encode(
                        &rgb,
                        w,
                        h,
                        ExtendedColorType::Rgb8,
                    )?;
                }
                ImageFormat::Gif => image::codecs::gif::GifEncoder::new_with_speed(&mut out, 10)
                    .encode(bytes, w, h, ExtendedColorType::Rgba8)?,
                _ => image::write_buffer_with_format(
                    &mut out,
                    bytes,
                    w,
                    h,
                    ExtendedColorType::Rgba8,
                    format,
                )?,
            }
            out.flush()?;
        }
    }
    if let Ok(meta) = path.metadata() {
        temp.as_file().set_permissions(meta.permissions())?;
    }
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_all_extensions() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let doc = Document::from_pixels(7, 3, vec![[34, 128, 201, 255]; 21]);
        for extension in EXTENSIONS {
            let path = dir.path().join(format!("test.{extension}"));
            save(&path, &doc)?;
            let opened = open(&path, 8192)?;
            assert!(!opened.multiple);
            let loaded = opened.document;
            assert_eq!((loaded.width, loaded.height), (7, 3));
            for pixel in loaded.pixels() {
                for (actual, expected) in pixel.iter().zip(doc.pixels()[0]) {
                    assert!(actual.abs_diff(expected) <= 2, "{extension} {pixel:?}");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn transparent_pixels_and_jpeg_matte() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let doc = Document::from_pixels(2, 1, vec![[0; 4]; 2]);
        for extension in ["PNG", "tiff", "gif", "jpeg"] {
            let path = dir.path().join(format!("alpha.{extension}"));
            save(&path, &doc)?;
            let loaded = open(&path, 8192)?.document;
            if extension == "jpeg" {
                assert_eq!(loaded.pixels()[0], [255; 4]);
            } else {
                assert_eq!(loaded.pixels()[0][3], 0);
            }
        }
        Ok(())
    }

    #[test]
    fn multiple_frames_and_pages_are_detected() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("frames.gif");
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(File::create(&path)?);
            for value in [12, 55] {
                encoder.encode(&[value, 0, 0, 255], 1, 1, ExtendedColorType::Rgba8)?;
            }
        }
        let opened = open(&path, 8192)?;
        assert!(opened.multiple);
        assert_eq!(opened.document.pixels()[0], [12, 0, 0, 255]);
        let path = dir.path().join("pages.tif");
        {
            let mut encoder = tiff::encoder::TiffEncoder::new(File::create(&path)?)?;
            for value in [12, 55] {
                encoder.write_image::<tiff::encoder::colortype::RGB8>(1, 1, &[value, 0, 0])?;
            }
        }
        let opened = open(&path, 8192)?;
        assert!(opened.multiple);
        assert_eq!(opened.document.pixels()[0], [12, 0, 0, 255]);
        Ok(())
    }

    #[test]
    fn malformed_input_and_failed_replace() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("bad.png");
        std::fs::write(&path, b"not an image")?;
        assert!(open(&path, 8192).is_err());
        let dest = dir.path().join("folder.png");
        std::fs::create_dir(&dest)?;
        assert!(save(&dest, &Document::blank(2, 2)).is_err());
        assert!(dest.is_dir());
        assert_eq!(dir.path().read_dir()?.count(), 2);
        assert!(validate(8192, 8192, 8192).is_err());
        assert!(validate(1025, 1, 1024).is_err());
        assert!(validate(0, 1, 8192).is_err());
        Ok(())
    }
}
