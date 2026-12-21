# Architecture

## Desktop shell

- `main.rs` starts the native eframe window with the glow renderer.
- `app.rs` owns transient interface state, including tool selection, colors, zoom and panel visibility.
- `icons.rs` defines the toolbox and draws its glyphs using egui primitives.
- `canvas.rs` handles viewport geometry. Fit mode follows available space. At 100% each image pixel spans one physical display pixel. The current white paper is a preview.

## Editing design for subsequent milestones

Introduce a document independent of the window and GUI library. Store dimensions, ordered 8-bit RGBA layers and an active layer. Keep zoom and scroll offsets outside the document. Use nearest-neighbor sampling at pixel-art zoom levels.

Translate pointer events at the viewport boundary into document-space stroke samples with position, foreground or background choice, and optional pressure. A missing pressure value means normal mouse input. Keep device-specific APIs out of brush algorithms so a tablet adapter can be added later.

Rasterize on the CPU. Track changed regions for texture uploads and undo. Group a pointer press through release into one undoable action. Bound history memory and test raster operations without a display.

Keep project saving separate from flattened export. A .rens project will contain a versioned JSON manifest and lossless per-layer PNGs in a ZIP archive. Export renders visible layers without changing the editable document.
