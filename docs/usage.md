# Usage

Each section answers one question. If `cimate` is not set up yet, begin with [Getting started](../README.md#getting-started).

## Show an image

```sh
cimate convert picture.png
```

Supported formats are PNG, JPEG, WebP, BMP, TIFF, GIF, ICO, TGA, PNM and QOI.

The wallpaper stays after you close the terminal or restart the computer. To replace it, run `cimate convert` with another file.

## Play a video

Install `ffmpeg` with the package manager of your distribution, then run:

```sh
cimate convert video.mp4
```

Every format that `ffmpeg` can decode works. Animated GIF and WebP files do not need `ffmpeg`. The command returns at once and the video plays in every open window, without sound.

The video plays again when you reopen the terminal, also after a restart of the computer, until you run `cimate off`.

If a video uses too much processor time, show fewer frames per second:

```sh
cimate config fps 5
```

## Turn the wallpaper off and on

```sh
cimate off
cimate on
```

It stays off after a restart of the computer, until you run `cimate on` or `cimate convert`. Your settings are not changed.

## Make text easier to read

Lower the brightness of the wallpaper. It goes from `0`, black, to `100`, as bright as the image. The default is `15`:

```sh
cimate config brightness 10
```

## Change the look

Open `~/.config/cimate/config.toml` in an editor, change a value and save. You do not have to run `cimate convert` again. [Configuration](config.md) has the themes, examples and every setting.

To answer the questions of the setup again, run `cimate init`. Your current values are preselected.

## Use Kitty and Ghostty together

Name the terminal that is still missing. You can do this from any terminal:

```sh
cimate init ghostty
```

Or for Kitty, followed by closing every Kitty window and opening it again:

```sh
cimate init kitty
```

Both terminals share the settings and the wallpaper. From then on `convert`, `config`, `on` and `off` change both.

## Update cimate

Install the new version the same way as the first time, then replace the process of the old version, which is still running:

```sh
cimate off
cimate on
```

If you use Ghostty, also run `cimate init ghostty` once after version 0.2.2 or older. The [release notes](https://github.com/Rakhulsr/cimate/releases) say when a version needs more than that. After version 0.2.1 or older, also run `cimate init kitty` once, close every Kitty window and open it again.

## Remove cimate

**1. Remove it from your terminals:**

```sh
cimate uninstall
```

It lists what it is going to remove and asks first. Then it turns the wallpaper off, takes its lines out of the configs of Kitty, Ghostty and your shell, removes its [systemd service](how-it-works.md#the-background-process), and deletes its settings and stored frames. Files of your own in its folders stay.

**2. Remove the program**, depending on how you installed it:

| Installed with | Remove it with |
|:--|:--|
| the installer | `rm ~/.local/bin/cimate` |
| `cargo install` | `cargo uninstall cimate` |

**3. Close every Kitty window** and open it again, if you used Kitty.

Two things to know:

- The installer adds `~/.local/bin` to your `PATH` if it was missing, and `cimate uninstall` takes that back. If another program in that folder is not found afterwards, add the folder to your `PATH` yourself.
- After a build from source, Cargo keeps a copy of the source code in `~/.cargo/git/checkouts/cimate-*` and `~/.cargo/git/db/cimate-*`. You can delete these folders. Leave `~/.cargo/registry` alone, other Rust projects use it.

To keep `cimate` in one terminal and remove it from the other, see [Kitty](kitty.md#remove-it-from-kitty-only) or [Ghostty](ghostty.md#remove-it-from-ghostty-only).
