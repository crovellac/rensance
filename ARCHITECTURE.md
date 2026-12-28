# Architecture

## Desktop shell

- `main.rs` starts the native eframe window with the glow renderer.
- `app.rs` owns transient interface state, including tool selection, colors, zoom and panel visibility.
- `icons.rs` defines the toolbox and draws its glyphs using egui primitives.
- `canvas.rs` handles viewport geometry. Fit mode follows available space. At 100% each image pixel spans one physical display pixel.
- `document.rs` stores ordered 8-bit RGBA layers and an active index. The starting Background layer is transparent. The CPU rasterizer interpolates pointer samples with Bresenham lines and clips circular stamps at the document edges. Erasing writes transparent pixels. The display draws a repeating checkerboard behind the composited image.
- `painting.rs` maps mouse events to document coordinates and tool colors. Each frame uploads the bounding rectangle of modified pixels to a persistent texture. Magnification uses nearest-neighbor sampling.

## Drawing tools

- `document/tools.rs` generates horizontal pixel runs for lines, rectangles and ellipses. The viewport previews these runs as a mesh on an opaque top layer or composites them into the display buffer at the active layer’s position. Release writes the same geometry to the active layer. Escape drops the preview without touching history.
- The brush blends feathered round stamps in straight RGBA. Spray uses random points inside a disk, with movement interpolation and timed repaint requests for stationary input.
- Flood fill visits horizontal runs of four-connected pixels. A visited mask prevents loops when the replacement color falls within tolerance. The dropper samples the visible composite, excluding the checkerboard.

## Selections

- `document/selection.rs` stores a mask as half-open horizontal runs relative to a tight bounding box. The shape tools supply rectangle and ellipse geometry. Freehand paths close on release. Scanline intersections paired by the even-odd rule and Bresenham boundary pixels produce the same row representation. Inversion takes the complement of each row. Paint operations test the mask, and flood fill treats its boundary as a barrier.
- `painting/marquee.rs` draws animated edges and composites a move preview from the original pixels. Release records an undoable move. The active selection retains the source cutout and a copy of the background underneath its latest placement. Further moves restore that background before sampling the next destination, including overlapping areas. Escape during a drag restores the previous display. Deselecting drops both buffers.
- `app/clipboard.rs` keeps an arboard clipboard owner alive on Linux. Clipboard images use straight RGBA. Cut clears pixels after a successful write. Ordinary paste previews a floating patch on the active layer until placement. Cancel discards the patch and reverses any provisional enlargement. Paste as Layer and Open as Layer insert a layer directly above the active one. Crop and paste with expansion swap complete layer stacks and dimensions as a single undoable change.
- The selection mask is transient. Replacing a document or stepping through history clears it. Clipboard contents and masks are excluded from project files.

## Layers and projects

- `document/layers.rs` composites visible layers bottom to top with straight-alpha source-over and integer opacity percentages. Merge down and flatten create new RGBA layers. Export uses the visible composite and preserves the editable stack.
- `app/layers.rs` presents the stack in reverse order. Preview textures use sampled layer pixels. The allocation policy allows up to 128 layers, subject to a combined 256 MiB of uncompressed pixel storage.
- `project.rs` stores a version 1 ZIP archive. The UTF-8 manifest `document.json` records version, width, height, zero-based active index and a bottom-to-top array of layer names, visibility flags and opacity values. Entries `layers/0001.png`, `layers/0002.png` and so on contain full-size 8-bit RGBA images. ZIP uses stored members because PNG already compresses the pixels. Loading validates the manifest, capacity, dimensions and pixel format before replacing the current document. History and viewport settings are session state.

## Files and history

- `app/commands.rs` routes menu actions and keyboard shortcuts. Destructive actions wait for a save, discard or cancellation. The active document changes only after a successful load or confirmed creation.
- `files.rs` checks dimensions and frame counts, applies image orientation and decodes to RGBA8. Encoding uses a temporary file in the destination directory, flushed and synced before replacement.
- `history.rs` records the original value of each changed pixel once per stroke. Undo and redo swap those values with the document pixels. A new stroke clears redo. Unique revision IDs track the saved state across branches. Layer edits store reversible property changes, position swaps or replaced ranges. Pixel edits retain their target layer index. The undo queue targets 128 MiB of pixel and layer data and at most 1000 actions. The newest action stays undoable even if it alone exceeds that budget. Redo, in-progress edits and bookkeeping require additional memory.

## Captions

- `document/margins.rs` copies the overlapping rows into a new buffer and records one reversible canvas change. Exact sizing chooses the changing edge on each axis. The corner grip changes the right and bottom edges. Both add transparent pixels. The grip uses the original display scale until release. Only Extend canvas adds white margins. It writes white pixels on the lowest fully opaque visible layer and transparent elsewhere. If no such layer exists, a new bottom layer supplies only the white margins.
- `app/text.rs` owns the draft, font controls and placement. A worker discovers installed fonts on first use. The bundled Ubuntu face is available during discovery. The editor keeps layer controls disabled until the draft ends.
- `caption.rs` shapes multiline text with cosmic-text and rasterizes a clipped coverage mask with Swash at document resolution. Geometry or text changes rebuild the mask. Color changes reuse it. Preview recomposites the active layer with the mask into the display buffer. Applying writes the same coverage through the selection-aware pixel history path. Projects and exports only need raster pixels.

## Image transforms

`document/transform.rs` checks texture dimensions and aggregate layer storage before allocating any output. Index mappings implement quarter turns, flips and nearest-neighbor scaling. Smooth resize samples four neighbors in premultiplied alpha and returns straight RGBA. Each operation swaps the entire stack with one reversible canvas history entry.

## Desktop state and recovery

- `app/desktop.rs` loads user settings only for native startup. Tests can construct the editor without touching the user's data directory. Theme, sampling and recovery interval persist in an atomically replaced JSON file.
- `session.rs` uses numbered recovery slots and OS file locks to separate concurrent processes. An unlocked snapshot triggers the restore prompt. Restored documents start with a fresh history marked unsaved and no source path.
- When committed revisions change, the editor periodically copies the stack without history and passes that copy to a background writer. This can temporarily require one extra stack of pixel memory. Only one write runs per window. It uses the regular atomic project save path. Cleanup waits for any in-flight write before removing a snapshot so a stale write cannot replace a later document.
- `scripts/package.py` bundles the release executable, documentation, sample and license. The package workflow builds on each host OS and retains the artifacts for inspection.

## Future work

A tablet adapter can translate pressure into a diameter for each stroke segment before rasterization. Keep device APIs out of the document.
