use crate::{document::selection::Patch, files};
use arboard::{Clipboard, ImageData};

/// Keep the native clipboard owner alive between commands (required on X11).
#[derive(Default)]
pub(super) struct Images(Option<Clipboard>);

impl Images {
    fn native(&mut self) -> Result<&mut Clipboard, arboard::Error> {
        if self.0.is_none() {
            self.0 = Some(Clipboard::new()?);
        }
        Ok(self.0.as_mut().unwrap())
    }
    pub fn write(&mut self, patch: Patch) -> files::Result<()> {
        self.native()?.set_image(ImageData {
            width: patch.width,
            height: patch.height,
            bytes: patch.pixels.into_flattened().into(),
        })?;
        Ok(())
    }
    pub fn read(&mut self, limit: usize) -> files::Result<Patch> {
        let image = self.native()?.get_image()?;
        decode(image, limit)
    }
}

fn decode(image: ImageData<'_>, limit: usize) -> files::Result<Patch> {
    let ImageData {
        width,
        height,
        bytes,
    } = image;
    files::validate(width.try_into()?, height.try_into()?, limit)?;
    if bytes.len() != width * height * 4 {
        return Err("Invalid clipboard image length.".into());
    }
    Ok(Patch {
        width,
        height,
        pixels: bytes.as_chunks::<4>().0.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed_or_oversize_clipboard_is_rejected() {
        for width in [1, 0, 8193] {
            assert!(
                decode(
                    ImageData {
                        width,
                        height: 1,
                        bytes: vec![0; 3].into()
                    },
                    8192
                )
                .is_err()
            );
        }
    }

    #[test]
    #[ignore = "writes the system clipboard, run only on an isolated display"]
    fn native_clipboard_round_trip() {
        let mut writer = Images::default();
        let mut reader = Images::default();
        let pixels = vec![
            [255, 0, 0, 255],
            [0; 4],
            [10, 30, 70, 128],
            [0, 255, 0, 255],
        ];
        writer
            .write(Patch {
                width: 2,
                height: 2,
                pixels: pixels.clone(),
            })
            .unwrap();
        let patch = reader.read(8192).unwrap();
        assert_eq!((patch.width, patch.height), (2, 2));
        assert_eq!(patch.pixels, pixels);
    }
}
