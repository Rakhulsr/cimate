# Configuration

All settings are in one file, `~/.config/cimate/config.toml`. Kitty and Ghostty both follow it. `cimate init` creates it with a comment above every setting. Every line is optional, and a setting that is left out keeps its default.

- [Change a setting](#change-a-setting)
- [Example](#example)
- [Themes](#themes)
- [Common changes](#common-changes)
- [All settings](#all-settings)
- [Where the file is](#where-the-file-is)

## Change a setting

**In the file.** Open it in any editor, change a value and save. The wallpaper is drawn again in every open window. This needs one `cimate convert` after the setup, because the [background process](how-it-works.md#the-background-process) that notices the change starts with it. After a mistake in the file the wallpaper stays as it was, and `cimate config` names the line.

**In the shell.** Three settings have a command that writes the file for you:

```sh
cimate config brightness 30
cimate config size 2560x1440
cimate config fps 5
```

`cimate config` alone prints their current values and the last image:

```
$ cimate config
brightness 30
size 2560x1440
fps 5
image /home/you/Pictures/wallpaper.jpg
```

**With questions.** `cimate init` asks for the theme, the size, the frames per second and the brightness. You can run it again at any time. Your current values are preselected, and Esc leaves every file as it was.

## Example

This file starts from the `airy` theme, moves its characters closer together and makes the wallpaper brighter than the default:

```toml
theme = "airy"

[wallpaper]
size = "2560x1440"

[ascii]
spacing = 2

[color]
brightness = 30
```

## Themes

A theme is a set of values to start from. A value that you write in `config.toml` replaces the one of the theme.

| `default` | `airy` |
|:-:|:-:|
| ![Small characters in the colors of the image](images/theme-default.png) | ![Characters with room between them](images/theme-airy.png) |
| small characters in the colors of the image | `spacing = 3`, `dark_cutoff = 5` |
| **`chunky`** | **`mono`** |
| ![Large characters](images/theme-chunky.png) | ![Green characters](images/theme-mono.png) |
| `pixel_size = 3` | `charset = "detailed"`, `mode = "mono"`, `tint = "#33FF99"`, `contrast = 1.2` |

The pictures are brighter than the default, which is low to keep text readable.

In the file written by `cimate init` the values that belong to a theme are commented out. Remove the `# ` before a line to use it.

## Common changes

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

## All settings

| Name | Allowed values | Default | What it does |
|:--|:--|:--|:--|
| `theme` | `"default"`, `"airy"`, `"chunky"`, `"mono"` | `"default"` | The look to start from, see [Themes](#themes) |
| **`[wallpaper]`** | | | |
| `size` | `"WIDTHxHEIGHT"`, from `640x360` to `7680x4320` | `"1920x1080"` | Size of the wallpaper in pixels, best the resolution of the screen. A larger one takes longer to draw. Videos are drawn at `1280x720` or smaller |
| `fps` | `1` to `30` | `10` | Frames per second of a video. Fewer cost less processor time. [Ghostty](ghostty.md#limits) shows at most 5 |
| **`[ascii]`** | | | |
| `charset` | `"minimal"`, `"standard"`, `"detailed"`, `"blocks"` | `"standard"` | Which characters are used. `minimal` has five, `blocks` only the densest, `detailed` uses all of them in even areas too |
| `custom_chars` | printable ASCII characters | not set | Your own characters from dark to bright, used instead of `charset` |
| `pixel_size` | `1` and up | `1` | Size of the characters. `1` is 4x8 wallpaper pixels, `2` is 8x16 |
| `spacing` | `0` and up | `0` | Empty wallpaper pixels between the characters |
| `invert` | `true`, `false` | `false` | Dense characters for dark areas and thin ones for bright areas |
| **`[color]`** | | | |
| `mode` | `"original"`, `"grayscale"`, `"mono"` | `"original"` | `mono` draws everything in `tint` |
| `tint` | `"#RRGGBB"` | `"#FFFFFF"` | The color of `mono` |
| `background` | `"terminal"`, `"#RRGGBB"` | `"#000000"` | `terminal` lets the background color of the terminal show |
| `brightness` | `0` to `100` | `15` | `0` is black, `100` is as bright as the image |
| `contrast` | above `0.0` | `1.0` | Above `1.0` is stronger, below is softer |
| `dark_cutoff` | `0` to `100` | `0` | Areas darker than this percentage stay empty |
| **`[layout]`** | | | |
| `fit` | `"cover"`, `"contain"` | `"cover"` | `cover` fills the wallpaper and crops the edges, `contain` shows the whole image |
| `padding` | `0` and up | `0` | Empty characters around the image |
| **`[animation]`** | | | |
| `speed` | `0.1` to `10.0` | `1.0` | Playback speed of videos and animations |

However large `pixel_size`, `spacing` and `padding` are, at least one character is drawn. The font and the position of the image cannot be changed.

## Where the file is

`cimate` uses the first file it finds:

1. `config.toml` in the folder of the `cimate` program
2. `$XDG_CONFIG_HOME/cimate/config.toml`, if that variable is set
3. `~/.config/cimate/config.toml`

The first one is for a program that you carry with its settings. `cimate uninstall` does not delete it.

Settings of version 0.2.0, in `~/.config/cimate/config`, are moved to `config.toml` once. The old file becomes `config.bak`.
