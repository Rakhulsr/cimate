# cimate

Turn an image into an ASCII art background for the Kitty terminal. The shell stays usable in front of it.

## Install

```
curl -LsSf https://github.com/Rakhulsr/cimate/releases/latest/download/cimate-installer.sh | sh
```

This puts one static binary in `~/.local/bin`, on Linux with x86_64 or ARM64. Open a new terminal afterwards if `cimate` is not found. Run the command again to update.

With Rust 1.88 or newer it can be built from source instead:

```
cargo install --locked --git https://github.com/Rakhulsr/cimate
```

Either way, Kitty is needed to show the result. See also [how to uninstall](docs/config.md#uninstall).

## Usage

```
cimate init                      # once, then restart Kitty
cimate convert <IMAGE_PATH>
cimate config brightness 30
cimate --version                 # include this in bug reports
```

The image is drawn with ASCII glyphs into a PNG, one glyph and one color per cell, and Kitty stretches it over the window while keeping its proportions. It is saved to `~/.local/share/cimate/wallpaper.png` and shown in every window of the current Kitty.

All settings, their allowed values and what `init` changes are described in [docs/config.md](docs/config.md).

`cimate` draws the wallpaper and exits, so nothing keeps running. Time and memory use are in [docs/benchmark.md](docs/benchmark.md).

Supported formats: PNG, JPEG, WebP, BMP, TIFF, GIF (first frame), ICO, TGA, PNM, QOI.

The glyph shapes come from JetBrains Mono, licensed under the [SIL Open Font License](src/ascii/OFL.txt).

Contributions are welcome, see [CONTRIBUTING.md](CONTRIBUTING.md).
