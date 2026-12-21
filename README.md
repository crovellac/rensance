# Rensance

A Rust desktop raster editor for quick annotations, captions and pixel art on Linux, Windows and macOS.

![Rensance desktop preview in light mode](docs/preview.png)

## Run

Install [stable Rust](https://rustup.rs/) and a native linker. On Ubuntu, install `build-essential` and `pkg-config`. The app needs a graphical desktop with OpenGL support.

```sh
cargo run --locked
```

## Milestone 4 — Drawing tools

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

Open an image or start with the white 1280 × 720 canvas. File → New lets you choose dimensions and remembers them until you quit. The maximum is 16,777,216 pixels total and 8192 per side, subject to the graphics device's texture limit.

| Command | Windows and Linux | macOS |
|---|---|---|
| New | Ctrl+N | Cmd+N |
| Open | Ctrl+O | Cmd+O |
| Save | Ctrl+S | Cmd+S |
| Save As | Ctrl+Shift+S | Cmd+Shift+S |
| Export copy | Ctrl+E | Cmd+E |
| Undo stroke | Ctrl+Z | Cmd+Z |
| Redo stroke | Ctrl+Y or Ctrl+Shift+Z | Cmd+Y or Cmd+Shift+Z |

**Save** updates the current file. **Save As** switches to a new file. **Export copy** writes a separate image and leaves the current filename and unsaved status alone. An asterisk in the window title indicates unsaved edits. New, Open and Exit offer to save them first.

Choose the format by typing the filename extension. PNG is the default. Use PNG or TIFF for lossless 8-bit RGBA. JPEG uses quality 92 with a white backing. Static GIF uses a limited palette and binary transparency. Files with multiple frames or pages prompt before importing only the first image into an untitled document. Metadata and higher bit depths are not preserved. Use Export copy to keep original files intact.

On Linux the native chooser uses the XDG desktop portal or Zenity.

## Painting

- Select the pencil and drag with the left or right mouse button to draw with the foreground or background color.
- Left-click a swatch to set the foreground or right-click to set the background. The Custom color chip opens a foreground picker.
- Use the size slider or presets to select a hard-edged tip from 1 to 64 px. The pencil and eraser remember separate sizes during the session.
- Erasing makes pixels transparent. They appear white against the current canvas backing.
- Use the magnifier to zoom in with a left click or out with a right click. Drag with the hand to pan. Fit adapts to window size. At 100% one image pixel covers one display pixel.
- For pixel art, select View → 800% and a 1 px pencil.

The selection and text buttons are previews. Layer controls are planned for Milestone 5. See the [roadmap](ROADMAP.md) and [architecture](ARCHITECTURE.md).

## Checks

```sh
cargo fmt --check
cargo build --locked
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```
