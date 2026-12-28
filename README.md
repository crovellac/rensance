# Rensance

A Rust desktop raster editor for quick annotations, captions and pixel art on Linux, Windows and macOS.

![Rensance desktop preview in light mode](docs/preview.png)

## Run

Install [stable Rust](https://rustup.rs/) and a native linker. On Ubuntu, install `build-essential` and `pkg-config`. The app needs a graphical desktop with OpenGL support.

```sh
cargo run --locked
```

## Canvas size

Choose **Image → Canvas size** to type the final width and height in pixels. Pick which edges to change independently (left or right, top or bottom). For example, choose Top and increase the height by 100 to add 100 transparent rows above the picture. Shrinking crops the chosen edges. You can also drag the blue square just outside the bottom-right corner. Watch the size readout and release to apply, or press Escape during a drag to cancel. The grip always adjusts the right and bottom edges. New space is transparent. Use **Image → Extend canvas** for white margins. Undo restores all layers.

Use **Image → Extend canvas** to add space on other sides, or **Image → Resize image** to scale the artwork.

## Milestone 8 — Image edits and recovery

Choose **Image → Resize image** (Ctrl+R or Cmd+R). Enter a width or height in pixels. Keep aspect ratio is on by default. Choose Nearest for crisp pixel art or Smooth for bilinear photo resizing. **Image → Rotate and flip** turns the picture in 90° steps or mirrors it horizontally or vertically. Each operation affects all layers, including hidden ones, clears the selection and takes one undo step.

Press **F1** for a shortcut guide. Single keys work when you are outside text fields and dialogs.

| Keys | Tools in order |
|---|---|
| M, U | Rectangle and ellipse/lasso selections |
| P, B, S, E | Pencil, brush, spray and eraser |
| F, I, X | Fill, pick color and swap colors |
| L, R, O, T | Line, rectangle, ellipse and text |
| H, Z, 0, 1 | Pan, magnifier, fit and 100% |

**Edit → Preferences** remembers the theme, default resize method and recovery interval. The defaults are the system theme, nearest-neighbor resizing and one minute between recovery copies. You can also choose 15 seconds, five minutes or Off.

After an interruption, choose **Restore** to open the last completed snapshot as an unsaved, untitled document. Save it under the name you want. **Cancel** keeps the snapshot for a later launch. **Discard** deletes it. Recovery includes layers and their settings. Recent changes since the last snapshot, pending text, selections and undo history can be lost. Save important edits yourself.

Rensance stores preferences and recovery projects locally in the following directories. Saving the document, discarding it or disabling recovery clears its recovery copy. Exporting a flat copy keeps recovery active.

| Platform | Folder |
|---|---|
| Linux | `$XDG_STATE_HOME/Rensance` or `~/.local/state/Rensance` |
| Windows | `%LOCALAPPDATA%\Rensance` |
| macOS | `~/Library/Application Support/Rensance` |

## Application icon and Linux launcher

The original pixel art is in `assets/icon.rens`. Export the square artwork as `assets/icon.png`, then run `cargo run --locked --example icons` and commit the updated `assets/generated` files with the artwork. The generator produces PNG sizes, a Windows ICO and a macOS ICNS. Larger sizes preserve the original pixel grid.

To install or update the Linux launcher from this checkout, run the following commands.

```sh
cargo build --release --locked
python3 scripts/install-linux.py
```

From an extracted Linux package, just run the second command. It installs a copy of the executable at `~/.local/bin/rensance` and the desktop entry and icons in the current user's data directory. Restart Rensance from the applications menu to pick up changes. The Wayland application ID and launcher name share the identifier `org.rensance.editor`.

## Desktop packages

With Python 3.11 or later and stable Rust installed, run `python3 scripts/package.py` (on Windows, `py -3 scripts/package.py`). The script builds the host platform's release executable and writes an archive and SHA-256 checksum under `target/packages`. Extract the archive before launching. On Linux run `./rensance`, on Windows open `rensance.exe`, and on macOS open `Rensance.app`. Linux still needs compatible system libraries and graphics support. The Windows executable is unsigned. The macOS app uses an ad hoc signature and has not been notarized.

The **Desktop packages** GitHub Actions workflow builds the three native archives on manual dispatch and version tags starting with `v`. It stores build artifacts in the run. It does not publish a release.

## Milestone 7 — Captions

![Positioning a caption in a new white margin](docs/captions.png)

1. Choose **Image → Extend canvas** and set the white margins in pixels. The default adds 100 px above the picture. Extend keeps every layer at its original scale and clears the selection.
2. Choose a visible layer or add a new one. Select **Text** (the A button), click the canvas and type. Press Enter for another line.
3. Pick a font family, size in pixels, bold or italic where available, and a foreground color. Installed fonts load in the background. Left, Center and Right align shorter lines within the width of the longest line. Click or drag to reposition the top left of the caption.
4. Choose **Apply** or press **Ctrl+Enter** (**Cmd+Enter** on macOS). **Escape** cancels the preview. Finish the caption before changing layers.

Text uses the active selection and clips at the image edges. Each caption accepts up to 4,096 characters. Applying turns the text into pixels, including in a saved project. Switching tools or invoking a file or edit command also applies the draft. Undo removes the caption in one step. A second undo removes the margin if that was the preceding edit.

## Milestone 6 — Selections and clipboard

![Circular cutout pasted onto a separate layer](docs/selections.png)

You can start a selection or drawing stroke in the gray workspace and drag across the canvas edges. For example, start above and to the left of the picture, then drag past the right edge to select a full-width strip.

Choose either selection tool in the first row. Hold Shift while dragging a rectangle or ellipse for a square or circle. For a freehand cutout, choose the ellipse button (U), then **Lasso** in the toolbar. Trace the outline and release to close it.

Drag inside the animated boundary to move pixels on the active layer. You can move the same cutout repeatedly. Each move restores the pixels underneath the previous placement, and Copy or Cut uses the original cutout. Each completed move is undoable. Click outside or press Escape while idle to place the cutout and clear the selection. Drawing into it or changing layers also places it. Escape during a drag cancels just that drag. Drag outside to start a new selection, or Alt-drag to start one inside the current selection.

While a selection is active, drawing and fills stay inside it. Selections are temporary and do not appear in saved images or projects.

| Action | Windows and Linux | macOS |
|---|---|---|
| Select all | Ctrl+A | Cmd+A |
| Invert selection | Ctrl+Shift+I | Cmd+Shift+I |
| Deselect | Ctrl+D | Cmd+D |
| Cut | Ctrl+X | Cmd+X |
| Copy | Ctrl+C | Cmd+C |
| Paste | Ctrl+V | Cmd+V |
| Paste as Layer | Ctrl+Shift+V | Cmd+Shift+V |
| Clear selected pixels | Delete or Backspace | Delete or Backspace |

- **Copy** sends the active layer's selected pixels to the system clipboard. Without a selection it copies the whole active layer. Pixels outside an elliptical selection are transparent. **Cut** clears the selected pixels only after copying succeeds.
- **Edit → Paste** floats the image on the active visible layer. Drag to position it, then click outside or press Escape while idle to place it. Delete or Undo cancels a floating paste. Switching tools or layers, saving, or exporting places it.
- **Edit → Paste as Layer** inserts a new layer above the active layer. **File → Open as Layer** does the same from a file, keeping your current document and filename. A Rensance project imports as one composite of its visible layers.
- Both paste modes and Open as Layer start at the selection's upper left, or centered if there is no selection. Larger images expand the canvas without scaling existing layers, subject to the canvas and layer limits.
- **Image → Crop to selection** trims every layer, including hidden layers, to the rectangular bounds of the selection. To make a circular cutout, copy the ellipse and paste it onto a new layer instead.
- Undo and redo clear the current selection. Each move, cut, paste, delete or crop is a single history action.

## Layers and projects

Open [docs/sunset.rens](docs/sunset.rens) with File → Open. Select **Sun**, adjust its opacity and click **Up** to bring it in front of the mountains. Undo restores the previous order.

- Click a name or thumbnail to select the drawing layer. The top row appears in front. Double-click a name to rename it.
- **Add** inserts a transparent layer above the selection. **Duplicate** makes an independent copy. **Delete** keeps at least one layer.
- Use the checkboxes to show or hide layers. Drawing is disabled on hidden and zero-opacity layers. **Up** and **Down** move the selected layer one position.
- **Merge** combines the selected layer with the visible layer directly below it. Both must be visible. **Layers → Flatten image** combines all visible layers and removes hidden ones after confirmation. Both operations support undo.
- Close the panel with × and restore it from View or Layers.

**Save** a layered document as `.rens` to preserve every layer, including hidden pixels, names, visibility, opacity, order and the active layer. When you add layers to an ordinary image, Save prompts for a project file. **Export copy** creates a flat image from visible layers without changing the project. Undo history lasts for the current session.

Layer storage is limited to 128 layers or 256 MiB of uncompressed RGBA data, whichever comes first. Large canvases support fewer layers.

## Drawing tools

To circle a detail in a picture, open it, click the red swatch and choose Ellipse → Outline. Set the width in image pixels, drag around the detail, then use File → Export copy. Try a wider stroke when viewing a large photo at a small zoom.

| Tool | Controls |
|---|---|
| Line | Drag between two points. Hold Shift to snap to 45° increments. |
| Rectangle and ellipse | Choose Outline or Filled. Hold Shift for a square or circle. |
| Brush | Paint smooth, feathered strokes. Use the pencil for hard edges. |
| Spray paint | Set size and density. Hold the button down to keep spraying. |
| Fill bucket | Click to fill a connected region. Tolerance 0 matches the exact RGBA value. Higher values allow that much difference in each channel from the starting pixel. |
| Pick color | Click a visible pixel to set the foreground or right-click to set the background. |

Drag to preview lines and shapes. Release to commit or press Escape to cancel. Each stroke, shape or fill is one undo action. Use the left button for foreground and the right button for background.

## Files and history

Open an image or start with the transparent 1280 × 720 canvas. File → New lets you choose dimensions and remembers them until you quit. The maximum is 16,777,216 pixels total and 8192 per side, subject to the graphics device's texture limit.

| Command | Windows and Linux | macOS |
|---|---|---|
| New | Ctrl+N | Cmd+N |
| Open | Ctrl+O | Cmd+O |
| Open as Layer | Ctrl+Shift+O | Cmd+Shift+O |
| Save | Ctrl+S | Cmd+S |
| Save As | Ctrl+Shift+S | Cmd+Shift+S |
| Export copy | Ctrl+E | Cmd+E |
| Undo | Ctrl+Z | Cmd+Z |
| Redo | Ctrl+Y or Ctrl+Shift+Z | Cmd+Y or Cmd+Shift+Z |

**Save** updates the current file. **Save As** switches to a new file. **Export copy** writes a separate image and leaves the current filename and unsaved status alone. An asterisk in the window title indicates unsaved edits. New, Open and Exit offer to save them first.

Choose the format by typing the filename extension. PNG is the default for flat image exports. Use PNG or TIFF for lossless 8-bit RGBA. JPEG uses quality 92 with a white backing. Static GIF uses a limited palette and binary transparency. Files with multiple frames or pages prompt before importing only the first image into an untitled document or a new layer. Metadata and higher bit depths are not preserved. Use Export copy to keep original files intact.

On Linux the native chooser uses the XDG desktop portal or Zenity.

## Painting

- Select the pencil and drag with the left or right mouse button to draw with the foreground or background color.
- Left-click a swatch to set the foreground or right-click to set the background. The Custom color chip opens a foreground picker.
- Use the size slider or presets to select a hard-edged tip from 1 to 64 px. The pencil and eraser remember separate sizes during the session.
- Erasing makes pixels transparent. Lower layers show through. A checkerboard shows remaining transparency and is excluded from exports.
- Use the magnifier to zoom in with a left click or out with a right click. Drag with the hand to pan. Fit adapts to window size. At 100% one image pixel covers one display pixel.
- For pixel art, select View → 800% and a 1 px pencil.

See the [roadmap](ROADMAP.md) and [architecture](ARCHITECTURE.md).

## Checks

```sh
cargo fmt --check
cargo build --locked
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

The native clipboard test writes an image and is skipped by default. On Linux, run it on an isolated X11 display with `xvfb-run -a cargo test --locked native_clipboard_round_trip -- --ignored`.

Run `cargo test --release --locked desktop_timings -- --ignored --nocapture` to time a 1920 × 1080 fill, two-layer composite, rotation and smooth resize. Compare results on the same machine with similar background load. The timings cover CPU work and exclude drawing the window.
