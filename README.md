# cimate

[![Release](https://img.shields.io/github/v/release/Rakhulsr/cimate)](https://github.com/Rakhulsr/cimate/releases/latest)
[![License: MIT](https://img.shields.io/github/license/Rakhulsr/cimate)](LICENSE)

`cimate` draws an image or a video in ASCII characters and sets it as the background of the [Kitty](https://sw.kovidgoyal.net/kitty/) or [Ghostty](https://ghostty.org) terminal.

![A Kitty window with The Great Wave drawn in ASCII characters behind the shell](docs/images/still.webp)

[Install](#install) | [Quick start](#quick-start) | [Commands](#commands) | [Settings](#settings) | [Videos](#videos) | [Troubleshooting](#troubleshooting)

## Install

You need Linux on x86_64 or ARM64 and Kitty (tested with 0.51.1) or Ghostty 1.2.0 or newer (tested with 1.4.0). Videos also need [ffmpeg](https://ffmpeg.org).

```sh
curl -LsSf https://github.com/Rakhulsr/cimate/releases/latest/download/cimate-installer.sh | sh
```

The installer puts `cimate` in `~/.local/bin`. Run it again to update. The [releases page](https://github.com/Rakhulsr/cimate/releases/latest) has the binaries and their checksums.

To build from source, use Rust 1.88 or newer:

```sh
cargo install --locked --git https://github.com/Rakhulsr/cimate
```

## Quick start

For Ghostty, run `cimate init ghostty` and then step 3. Kitty and Ghostty share one `config.toml`, so a second terminal asks nothing. [docs/ghostty.md](docs/ghostty.md) describes what differs. For Kitty:

1. Run `cimate init`. It asks for the settings and adds one line to `kitty.conf`, after making a copy of the file. [docs/kitty.md](docs/kitty.md#what-cimate-init-changes) lists the changes.
2. Close every Kitty window and open Kitty again. You do this once.
3. Set a wallpaper:

   ```sh
   cimate convert picture.jpg
   ```

## Commands

| Command | What it does |
|:--|:--|
| `cimate init` | asks for the settings and sets up Kitty |
| `cimate init ghostty` | sets up Ghostty with the same settings |
| `cimate convert <file>` | sets an image or a video as the wallpaper |
| `cimate off` | removes the wallpaper and ends the background process |
| `cimate on` | shows the last wallpaper again |
| `cimate config` | prints the current settings |
| `cimate config brightness 30` | sets the brightness, 0 to 100, default 15 |
| `cimate config size 2560x1440` | sets the size of the wallpaper, default 1920x1080 |
| `cimate config fps 5` | sets the frames per second of a video, 1 to 30, default 10 |

`convert` reads PNG, JPEG, WebP, BMP, TIFF, GIF, ICO, TGA, PNM, QOI and the videos that `ffmpeg` can decode.

`cimate off` lasts until you run `cimate on` or `cimate convert`, also after a restart of the computer. It changes no settings.

## Settings

The settings are in `~/.config/cimate/config.toml`. Save the file and `cimate` redraws the wallpaper in the open windows.

```toml
theme = "airy"

[color]
brightness = 30
```

| `default` | `airy` |
|:-:|:-:|
| ![Small characters in the colors of the image](docs/images/theme-default.png) | ![Characters with room between them](docs/images/theme-airy.png) |
| **`chunky`** | **`mono`** |
| ![Large characters](docs/images/theme-chunky.png) | ![Green characters](docs/images/theme-mono.png) |

These pictures are brighter than the default, which is low to keep text readable. [docs/config.md](docs/config.md) describes the themes and every setting.

## Videos

```sh
cimate convert video.mp4
```

![A video playing in ASCII characters behind the shell](docs/images/moving.webp)

Videos, animated GIF and animated WebP play in a loop. `cimate` stores the frames of the first round and replays them, so `ffmpeg` stops after that round. Long videos can exceed the 256 MB limit of the cache; [docs/config.md](docs/config.md#moving-wallpapers) explains what happens then.

In Ghostty a video moves with at most 5 frames per second and [costs more](docs/ghostty.md#differences-from-kitty) than in Kitty.

One background process serves all windows. It ends with the last window and starts again when you open Kitty.

## Troubleshooting

| Problem | What to do |
|:--|:--|
| `this terminal is Ghostty` | Run `cimate init ghostty` |
| `cannot reach Kitty`, or `Kitty did not accept it` | Run `cimate init`, close every Kitty window and open it again |
| Saving `config.toml` changes nothing | Run `cimate on` if you turned it off. Otherwise read `~/.local/share/cimate/player.log`; if it is empty, run `cimate convert` again |
| A video does not move after you reopen Kitty | Run `cimate init` with the current version, close every Kitty window and open it again |

[docs/kitty.md](docs/kitty.md#troubleshooting) and [docs/ghostty.md](docs/ghostty.md#troubleshooting) cover more problems, the background process and how to [uninstall](docs/kitty.md#uninstall). If you are still stuck, [open an issue](https://github.com/Rakhulsr/cimate/issues) with the output of `cimate --version` and `kitty --version` or `ghostty --version`.

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md) before you open a pull request.

## License

`cimate` uses the [MIT License](LICENSE). The character shapes come from JetBrains Mono, under the [SIL Open Font License](src/ascii/OFL.txt).

The still pictures show *The Great Wave off Kanagawa* by Hokusai, [in the public domain](https://commons.wikimedia.org/wiki/File:Tsunami_by_hokusai_19th_century.jpg). The video clip belongs to its owners and is not covered by this license.
