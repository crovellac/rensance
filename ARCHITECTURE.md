# Architecture

## Desktop shell

- `main.rs` starts the native eframe window with the glow renderer.
- `app.rs` owns transient interface state, including tool selection, colors, zoom and panel visibility.
- `icons.rs` defines the toolbox and draws its glyphs using egui primitives.
- `canvas.rs` handles viewport geometry. Fit mode follows available space. At 100% each image pixel spans one physical display pixel.

- `document.rs` stores ordered 8-bit RGBA layers and an active index. The starting Background layer is white. The CPU rasterizer interpolates pointer samples with Bresenham lines and clips circular stamps at the document edges. Erasing writes transparent pixels. Compositing uses a white display backing.
- `painting.rs` maps mouse events to document coordinates and tool colors. Each frame uploads the bounding rectangle of modified pixels to a persistent texture. Magnification uses nearest-neighbor sampling.

## Future work

A tablet adapter can translate pressure into a diameter for each stroke segment before rasterization. Keep device APIs out of the document. For undo, group all samples from press through release into one action and retain original pixels within a history memory budget.

Keep project saving separate from flattened export. A .rens project will contain a versioned JSON manifest and lossless per-layer PNGs in a ZIP archive. Export renders visible layers without changing the editable document.
