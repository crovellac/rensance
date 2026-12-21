//! Shape system fonts at document resolution, independently of UI zoom.
use crate::document::{Document, Pixel, Point, Region, layers::over};
use cosmic_text::{
    Align, Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, Style, SwashCache, Weight,
    Wrap,
};

pub struct Fonts {
    system: FontSystem,
    pub families: Vec<String>,
}

impl Fonts {
    pub fn new(system_fonts: bool) -> Self {
        let mut db = cosmic_text::fontdb::Database::new();
        let defaults = eframe::egui::FontDefinitions::default();
        db.load_font_data(defaults.font_data["Ubuntu-Light"].font.to_vec());
        let fallback = db.faces().next().unwrap().families[0].0.clone();
        if system_fonts {
            db.load_system_fonts();
        }
        db.set_sans_serif_family(&fallback);
        let system = FontSystem::new_with_locale_and_db(
            sys_locale::get_locale().unwrap_or_else(|| "en-US".into()),
            db,
        );
        let mut families: Vec<_> = system
            .db()
            .faces()
            .filter_map(|f| f.families.first().map(|(name, _)| name.clone()))
            .collect();
        families.sort_by_cached_key(|f| f.to_lowercase());
        families.dedup();
        Self { system, families }
    }
}

pub struct StyleOptions {
    pub family: String,
    pub size: u16,
    pub bold: bool,
    pub italic: bool,
    pub align: Align,
}

impl Default for StyleOptions {
    fn default() -> Self {
        Self {
            family: String::new(),
            size: 48,
            bold: false,
            italic: false,
            align: Align::Left,
        }
    }
}

pub struct Caption {
    pub bounds: Region,
    mask: Vec<u8>,
    pub color: Pixel,
}

impl Fonts {
    pub fn rasterize(
        &mut self,
        style: &StyleOptions,
        text: &str,
        origin: Point,
        color: Pixel,
        doc: &Document,
    ) -> Caption {
        let px = style.size as f32;
        let fs = &mut self.system;
        let mut buffer = Buffer::new(fs, Metrics::new(px, px * 1.2));
        let attrs = Attrs::new()
            .family(if style.family.is_empty() {
                Family::SansSerif
            } else {
                Family::Name(&style.family)
            })
            .weight(if style.bold {
                Weight::BOLD
            } else {
                Weight::NORMAL
            })
            .style(if style.italic {
                Style::Italic
            } else {
                Style::Normal
            });
        let (x, y) = (origin.0 as usize, origin.1 as usize);
        let height = doc.height - y;
        buffer.set_wrap(fs, Wrap::None);
        buffer.set_size(fs, None, Some(height as f32));
        buffer.set_text(fs, text, &attrs, Shaping::Advanced);
        let width = buffer
            .layout_runs()
            .map(|r| r.line_w)
            .fold(0., f32::max)
            .ceil();
        for line in &mut buffer.lines {
            line.set_align(Some(style.align));
        }
        buffer.set_size(fs, Some(width.max(1.)), Some(height as f32));
        buffer.shape_until_scroll(fs, false);
        // Leave room for overhangs. Clip allocation to the canvas even for long pasted lines.
        let pad = style.size as usize;
        let left = x.saturating_sub(pad);
        let top = y.saturating_sub(pad);
        let right = (x + width as usize + pad).min(doc.width);
        let bottom = (y + (buffer.layout_runs().count() as f32 * px * 1.2).ceil() as usize + pad)
            .min(doc.height);
        let stride = right - left;
        let mut mask = vec![0u8; stride * (bottom - top)];
        buffer.draw(
            fs,
            &mut SwashCache::new(),
            Color::rgb(0, 0, 0),
            |dx, dy, _, _, ink| {
                let col = (x as i32 + dx) as usize;
                let row = (y as i32 + dy) as usize;
                if (left..right).contains(&col) && (top..bottom).contains(&row) {
                    let a = &mut mask[(row - top) * stride + col - left];
                    *a += ((255 - *a as u16) * ink.a() as u16 / 255) as u8;
                }
            },
        );
        Caption {
            bounds: Region {
                min: [left, top],
                max: [right - 1, bottom - 1],
            },
            mask,
            color,
        }
    }
}

impl Caption {
    pub fn preview(&self, doc: &Document, region: &Region, bytes: &mut [u8]) {
        let [w, _] = region.size();
        self.each(|x, y, src| {
            if x < region.min[0]
                || y < region.min[1]
                || x > region.max[0]
                || y > region.max[1]
                || !doc.selected(x, y)
            {
                return;
            }
            let offset = ((y - region.min[1]) * w + x - region.min[0]) * 4;
            let i = y * doc.width + x;
            bytes[offset..offset + 4]
                .copy_from_slice(&doc.preview_pixel(i, over(doc.pixels()[i], src, 100)));
        });
    }

    pub fn each(&self, mut pixel: impl FnMut(usize, usize, Pixel)) {
        let stride = self.bounds.size()[0];
        for (i, &a) in self.mask.iter().enumerate() {
            if a > 0 {
                let mut src = self.color;
                src[3] = a;
                pixel(
                    self.bounds.min[0] + i % stride,
                    self.bounds.min[1] + i / stride,
                    src,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Layer, selection::Selection};

    #[test]
    fn preview_matches_selected_translucent_layer_and_one_undo() {
        let mut doc = Document::blank(200, 110);
        doc.layers[0].opacity = 65;
        doc.layers.push(Layer::new(
            "Overlay".into(),
            vec![[0, 40, 80, 50]; 200 * 110],
        ));
        doc.selection = Some(Selection::shape((0, 0), (37, 109), false));
        let before = doc.flattened();
        let mut fonts = Fonts::new(false);
        let caption = fonts.rasterize(
            &StyleOptions::default(),
            "Hello\nHi",
            (0, 0),
            [255, 0, 0, 255],
            &doc,
        );
        let (region, mut bytes) = doc.take_update().unwrap();
        caption.preview(&doc, &region, &mut bytes);
        assert!(!doc.history.modified());
        assert_eq!(before, doc.flattened());
        doc.apply_caption(&caption);
        let result = doc.flattened();
        assert_eq!(result.as_flattened(), bytes);
        assert_ne!(result[..200 * 55], before[..200 * 55]);
        assert_ne!(result[200 * 55..], before[200 * 55..]);
        for row in doc.pixels().as_chunks::<200>().0 {
            assert!(row[38..].iter().all(|p| *p == [255; 4]));
        }
        doc.step(false);
        assert_eq!(doc.flattened(), before);
        doc.step(true);
        assert_eq!(doc.flattened(), result);
    }

    #[test]
    fn shorter_line_aligns_with_longest_and_edges_clip() {
        let mut fonts = Fonts::new(false);
        let doc = Document::blank(300, 130);
        let starts = [Align::Left, Align::Center, Align::Right].map(|align| {
            let style = StyleOptions {
                align,
                ..Default::default()
            };
            let caption = fonts.rasterize(&style, "Hello\nI", (0, 0), [0; 4], &doc);
            let mut start = 300;
            caption.each(|x, y, _| {
                if y > 60 {
                    start = start.min(x);
                }
            });
            start
        });
        assert!(
            starts[0] < starts[1] && starts[1] < starts[2] && starts[2] < 300,
            "{starts:?}"
        );
        let clipped = fonts.rasterize(&StyleOptions::default(), "X", (299, 129), [0; 4], &doc);
        assert_eq!(clipped.bounds.max, [299, 129]);
    }
}
