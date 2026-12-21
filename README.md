# Rensance

A Rust desktop raster editor for quick annotations, captions and pixel art on Linux, Windows and macOS.

![Rensance desktop preview in light mode](docs/preview.png)

## Run

Install [stable Rust](https://rustup.rs/) and a native linker. On Ubuntu, install `build-essential` and `pkg-config`. The app needs a graphical desktop with OpenGL support.

```sh
cargo run --locked
```

## Milestone 1

The desktop shell previews a white 1280 × 720 canvas and follows the system theme. Resize the window in Fit mode, switch to 100% for actual pixels or use View for more zoom levels. Hover over the canvas for pixel coordinates.

Select a tool to preview its name. Left-click a swatch for the foreground or right-click for the background. Click the color chip beside Custom color for a larger picker.

Drawing, layers and file operations are still in development. See the [roadmap](ROADMAP.md) and [architecture](ARCHITECTURE.md).

## Checks

```sh
cargo fmt --check
cargo build --locked
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```
