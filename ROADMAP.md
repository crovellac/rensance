# Rensance roadmap

Rensance is a desktop editor for quick annotations, captions and pixel art. Keep common tasks visible in a compact, two-column toolbox.

1. **Desktop shell (complete)** — resizable window, menus, square tool buttons, palette, white canvas preview and desktop build checks.
2. **Painting (complete)** — introduced the layered document with one white layer, pencil, eraser, continuous strokes, adjustable sizes and pixel-aligned zoom. Tested a 1 px diagonal at 800% zoom.
3. **Files and history (complete)** — new, open, save, export, undo, redo and unsaved changes prompts. Support PNG, JPEG, single-image TIFF and static GIF. Warn before discarding frames or pages. Animated GIF editing is out of scope.
4. **Drawing tools (complete)** — lines, outlined and filled shapes, brush, spray, flood fill and eyedropper. Verified a red ellipse on a JPEG and a lossless PNG export.
5. **Layers (complete)** — add, remove, reorder, rename, hide, duplicate, merge and adjust opacity. Save editable projects as versioned .rens archives.
6. **Selections (complete)** — rectangular and elliptical masks, move, cut, copy, paste, crop and invert.
7. **Captions (complete)** — extend the canvas with a white margin without scaling the picture. Preview system-font text and rasterize on commit.
8. **Release (implemented)** — resize, rotate, flip, shortcuts, preferences, recovery, performance checks and desktop packaging.

Automated regression checks cover opening a JPEG, circling a detail in red and exporting a PNG, plus adding a caption above a picture without changing the original pixels. Before distributing a public release, test each packaged build on its target desktop.
