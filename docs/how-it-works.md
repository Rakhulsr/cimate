# How it works

This page explains what `cimate` does behind the scenes. You do not need it to use `cimate`.

## From an image to a wallpaper

`cimate convert` crops the image to the shape of `size`, divides it into small cells and picks for each cell the ASCII character that matches its shape and brightness best. Every character gets one color. The result is saved as a picture, and the terminal shows it behind the text.

With the default settings a character is 4x8 pixels, so a wallpaper of `1920x1080` holds 480 x 135 characters. The terminal scales the picture to the window and crops the edges around the center.

## The background process

Kitty and Ghostty cannot play a video or notice a change in `config.toml` by themselves. One background process does both, for all windows of both terminals.

- **It starts** with `cimate convert`, with `cimate on`, when `cimate config` changes a value, and when Kitty or Ghostty is opened, also after a restart of the computer.
- **It ends** with `cimate off`, or when the last window of Kitty and Ghostty is closed. A Ghostty that keeps running without a window counts as open.
- **For a still image** it sleeps between changes of `config.toml` and uses no processor time.
- **After `cimate off`** it is not started again until `cimate on` or `cimate convert`.
- **If the image was moved or deleted**, the wallpaper stays as it was. The process tries again when `config.toml` is changed or the terminal is opened again.

Kitty starts the process itself, with a line in its config. Ghostty has no such setting, so `cimate init ghostty` installs a small systemd service, `cimate.service`. It starts when you log in and sleeps until Ghostty is opened. It used 2 MB of memory in our tests. Without systemd, run `cimate off` and `cimate on` after you reopen Ghostty.

A Kitty that was started before the first `cimate init` cannot be reached by the process. A still image is then drawn once, and a video is refused.

## How a video is played

The video is drawn frame by frame, at `size` but no larger than `1280x720`, with at most `fps` frames per second.

The first round is drawn while it plays, and the frames are stored in `~/.cache/cimate`. After that `ffmpeg` ends and the stored frames are shown again and again, which costs far less. They are also used the next time the same file is converted with the same settings.

Only the last video is stored, up to 256 MB. That is about three minutes with the default settings, and less with a higher `brightness`, `size` or `fps`. A longer video is drawn anew in every round, with `ffmpeg` running.

## Files

| Path | What it holds |
|:--|:--|
| `~/.config/cimate/config.toml` | your [settings](config.md) |
| `~/.local/share/cimate/wallpaper.png` | the wallpaper, for a video its first frame |
| `~/.local/share/cimate/state` | the path of the last image or video, and whether `cimate` is off |
| `~/.local/share/cimate/player.log` | why the background process stopped or could not apply a change |
| `~/.local/share/cimate/ghostty.conf` | what Ghostty reads, once it is set up |
| `~/.local/share/cimate/ghostty-*.png` | the wallpaper and the one before it, for Ghostty |
| `~/.cache/cimate` | the frames of the last video, can be deleted at any time |
| `$XDG_RUNTIME_DIR/cimate` | the latest frames of a video, for Ghostty, kept in memory |

`$XDG_CONFIG_HOME`, `$XDG_DATA_HOME` and `$XDG_CACHE_HOME` replace `~/.config`, `~/.local/share` and `~/.cache` if they are set. A path that is not valid UTF-8 or contains a line break is not remembered in `state`.

What `cimate init` adds to the config of your terminal is on the pages for [Kitty](kitty.md#what-cimate-init-changes) and [Ghostty](ghostty.md#what-cimate-init-changes). `cimate uninstall` removes all of it. `cimate` does not connect to the internet.
