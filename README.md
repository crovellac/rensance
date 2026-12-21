# Rensance

A Rust desktop raster editor for quick annotations, captions and pixel art on Linux, Windows and macOS.

![Rensance desktop preview in light mode](docs/preview.png)

## Run

Install [stable Rust](https://rustup.rs/) and a native linker. On Ubuntu, install `build-essential` and `pkg-config`. The app needs a graphical desktop with OpenGL support.

```sh
cargo run --locked
```

## Milestone 2 — Painting

Draw on a 1280 × 720 white canvas. **Closing the app discards your drawing.** Saving, opening files and undo are planned for Milestone 3.

- Select the pencil and drag with the left or right mouse button to draw with the foreground or background color.
- Left-click a swatch to set the foreground or right-click to set the background. The Custom color chip opens a foreground picker.
- Use the size slider or presets to select a hard-edged tip from 1 to 64 px. The pencil and eraser remember separate sizes during the session.
- Erasing makes pixels transparent. They appear white against the current canvas backing.
- Use the magnifier to zoom in with a left click or out with a right click. Drag with the hand to pan. Fit adapts to window size. At 100% one image pixel covers one display pixel.
- For pixel art, select View → 800% and a 1 px pencil.

Other tool buttons are previews. Layer controls are planned for Milestone 5. See the [roadmap](ROADMAP.md) and [architecture](ARCHITECTURE.md).

## Checks

```sh
cargo fmt --check
cargo build --locked
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```
