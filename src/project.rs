//! Version 1 stores a bottom-to-top manifest and one straight RGBA PNG
//! per layer. Archive members are read in memory, never extracted to disk.
use crate::{
    document::{Document, Layer, layers::capacity},
    files::{Result, validate},
};
use image::{
    ImageDecoder, ImageEncoder,
    codecs::png::{PngDecoder, PngEncoder},
};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{BufReader, Read, Seek, Write},
    path::Path,
};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

#[derive(Serialize, Deserialize)]
struct Manifest {
    version: u32,
    width: u32,
    height: u32,
    active: usize,
    layers: Vec<Properties>,
}
#[derive(Serialize, Deserialize)]
struct Properties {
    name: String,
    visible: bool,
    opacity: u8,
}

pub fn is_project(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("rens"))
}

fn member(index: usize) -> String {
    format!("layers/{:04}.png", index + 1)
}

pub fn write(out: impl Write + Seek, doc: &Document) -> Result<()> {
    let mut archive = ZipWriter::new(out);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let manifest = Manifest {
        version: 1,
        width: doc.width as u32,
        height: doc.height as u32,
        active: doc.active,
        layers: doc
            .layers
            .iter()
            .map(|l| Properties {
                name: l.name.clone(),
                visible: l.visible,
                opacity: l.opacity,
            })
            .collect(),
    };
    archive.start_file("document.json", options)?;
    serde_json::to_writer_pretty(&mut archive, &manifest)?;
    for (i, layer) in doc.layers.iter().enumerate() {
        archive.start_file(member(i), options)?;
        PngEncoder::new(&mut archive).write_image(
            layer.pixels.as_flattened(),
            manifest.width,
            manifest.height,
            image::ExtendedColorType::Rgba8,
        )?;
    }
    archive.finish()?;
    Ok(())
}

pub fn open(path: &Path, limit: usize) -> Result<Document> {
    let mut archive = ZipArchive::new(BufReader::new(File::open(path)?))?;
    let header = archive.by_name("document.json")?;
    if header.size() > 1024 * 1024 {
        return Err("Project manifest is too large.".into());
    }
    let manifest: Manifest = serde_json::from_reader(header.take(1024 * 1024))?;
    if manifest.version != 1 {
        return Err("Unsupported Rensance project version.".into());
    }
    validate(manifest.width, manifest.height, limit)?;
    let (w, h) = (manifest.width as usize, manifest.height as usize);
    if manifest.active >= manifest.layers.len() || manifest.layers.len() > capacity(w, h) {
        return Err("Invalid layer count or active layer.".into());
    }
    let mut layers = Vec::new();
    for (i, props) in manifest.layers.into_iter().enumerate() {
        if props.opacity > 100 || props.name.trim().is_empty() || props.name.chars().count() > 128 {
            return Err("Invalid layer name or opacity.".into());
        }
        let entry = archive.by_name(&member(i))?;
        let mut encoded = Vec::new();
        entry
            .take((w * h * 5 + 1048576) as u64)
            .read_to_end(&mut encoded)?;
        let decoder = PngDecoder::new(std::io::Cursor::new(encoded))?;
        if decoder.dimensions() != (manifest.width, manifest.height)
            || decoder.color_type() != image::ColorType::Rgba8
        {
            return Err("Layer dimensions or pixel format do not match the project.".into());
        }
        let mut pixels = vec![[0; 4]; w * h];
        decoder.read_image(pixels.as_flattened_mut())?;
        layers.push(Layer {
            name: props.name,
            visible: props.visible,
            opacity: props.opacity,
            pixels,
        });
    }
    Ok(Document::from_layers(w, h, layers, manifest.active))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{document::layers::Action::*, files};

    #[test]
    fn bundled_example_opens() -> Result<()> {
        let doc = open(Path::new("docs/sunset.rens"), 8192)?;
        assert_eq!((doc.width, doc.height), (320, 180));
        assert_eq!(doc.layers.len(), 3);
        assert_eq!(doc.layer_name(), "Sun");
        assert_eq!(doc.sample((0, 0)), [0; 4]);
        Ok(())
    }

    #[test]
    fn round_trip_preserves_stack_and_export_only_shows_visible_pixels() -> Result<()> {
        let mut doc = Document::blank(5, 3);
        doc.action(Add);
        doc.rename("Accent 🎨");
        doc.line((0, 1), (4, 1), 1, [255, 0, 0, 255]);
        doc.opacity(50, false);
        doc.action(Add);
        doc.line((0, 1), (4, 1), 1, [0, 0, 255, 255]);
        doc.visibility(2);
        doc.select(1);
        let dir = tempfile::tempdir()?;
        let project = dir.path().join("layers.rens");
        files::save(&project, &doc)?;
        let mut restored = files::open(&project, 8192)?.document;
        assert_eq!(restored.active, 1);
        assert_eq!(restored.layers.len(), 3);
        assert!(!restored.history.modified());
        assert!(!restored.history.can_undo());
        for (a, b) in doc.layers.iter().zip(&restored.layers) {
            assert_eq!(a.pixels, b.pixels);
            assert_eq!(
                (&a.name, a.visible, a.opacity),
                (&b.name, b.visible, b.opacity)
            );
        }
        let png = dir.path().join("flat.png");
        files::save(&png, &restored)?;
        let flat = files::open(&png, 8192)?.document;
        assert_eq!(flat.layers.len(), 1);
        assert_eq!(flat.sample((1, 1)), [255, 127, 127, 255]);
        assert_eq!(flat.pixels(), doc.flattened());
        restored.visibility(2);
        assert_eq!(restored.sample((1, 1)), [0, 0, 255, 255]);
        Ok(())
    }

    #[test]
    fn bad_version_missing_layer_and_bad_index_return_errors() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("broken.rens");
        for (version, active) in [(9, 0), (1, 2), (1, 0)] {
            let mut zip = ZipWriter::new(File::create(&path)?);
            zip.start_file(
                "document.json",
                SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
            )?;
            serde_json::to_writer(
                &mut zip,
                &Manifest {
                    version,
                    width: 2,
                    height: 1,
                    active,
                    layers: vec![Properties {
                        name: "Layer".into(),
                        opacity: 100,
                        visible: true,
                    }],
                },
            )?;
            zip.finish()?;
            assert!(open(&path, 8192).is_err());
        }
        Ok(())
    }
}
