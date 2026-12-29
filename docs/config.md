# Configuration

## Settings

| Setting | Allowed values | Default | What it does |
|:--|:--|:--|:--|
| `brightness` | whole number from `0` to `100` | `15` | How bright the wallpaper is. `0` is black, `100` is as bright as the image |
| `size` | `WIDTHxHEIGHT`, from `640x360` to `7680x4320` | `1920x1080` | Size of the wallpaper in pixels. Use the resolution of the screen |
| `fps` | whole number from `1` to `30` | `10` | Frames per second of a [moving wallpaper](#moving-wallpapers). Fewer cost less processor time |

```
cimate config                      # show the current values
cimate config brightness 30
cimate config size 2560x1440
cimate config fps 5
```

A change redraws the last converted image right away. A value outside the allowed range is rejected and the old value stays.

The settings and the path of the last converted image are stored in `$XDG_CONFIG_HOME/cimate/config`, `~/.config/cimate/config` by default.

## How the wallpaper meets the window

The wallpaper always covers the whole window. Kitty scales it and crops the edges around the center, following the window while it is resized. The image is first cropped the same way to the shape of `size`.

Every glyph is 4x8 pixels of the wallpaper, so `1920x1080` holds 480 x 135 glyphs. Kitty scales the glyphs together with the picture.

A larger `size` takes longer to draw and makes a larger file.

## Moving wallpapers

A video, animated GIF or animated WebP is drawn frame by frame by one background process:

- It shows at most `fps` frames per second, at `size` but no larger than `1280x720`. `brightness` applies as usual.
- It moves in every open Kitty, also in one opened later or started separately. A Kitty that was started before the first `cimate init` has to be restarted.
- While no Kitty is open the process sleeps: it draws nothing and uses no processor time. It continues when a Kitty is opened.
- It ends when `cimate convert` is given another file, and with the computer. After a restart a new Kitty shows the first frame until `cimate convert` is run again.
- If it stops on its own, the reason is in `~/.local/share/cimate/player.log`.

The first round is drawn while it plays and stored in `$XDG_CACHE_HOME/cimate`, `~/.cache/cimate` by default. After that `ffmpeg` ends and the stored frames are shown again and again, which costs far less. They are also used the next time the same file is converted with the same settings.

Only the last moving wallpaper is stored, up to 256 MB. That is about three minutes of video with the default settings, and less with a higher `brightness`, `size` or `fps`. A longer one is drawn anew all the time, with `ffmpeg` running. The folder can be deleted at any time.

What it costs is in [benchmark.md](benchmark.md#moving-wallpapers).

## Not configurable

Glyph size and font, the background color and the position of the image.

## What `cimate init` changes in Kitty

It works in `$KITTY_CONFIG_DIRECTORY`, or `~/.config/kitty` by default:

- writes `cimate.conf`, replacing an earlier one if it differs;
- adds `include cimate.conf` to `kitty.conf` if it is not there, after copying the original to `kitty.conf.cimate-bak`.

| Line in `cimate.conf` | Why |
|:--|:--|
| `allow_remote_control password` | lets `cimate` talk to Kitty |
| `remote_control_password "" set-background-image` | limits that to changing the background image |
| `listen_on unix:cimate` | the socket through which a moving wallpaper reaches Kitty, with the same limit; read by Kitty only when it starts |
| `background_image <wallpaper>` | shows the wallpaper in new windows |
| `background_image_layout cscaled` | covers the window without distortion |
| `background_image_linear yes` | keeps the glyphs smooth when scaled |
| `resize_debounce_time 0` | redraws at once during a resize, so no part of the window flashes black; programs in the terminal redraw more often meanwhile |
| `background_tint 0.0` | no dimming by Kitty, `brightness` does it |

Kitty reloads its configuration when these files change, which sets a zoomed font back to `font_size`. Running `cimate init` again changes nothing and leaves the zoom alone.

Because the include is the last line, these values replace earlier ones. If you already allow remote control for other tools, this narrows it: add the actions they need to a `remote_control_password` line of your own after the include.

## Uninstall

1. Remove `include cimate.conf` from `kitty.conf`, delete `cimate.conf` next to it, and restart Kitty.
2. Run `pkill cimate` to end a moving wallpaper. Delete `~/.local/bin/cimate`, or run `cargo uninstall cimate` if it was built from source.
3. Delete `~/.config/cimate`, `~/.local/share/cimate` and `~/.cache/cimate`. The installer may have added a line that loads `~/.config/cimate/env.sh` to `~/.profile`, `~/.bashrc`, `~/.bash_profile` or `~/.zshrc`, and a file `~/.config/fish/conf.d/cimate.env.fish`; remove those too.
