# Configuration

[Where the settings are](#where-the-settings-are) | [All settings](#all-settings) | [Themes](#themes) | [Size of the wallpaper](#size-of-the-wallpaper) | [Moving wallpapers](#moving-wallpapers) | [Other files](#other-files)

## Where the settings are

The settings are in `~/.config/cimate/config.toml`, or `$XDG_CONFIG_HOME/cimate/config.toml` if that is set. Everything works without the file. There are three ways to change it.

**Answer questions.** `cimate init` asks for the theme, the wallpaper size, the fps and the brightness, writes the file with a comment for every value and sets up the terminal it runs in, [Kitty](kitty.md#what-cimate-init-changes) or [Ghostty](ghostty.md#what-cimate-init-ghostty-changes):

```
$ cimate init
? Theme
> default - small characters in the colors of the image (recommended)
  airy - room between the characters
  chunky - large characters
  mono - one color, green
```

Up, down and enter choose; Esc or Ctrl+C leaves every file as it was. If `config.toml` exists and a second terminal is set up, nothing is asked: both terminals use the same file. It can be run again at any time: the current values are preselected, and only the answers that differ are written. Without a terminal it asks nothing and keeps the settings, or uses the defaults.

**Edit the file.** Save it in any editor and the wallpaper changes in every open window, without converting again.

- This needs one `cimate convert` after `cimate init`, because a [background process](kitty.md#the-background-process) watches the file.
- Every line may be left out. A save that changes no value does nothing.
- After a misspelled name or a value outside its range the wallpaper stays as it was. The line with the mistake is named in `~/.local/share/cimate/player.log`.

**Use the shell.** These commands change one value in the file and redraw the last image:

```sh
cimate config                    # show the current values
cimate config brightness 30
cimate config size 2560x1440
cimate config fps 5
```

A `config.toml` in the folder of the `cimate` program is used instead of the one in `~/.config/cimate`.

## All settings

| Name | Allowed values | Default | What it does |
|:--|:--|:--|:--|
| `theme` | `"default"`, `"airy"`, `"chunky"`, `"mono"` | `"default"` | The look to start from, see [Themes](#themes) |
| **`[wallpaper]`** | | | |
| `size` | `"WIDTHxHEIGHT"`, from `640x360` to `7680x4320` | `"1920x1080"` | Size of the wallpaper in pixels. Use the resolution of the screen |
| `fps` | `1` to `30` | `10` | Frames per second of a [moving wallpaper](#moving-wallpapers). Fewer cost less processor time |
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

## Themes

The themes are built in and chosen in `config.toml`:

```toml
theme = "airy"

[ascii]
spacing = 5
```

| Theme | Differs from the defaults above in |
|:--|:--|
| `default` | nothing |
| `airy` | `spacing = 3`, `dark_cutoff = 5` |
| `chunky` | `pixel_size = 3` |
| `mono` | `charset = "detailed"`, `mode = "mono"`, `tint = "#33FF99"`, `contrast = 1.2` |

A value written in `config.toml` replaces the one of the theme, so the example is `airy` with a spacing of 5. In the file written by `cimate init` those values are commented out; remove the `# ` before a line to use it.

## Size of the wallpaper

The wallpaper always covers the whole window. The terminal scales it and crops the edges around the center, following the window while it is resized. The image is first cropped the same way to the shape of `size`, or shown whole with `fit = "contain"`.

With the default `pixel_size` and `spacing` a glyph is 4x8 pixels of the wallpaper, so `1920x1080` holds 480 x 135 glyphs. The terminal scales the glyphs together with the picture.

A larger `size` takes longer to draw and makes a larger file.

## Moving wallpapers

A video, animated GIF or animated WebP is drawn frame by frame by one background process:

- It shows at most `fps` frames per second, at `size` but no larger than `1280x720`. The other settings apply as usual.
- [Ghostty](ghostty.md#differences-from-kitty) shows at most 5 frames per second.
- It moves in every open window of the terminals that are set up, also in one opened later. A Kitty that was started before the first `cimate init` has to be restarted.
- When the last window is closed the process ends. The video starts again from the beginning when [Kitty](kitty.md#the-background-process) is opened. After opening only [Ghostty](ghostty.md#differences-from-kitty), run `cimate off` and `cimate on` to start it.
- It is replaced when `cimate convert` is given another file.
- If it stops on its own, the reason is in `~/.local/share/cimate/player.log`.

The first round is drawn while it plays and stored in `$XDG_CACHE_HOME/cimate`, `~/.cache/cimate` by default. After that `ffmpeg` ends and the stored frames are shown again and again, which costs far less. They are also used the next time the same file is converted with the same settings.

Only the last moving wallpaper is stored, up to 256 MB. That is about three minutes of video with the default settings, and less with a higher `brightness`, `size` or `fps`. A longer one is drawn anew all the time, with `ffmpeg` running. The folder can be deleted at any time.

## Other files

| Path | What it holds |
|:--|:--|
| `~/.local/share/cimate/wallpaper.png` | the wallpaper, for a video its first frame |
| `~/.local/share/cimate/state` | the path of the last image, and whether `cimate` is off |
| `~/.local/share/cimate/empty.png` | what `cimate off` shows in a Kitty it can only reach through `kitten` |
| `~/.local/share/cimate/ghostty.conf` | what Ghostty reads, once it is set up |
| `~/.local/share/cimate/ghostty-*.png` | the wallpaper and the one before it, for Ghostty |
| `$XDG_RUNTIME_DIR/cimate` | the latest frames of a moving wallpaper, for Ghostty |
| `~/.local/share/cimate/player.log` | why the background process could not apply a save or stopped |
| `~/.cache/cimate` | the frames of the last moving wallpaper |

`$XDG_DATA_HOME` and `$XDG_CACHE_HOME` replace `~/.local/share` and `~/.cache` if they are set.

Settings of version 0.2.0 in `~/.config/cimate/config` are moved to `config.toml` once, and the old file becomes `config.bak`.
