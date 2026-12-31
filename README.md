# cimate

[![Release](https://img.shields.io/github/v/release/Rakhulsr/cimate)](https://github.com/Rakhulsr/cimate/releases/latest)
[![License: MIT](https://img.shields.io/github/license/Rakhulsr/cimate)](LICENSE)

`cimate` is a command line tool for Linux that turns an image or a video into ASCII art and sets it as the background of your terminal. Your shell and your programs keep running in front of it.

![A terminal with The Great Wave drawn in ASCII characters behind the shell](docs/images/still.webp)

- **Only characters.** Every part of the picture is a printable ASCII character in one color.
- **Images and videos.** Videos, animated GIF and animated WebP play in a loop.
- **One settings file.** Every terminal follows the same `config.toml`, and saving it changes the open windows at once.
- **Careful with your files.** Setup adds one line to the config of your terminal and makes a copy of it first.

## Contents

- [Supported terminals](#supported-terminals)
- [Installation](#installation)
- [Getting started](#getting-started)
- [Usage](#usage)
- [Configuration](#configuration)
- [Troubleshooting](#troubleshooting)
- [Uninstall](#uninstall)
- [Documentation](#documentation)
- [Contributing](#contributing)
- [License](#license)

## Supported terminals

| Terminal | Version | Videos | Details |
|:--|:--|:--|:--|
| [Kitty](https://sw.kovidgoyal.net/kitty/) | tested with 0.51.1 | up to 30 frames per second | [docs/kitty.md](docs/kitty.md) |
| [Ghostty](https://ghostty.org) | 1.2.0 or newer, tested with 1.4.0 | up to 5 frames per second | [docs/ghostty.md](docs/ghostty.md) |

You can use one of them or both at the same time.

## Installation

You need:

- Linux on x86_64 or ARM64
- one of the supported terminals
- [ffmpeg](https://ffmpeg.org), only for videos

Install the latest release:

```sh
curl -LsSf https://github.com/Rakhulsr/cimate/releases/latest/download/cimate-installer.sh | sh
```

This puts the program in `~/.local/bin`. Run the same command again to update. To download it by hand, take a binary and its checksum from the [releases page](https://github.com/Rakhulsr/cimate/releases/latest).

To build it from source instead, use Rust 1.88 or newer:

```sh
cargo install --locked --git https://github.com/Rakhulsr/cimate
```

Check that it works:

```sh
cimate --version
```

## Getting started

**1. Set up your terminal.** Open the terminal you use, Kitty or Ghostty, and run:

```sh
cimate init
```

It recognizes the terminal it runs in, and in any terminal that is not supported it sets up Kitty. It asks for a theme, the wallpaper size, the frames per second of videos and the brightness. Press enter to accept the recommended answer. Esc cancels and changes nothing.

Kitty has to be restarted once: close every window and open it again. Ghostty does not need that.

**2. Set a wallpaper:**

```sh
cimate convert ~/Pictures/wallpaper.jpg
```

The picture now appears behind the text in every open window, and in the windows you open later.

### Add the other terminal

If you use both terminals, name the one that is still missing. You can do this from any terminal. To add Ghostty, run:

```sh
cimate init ghostty
```

To add Kitty, run `cimate init kitty`, then close every Kitty window and open it again.

Nothing is asked again, because both terminals share the same settings. From then on, every command changes both.

## Usage

| Command | What it does |
|:--|:--|
| `cimate init` | sets up the terminal you are using |
| `cimate init <terminal>` | sets up the terminal you name, `kitty` or `ghostty` |
| `cimate convert <file>` | sets an image or a video as the wallpaper |
| `cimate off` | removes the wallpaper |
| `cimate on` | shows the last wallpaper again |
| `cimate config` | shows or changes the settings |

`cimate <command> --help` describes each of them.

### Show an image

```sh
cimate convert picture.png
```

Supported formats are PNG, JPEG, WebP, BMP, TIFF, GIF, ICO, TGA, PNM and QOI.

### Play a video

```sh
cimate convert video.mp4
```

![A video playing in ASCII characters in Kitty and Ghostty side by side](docs/images/moving.webp)

Every format that `ffmpeg` can decode works. The command returns at once, and a background process keeps the video moving in all windows until the last one is closed.

The frames of the first round are stored and replayed, so `ffmpeg` runs only during that round. A video whose frames need more than 256 MB is not stored and costs more processor time, see [Moving wallpapers](docs/config.md#moving-wallpapers).

After you reopen Kitty the video plays again by itself. After you reopen only Ghostty it stands still until you run `cimate off` and `cimate on`.

### Turn the wallpaper off and on

```sh
cimate off
cimate on
```

`cimate off` also ends the background process. It stays off after a restart of the computer, until you run `cimate on` or `cimate convert`. Your settings are not changed.

## Configuration

All settings are in one file, `~/.config/cimate/config.toml`. Setting up a terminal creates it, with a comment above every setting. Every line is optional, and a setting that is left out keeps its default.

### Change a setting

**In the file.** Open it in any editor and save. The wallpaper is drawn again with the new values, you do not have to run `cimate convert` again.

**In the shell.** Three common settings have a command that writes the file for you:

| Command | What it sets | Allowed values |
|:--|:--|:--|
| `cimate config brightness 30` | how bright the wallpaper is, in percent | `0` (black) to `100` (as bright as the image) |
| `cimate config size 2560x1440` | the size of the wallpaper, best the resolution of your screen | `640x360` to `7680x4320` |
| `cimate config fps 5` | the frames per second of videos | `1` to `30` |

`cimate config` alone prints the current values:

```
$ cimate config
brightness 30
size 2560x1440
fps 5
image /home/you/Pictures/wallpaper.jpg
```

### Example

This file starts from the `airy` theme, moves its characters closer together and makes the wallpaper brighter than the default:

```toml
theme = "airy"

[wallpaper]
size = "2560x1440"
fps = 5

[ascii]
spacing = 2

[color]
brightness = 30
```

### What you can set

The file has one line for the theme and five sections:

| Section | What it controls | Settings |
|:--|:--|:--|
| `theme` | the look to start from | `default`, `airy`, `chunky`, `mono` |
| `[wallpaper]` | the size of the picture and the speed of drawing | `size`, `fps` |
| `[ascii]` | which characters are used and how large they are | `charset`, `custom_chars`, `pixel_size`, `spacing`, `invert` |
| `[color]` | colors, brightness and contrast | `mode`, `tint`, `background`, `brightness`, `contrast`, `dark_cutoff` |
| `[layout]` | how the image fits into the window | `fit`, `padding` |
| `[animation]` | the playback speed of videos | `speed` |

[docs/config.md](docs/config.md#all-settings) lists the allowed values and the default of every setting.

### Themes

A theme is a set of values for the sections above. A value that you write yourself replaces the one of the theme.

| `default` | `airy` |
|:-:|:-:|
| ![Small characters in the colors of the image](docs/images/theme-default.png) | ![Characters with room between them](docs/images/theme-airy.png) |
| small characters in the colors of the image | room between the characters |
| **`chunky`** | **`mono`** |
| ![Large characters](docs/images/theme-chunky.png) | ![Green characters](docs/images/theme-mono.png) |
| large characters | one color, green |

The pictures on this page are brighter than the default, which is low to keep text readable.

### Common changes

| You want | Write in `config.toml` |
|:--|:--|
| text that is easier to read | `brightness = 10` under `[color]` |
| a wallpaper without colors | `mode = "grayscale"` under `[color]` |
| all characters in one color of your choice | `mode = "mono"` and `tint = "#FF8800"` under `[color]` |
| the background color of your terminal behind the characters | `background = "terminal"` under `[color]` |
| larger characters | `pixel_size = 2` under `[ascii]` |
| your own characters, from dark to bright | `custom_chars = " .:-=+*#%@"` under `[ascii]` |
| the whole image instead of cropped edges | `fit = "contain"` under `[layout]` |
| a video that uses less processor time | `fps = 5` under `[wallpaper]` |

## Troubleshooting

| Problem | What to do |
|:--|:--|
| `cannot tell whether this terminal is Kitty or Ghostty` | Name it: `cimate init kitty` or `cimate init ghostty` |
| `Ghostty is not set up yet` | Run `cimate init ghostty` |
| `cannot reach Kitty`, or `Kitty did not accept it` | Run `cimate init kitty`, close every Kitty window and open it again |
| `cannot run ffmpeg` | Install `ffmpeg` with the package manager of your distribution |
| Saving `config.toml` changes nothing | Run `cimate config`, which names the line with a mistake. If there is none, run `cimate off` and `cimate on` |
| A video stands still after you reopen the terminal | In Ghostty, run `cimate off` and `cimate on`. In Kitty, run `cimate init kitty`, close every window and open it again |

If the background process stops, the reason is in `~/.local/share/cimate/player.log`. There are more answers for [Kitty](docs/kitty.md#troubleshooting) and [Ghostty](docs/ghostty.md#troubleshooting).

If you are still stuck, [open an issue](https://github.com/Rakhulsr/cimate/issues) with the output of `cimate --version` and of `kitty --version` or `ghostty --version`.

## Uninstall

Run `cimate off`, then follow the steps for [Kitty](docs/kitty.md#uninstall) or [Ghostty](docs/ghostty.md#uninstall). They name every file and line that `cimate` has added.

## Documentation

- [docs/config.md](docs/config.md): every setting, the themes, videos and where files are stored
- [docs/kitty.md](docs/kitty.md): what setup changes in Kitty, the background process, troubleshooting
- [docs/ghostty.md](docs/ghostty.md): what setup changes in Ghostty, differences from Kitty, troubleshooting

## Contributing

Bug reports and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) describes the branches, the commit messages and the checks to run.

## License

`cimate` uses the [MIT License](LICENSE). The character shapes come from JetBrains Mono, under the [SIL Open Font License](src/ascii/OFL.txt).

The still pictures show *The Great Wave off Kanagawa* by Hokusai, [in the public domain](https://commons.wikimedia.org/wiki/File:Tsunami_by_hokusai_19th_century.jpg). The video clip belongs to its owners and is not covered by this license.
