# cimate

Turn an image into an ASCII art background for the Kitty terminal. The shell stays usable in front of it.

## Install

```
cargo install --path .
```

Requires Rust 1.88 or newer and Kitty.

## Usage

```
cimate init                      # once, then restart Kitty
cimate convert <IMAGE_PATH>
cimate config brightness 30
```

The image is drawn with ASCII glyphs into a PNG, one glyph and one color per cell, and Kitty stretches it over the window while keeping its proportions. It is saved to `~/.local/share/cimate/wallpaper.png` and shown in every window of the current Kitty.

All settings, their allowed values and what `init` changes are described in [docs/config.md](docs/config.md).

Supported formats: PNG, JPEG, WebP, BMP, TIFF, GIF (first frame), ICO, TGA, PNM, QOI.

The glyph shapes come from JetBrains Mono, licensed under the [SIL Open Font License](src/ascii/OFL.txt).

Contributions are welcome, see [CONTRIBUTING.md](CONTRIBUTING.md).
