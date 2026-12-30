# cimate

[![Release](https://img.shields.io/github/v/release/Rakhulsr/cimate)](https://github.com/Rakhulsr/cimate/releases/latest)
[![License: MIT](https://img.shields.io/github/license/Rakhulsr/cimate)](LICENSE)

Turn an image or a video into an ASCII art background for the [Kitty](https://sw.kovidgoyal.net/kitty/) terminal. The shell stays usable in front of it.

![A Kitty window with The Great Wave drawn in ASCII characters behind the shell](docs/images/still.webp)

- Draws images, videos, animated GIF and animated WebP with ASCII characters, one color per character
- Has four built-in themes, and a commented file to change every part of them
- Changes the wallpaper as soon as you save that file, in every open Kitty
- Runs only while Kitty is open: it ends with the last window and brings the wallpaper back with the next one, videos included
- Is one static binary, and uses no processor time while a still image is shown

[Requirements](#requirements) | [Install](#install) | [Quick start](#quick-start) | [Themes and settings](#themes-and-settings) | [Moving wallpapers](#moving-wallpapers) | [Troubleshooting](#troubleshooting) | [Documentation](#documentation)

## Requirements

- Linux on x86_64 or ARM64
- [Kitty](https://sw.kovidgoyal.net/kitty/), tested with version 0.51.1
- [ffmpeg](https://ffmpeg.org), only for videos

## Install

```sh
curl -LsSf https://github.com/Rakhulsr/cimate/releases/latest/download/cimate-installer.sh | sh
```

This puts `cimate` in `~/.local/bin`. Open a new terminal if the command is not found. Run it again to update. The binaries and their checksums are also on the [releases page](https://github.com/Rakhulsr/cimate/releases/latest).

To build from source instead, with Rust 1.88 or newer:

```sh
cargo install --locked --git https://github.com/Rakhulsr/cimate
```

## Quick start

1. Choose the settings and set up Kitty. This adds one line to `kitty.conf` and keeps a copy of the original; [these are the changes](docs/kitty.md#what-cimate-init-changes).

   ```sh
   cimate init
   ```

2. Close every Kitty window and open it again. This is only needed the first time.

3. Set a wallpaper:

   ```sh
   cimate convert picture.jpg
   ```

PNG, JPEG, WebP, BMP, TIFF, GIF, ICO, TGA, PNM and QOI images work, and every video that `ffmpeg` reads.

## Themes and settings

Set `theme` in `~/.config/cimate/config.toml` and save the file. The wallpaper on screen changes at once.

| `default` | `airy` |
|:-:|:-:|
| ![Small characters in the colors of the image](docs/images/theme-default.png) | ![Characters with room between them](docs/images/theme-airy.png) |
| **`chunky`** | **`mono`** |
| ![Large characters](docs/images/theme-chunky.png) | ![Green characters](docs/images/theme-mono.png) |

Characters, colors, contrast, layout and speed can be changed in the same file. Every setting is described in [docs/config.md](docs/config.md).

Three of them also have a command:

```sh
cimate config                    # show the current values
cimate config brightness 30      # 0 to 100, default 15
cimate config size 2560x1440     # best the resolution of the screen
cimate config fps 5              # moving wallpapers, default 10
```

The default brightness is low so that text stays easy to read. The pictures on this page are brighter than that.

## Moving wallpapers

```sh
cimate convert video.mp4
```

![A video playing in ASCII characters behind the shell](docs/images/moving.webp)

The video plays in a loop in every open Kitty. Its frames are drawn once and then replayed from a cache, so `ffmpeg` does not keep running. To stop it, convert a still image. The limits are in [docs/config.md](docs/config.md#moving-wallpapers), the cost in processor time and memory in [docs/benchmark.md](docs/benchmark.md#moving-wallpapers).

## Troubleshooting

| Problem | What to do |
|:--|:--|
| `cannot reach Kitty`, or `Kitty did not accept it` | Run `cimate init`, close every Kitty window and open it again |
| Saving `config.toml` changes nothing | Read `~/.local/share/cimate/player.log`. If it is empty, run `cimate convert` again |
| A video does not move after Kitty was closed or the computer restarted | Run `cimate init` once with the current version, close every Kitty window and open it again |

More is in [docs/kitty.md](docs/kitty.md#troubleshooting). If that does not help, [open an issue](https://github.com/Rakhulsr/cimate/issues) with the output of `cimate --version` and `kitty --version`.

## Documentation

- [Configuration](docs/config.md): every setting, themes, moving wallpapers
- [Kitty](docs/kitty.md): what `cimate init` changes, the background process, troubleshooting, [uninstall](docs/kitty.md#uninstall)
- [Benchmark](docs/benchmark.md): time, memory and the effect on Kitty

## Contributing

Bug reports and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) describes how to work on the code.

## License

`cimate` is released under the [MIT License](LICENSE). The shapes of the characters come from JetBrains Mono, under the [SIL Open Font License](src/ascii/OFL.txt).

The still pictures show *The Great Wave off Kanagawa* by Hokusai, [in the public domain](https://commons.wikimedia.org/wiki/File:Tsunami_by_hokusai_19th_century.jpg). The clip under [Moving wallpapers](#moving-wallpapers) belongs to its owners and is not covered by the license of this project.
