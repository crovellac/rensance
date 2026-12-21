# Architecture

## Desktop shell

- `main.rs` starts the native eframe window with the glow renderer.
- `app.rs` owns transient interface state, including tool selection, colors, zoom and panel visibility.
- `icons.rs` defines the toolbox and draws its glyphs using egui primitives.
- `canvas.rs` handles viewport geometry. Fit mode follows available space. At 100% each image pixel spans one physical display pixel.
- `document.rs` stores ordered 8-bit RGBA layers and an active index. The starting Background layer is white. The CPU rasterizer interpolates pointer samples with Bresenham lines and clips circular stamps at the document edges. Erasing writes transparent pixels. Compositing uses a white display backing.
- `painting.rs` maps mouse events to document coordinates and tool colors. Each frame uploads the bounding rectangle of modified pixels to a persistent texture. Magnification uses nearest-neighbor sampling.

## Drawing tools

- `document/tools.rs` generates horizontal pixel runs for lines, rectangles and ellipses. The viewport draws these runs as a temporary mesh while dragging. Release writes the same geometry to the active layer. Escape drops the preview without touching history.
- The brush blends feathered round stamps in straight RGBA. Spray uses random points inside a disk, with movement interpolation and timed repaint requests for stationary input.
- Flood fill visits horizontal runs of four-connected pixels. A visited mask prevents loops when the replacement color falls within tolerance. The dropper samples the visible composite, including the white backing.

## Files and history

- `app/commands.rs` routes menu actions and keyboard shortcuts. Destructive actions wait for a save, discard or cancellation. The active document changes only after a successful load or confirmed creation.
- `files.rs` checks dimensions and frame counts, applies image orientation and decodes to RGBA8. Encoding uses a temporary file in the destination directory, flushed and synced before replacement. The current document has one editable layer. Layered projects and flattened export will need separate encoders when layer controls arrive.
- `history.rs` records the original value of each changed pixel once per stroke. Undo and redo swap those values with the document pixels. A new stroke clears redo. Unique revision IDs track the saved state across branches. Committed history retains at most 1000 strokes and 128 MiB of pixel records, excluding bookkeeping and the active stroke.

## Future work

A tablet adapter can translate pressure into a diameter for each stroke segment before rasterization. Keep device APIs out of the document.

Keep project saving separate from flattened export. A .rens project will contain a versioned JSON manifest and lossless per-layer PNGs in a ZIP archive. Export renders visible layers without changing the editable document.
