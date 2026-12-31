# cimate

[![Release](https://img.shields.io/github/v/release/Rakhulsr/cimate)](https://github.com/Rakhulsr/cimate/releases/latest)
[![License: MIT](https://img.shields.io/github/license/Rakhulsr/cimate)](LICENSE)

`cimate` turns an image or a video into ASCII art and sets it as the background of your terminal. Your shell and your programs keep running in front of it.

![A terminal with The Great Wave drawn in ASCII characters behind the shell](docs/images/still.webp)

- **Only characters.** Every part of the picture is a printable ASCII character in one color.
- **Images and videos.** Videos, animated GIF and animated WebP play in a loop.
- **One settings file.** Kitty and Ghostty follow the same `config.toml`, and saving it changes the open windows at once.
- **Easy to remove.** Setup adds one line to the config of your terminal, and `cimate uninstall` takes it out again.

## Requirements

- Linux on x86_64 or ARM64
- [Kitty](https://sw.kovidgoyal.net/kitty/) or [Ghostty](https://ghostty.org) 1.2.0 or newer
- [ffmpeg](https://ffmpeg.org), only for videos

It was tested with Kitty 0.51.1 and Ghostty 1.4.0. Videos play with up to 30 frames per second in Kitty and up to 5 in Ghostty.

## Installation

Install the latest release into `~/.local/bin`:

```sh
curl -LsSf https://github.com/Rakhulsr/cimate/releases/latest/download/cimate-installer.sh | sh
```

You can also download a binary and its checksum from the [releases page](https://github.com/Rakhulsr/cimate/releases/latest), or build it with Rust 1.88 or newer:

```sh
cargo install --locked --git https://github.com/Rakhulsr/cimate
```

## Getting started

**1. Set up your terminal.** Open Kitty or Ghostty and run:

```sh
cimate init
```

It asks four questions about the look of the wallpaper. Press enter to accept the recommended answers, you can change all of them later.

**2. Only in Kitty: restart it.** Close every Kitty window and open it again. This is needed once.

**3. Set a wallpaper:**

```sh
cimate convert ~/Pictures/wallpaper.jpg
```

The picture appears behind the text in every open window, in the windows you open later, and after a restart of the computer. If it does not, see [Troubleshooting](docs/troubleshooting.md).

A video works the same way:

![A video playing in ASCII characters in Kitty and Ghostty side by side](docs/images/moving.webp)

## Commands

| Command | What it does |
|:--|:--|
| `cimate init` | sets up the terminal you are using |
| `cimate init <terminal>` | sets up `kitty` or `ghostty` from any terminal |
| `cimate convert <file>` | sets an image or a video as the wallpaper |
| `cimate off` | removes the wallpaper |
| `cimate on` | shows the last wallpaper again |
| `cimate config` | shows or changes the settings |
| `cimate uninstall` | removes `cimate` from your terminals and deletes its files, after asking |

`cimate <command> --help` describes each of them.

## Settings

All settings are in `~/.config/cimate/config.toml`, which `cimate init` creates with a comment above every setting. Open it in any editor and save, and the wallpaper is drawn again. The most common setting is the brightness, which also has a command:

```sh
cimate config brightness 30
```

There are four themes, and settings for the size, the characters, the colors and the layout. [Configuration](docs/config.md) shows the themes and lists every setting.

## Uninstall

```sh
cimate uninstall
```

It lists every line and file it is going to remove and asks before it does. Your images, your videos and the rest of your configs are not touched. The last line of the output says how to remove the program itself, see [Remove cimate](docs/usage.md#remove-cimate).

## Documentation

| Page | What you find there |
|:--|:--|
| [Usage](docs/usage.md) | steps for images, videos, a second terminal, updating and removing |
| [Configuration](docs/config.md) | every setting, the themes and examples |
| [Troubleshooting](docs/troubleshooting.md) | error messages and common problems |
| [How it works](docs/how-it-works.md) | the background process and the files `cimate` stores |
| [Kitty](docs/kitty.md) and [Ghostty](docs/ghostty.md) | what setup changes in each terminal, and their limits |

## Contributing

Bug reports and pull requests are welcome in the [issues](https://github.com/Rakhulsr/cimate/issues). [CONTRIBUTING.md](CONTRIBUTING.md) describes the branches, the commit messages and the checks to run.

## License

`cimate` uses the [MIT License](LICENSE). The character shapes come from JetBrains Mono, under the [SIL Open Font License](src/ascii/OFL.txt).

The still pictures show *The Great Wave off Kanagawa* by Hokusai, [in the public domain](https://commons.wikimedia.org/wiki/File:Tsunami_by_hokusai_19th_century.jpg). The video clip belongs to its owners and is not covered by this license.
