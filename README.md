# cimate

Turn an image or a video into an ASCII art background for the Kitty terminal. The shell stays usable in front of it.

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

After installing, run `cimate init`, answer its questions, close every Kitty window, open it again, then run `cimate convert`.

```
cimate init                      # choose the settings and set up Kitty
cimate convert <IMAGE_PATH>      # or a video
cimate config brightness 30
cimate config fps 5              # moving wallpapers, default 10
cimate --version                 # include this in bug reports
```

The image is drawn with ASCII glyphs into a PNG, one glyph and one color per cell, and Kitty stretches it over the window while keeping its proportions. It is saved to `~/.local/share/cimate/wallpaper.png` and shown in every open Kitty.

### Themes

Set `theme` in `~/.config/cimate/config.toml` to `default`, `airy` (room between the characters), `chunky` (large characters) or `mono` (one color). Every part of a look can be changed in the same file. `cimate init` writes it with a comment for every value.

After one `cimate convert`, saving `config.toml` in any editor changes the wallpaper on screen.

All settings, their allowed values and what `init` changes are described in [docs/config.md](docs/config.md).

In Kitty a small background process stays behind, for still images too. It sleeps until `config.toml` is saved. After restarting the computer it is gone until the next `cimate convert`, or `cimate config` with a value. If a save does not apply, the reason is in `~/.local/share/cimate/player.log`. Time and memory use are in [docs/benchmark.md](docs/benchmark.md).

Supported image formats: PNG, JPEG, WebP, BMP, TIFF, GIF, ICO, TGA, PNM, QOI.

### Moving wallpapers

```
cimate convert video.mp4         # moves behind the shell
cimate convert photo.jpg         # stops it
```

Videos, animated GIF and animated WebP play in a loop while the shell stays usable. Videos need [ffmpeg](https://ffmpeg.org) to be installed; every format it reads works. The frames are drawn once and then replayed from `~/.cache/cimate`, so `ffmpeg` does not keep running. They move in every open Kitty. While none is open the background process sleeps, and it continues when one is opened; after restarting the computer, run `cimate convert` again. Details are in [docs/config.md](docs/config.md#moving-wallpapers).

The glyph shapes come from JetBrains Mono, licensed under the [SIL Open Font License](src/ascii/OFL.txt).

Contributions are welcome, see [CONTRIBUTING.md](CONTRIBUTING.md).
