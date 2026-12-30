# Configuration

## Settings

Everything works without a file. `cimate init` asks for the theme, the wallpaper size, the fps and the brightness, writes `config.toml` with a comment for every value and sets up Kitty:

```
$ cimate init
? Theme
> default - small characters in the colors of the image (recommended)
  airy - room between the characters
  chunky - large characters
  mono - one color, green
```

Up, down and enter choose; Esc or Ctrl+C leaves every file as it was. It can be run again at any time: the current values are preselected, and only the answers that differ are written. Without a terminal it asks nothing and keeps the settings, or uses the defaults.

To change more than that, edit the file. It is `$XDG_CONFIG_HOME/cimate/config.toml`, `~/.config/cimate/config.toml` by default. Saving it applies it, see [Saving the file](#saving-the-file). Every line may be left out; a misspelled name or a value outside its range is an error that names the line, and the wallpaper stays as it was.

Three settings can also be changed from the shell, which changes that one value in `config.toml` and redraws the last image right away in every open Kitty:

```
cimate config                      # show the current values
cimate config brightness 30
cimate config size 2560x1440
cimate config fps 5
```

### Saving the file

After `cimate convert`, a background process watches `config.toml`. Save the file in any editor and the wallpaper changes in every open Kitty, without converting again. A save that changes no value does nothing.

- It needs a Kitty that was started after `cimate init`. Without one, a still image is drawn once and nothing stays behind.
- It sleeps between saves and uses no processor time.
- It ends with the computer. It starts again with the next `cimate convert`, or `cimate config` with a value.
- If a save cannot be applied, the wallpaper stays as it was and the reason is in `~/.local/share/cimate/player.log`.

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
| `background` | `"terminal"`, `"#RRGGBB"` | `"#000000"` | `terminal` lets the background color of Kitty show |
| `brightness` | `0` to `100` | `15` | `0` is black, `100` is as bright as the image |
| `contrast` | above `0.0` | `1.0` | Above `1.0` is stronger, below is softer |
| `dark_cutoff` | `0` to `100` | `0` | Areas darker than this percentage stay empty |
| **`[layout]`** | | | |
| `fit` | `"cover"`, `"contain"` | `"cover"` | `cover` fills the wallpaper and crops the edges, `contain` shows the whole image |
| `padding` | `0` and up | `0` | Empty characters around the image |
| **`[animation]`** | | | |
| `speed` | `0.1` to `10.0` | `1.0` | Playback speed of videos and animations |

However large `pixel_size`, `spacing` and `padding` are, at least one character is drawn.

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

A `config.toml` in the folder of the `cimate` program is used instead of the one in `~/.config/cimate`.

## Other files

The path of the last image is in `$XDG_DATA_HOME/cimate/state`, `~/.local/share/cimate/state` by default. Settings of version 0.2.0 in `~/.config/cimate/config` are moved to `config.toml` once, and the old file becomes `config.bak`.

## How the wallpaper meets the window

The wallpaper always covers the whole window. Kitty scales it and crops the edges around the center, following the window while it is resized. The image is first cropped the same way to the shape of `size`, or shown whole with `fit = "contain"`.

With the default `pixel_size` and `spacing` a glyph is 4x8 pixels of the wallpaper, so `1920x1080` holds 480 x 135 glyphs. Kitty scales the glyphs together with the picture.

A larger `size` takes longer to draw and makes a larger file.

## Moving wallpapers

A video, animated GIF or animated WebP is drawn frame by frame by one background process:

- It shows at most `fps` frames per second, at `size` but no larger than `1280x720`. The other settings apply as usual.
- It moves in every open Kitty, also in one opened later or started separately. A Kitty that was started before the first `cimate init` has to be restarted.
- While no Kitty is open the process sleeps: it draws nothing and uses no processor time. It continues when a Kitty is opened.
- It is replaced when `cimate convert` is given another file, and ends with the computer. After a restart a new Kitty shows the first frame until `cimate convert` is run again.
- If it stops on its own, the reason is in `~/.local/share/cimate/player.log`.

The first round is drawn while it plays and stored in `$XDG_CACHE_HOME/cimate`, `~/.cache/cimate` by default. After that `ffmpeg` ends and the stored frames are shown again and again, which costs far less. They are also used the next time the same file is converted with the same settings.

Only the last moving wallpaper is stored, up to 256 MB. That is about three minutes of video with the default settings, and less with a higher `brightness`, `size` or `fps`. A longer one is drawn anew all the time, with `ffmpeg` running. The folder can be deleted at any time.

What it costs is in [benchmark.md](benchmark.md#moving-wallpapers).

## Not configurable

The font and the position of the image.

## What `cimate init` changes

It writes `config.toml`, the one beside the program if there is one, and moves settings of version 0.2.0 into it. A file that would stay the same is not written. `init` draws nothing itself; a running background process applies what it wrote.

For Kitty it works in `$KITTY_CONFIG_DIRECTORY`, or `~/.config/kitty` by default:

- writes `cimate.conf`, replacing an earlier one if it differs;
- adds `include cimate.conf` to `kitty.conf` if it is not there, after copying the original to `kitty.conf.cimate-bak`.

| Line in `cimate.conf` | Why |
|:--|:--|
| `allow_remote_control password` | lets `cimate` talk to Kitty |
| `remote_control_password "" set-background-image` | limits that to changing the background image |
| `listen_on unix:cimate` | the socket through which the background process reaches Kitty, with the same limit; read by Kitty only when it starts |
| `background_image <wallpaper>` | shows the wallpaper in new windows |
| `background_image_layout cscaled` | covers the window without distortion |
| `background_image_linear yes` | keeps the glyphs smooth when scaled |
| `resize_debounce_time 0` | redraws at once during a resize, so no part of the window flashes black; programs in the terminal redraw more often meanwhile |
| `background_tint 0.0` | no dimming by Kitty, `brightness` does it |

Kitty reloads its configuration when these files change, which sets a zoomed font back to `font_size`. Running `cimate init` again changes nothing and leaves the zoom alone.

Because the include is the last line, these values replace earlier ones. If you already allow remote control for other tools, this narrows it: add the actions they need to a `remote_control_password` line of your own after the include.

## Uninstall

1. Remove `include cimate.conf` from `kitty.conf`, delete `cimate.conf` next to it, and restart Kitty.
2. Run `pkill cimate` to end the background process. Delete `~/.local/bin/cimate`, or run `cargo uninstall cimate` if it was built from source.
3. Delete `~/.config/cimate`, `~/.local/share/cimate` and `~/.cache/cimate`. The installer may have added a line that loads `~/.config/cimate/env.sh` to `~/.profile`, `~/.bashrc`, `~/.bash_profile` or `~/.zshrc`, and a file `~/.config/fish/conf.d/cimate.env.fish`; remove those too.
