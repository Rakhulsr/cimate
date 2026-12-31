# Kitty

This page covers what is special about Kitty. For the first steps see [Getting started](../README.md#getting-started).

## What `cimate init` changes

In a terminal that is neither Kitty nor Ghostty, `cimate init` sets up Kitty too.

It works in `$KITTY_CONFIG_DIRECTORY`, or `~/.config/kitty` by default:

- It copies `kitty.conf` to `kitty.conf.cimate-bak`, then adds the line `include cimate.conf` at the end.
- It writes `cimate.conf` and `cimate.sh`. Running it again replaces them if they differ.

Nothing else in `kitty.conf` is changed. `cimate.conf` contains:

| Line | Why |
|:--|:--|
| `allow_remote_control password` | lets `cimate` talk to Kitty |
| `remote_control_password "" set-background-image` | limits that to changing the background image |
| `listen_on unix:cimate` | the socket through which the [background process](how-it-works.md#the-background-process) reaches Kitty, read only when Kitty starts |
| `geninclude cimate.sh` | runs `cimate.sh`, which starts the background process when Kitty is opened |
| `background_image <wallpaper>` | shows the wallpaper in new windows |
| `background_image_layout cscaled` | covers the window without distortion |
| `background_image_linear yes` | keeps the characters smooth when scaled |
| `resize_debounce_time 0` | redraws at once during a resize, so no part of the window flashes black |
| `background_tint 0.0` | no dimming by Kitty, `brightness` does it |

Because the include is the last line, these values replace earlier ones.

## Remote control for other tools

If other tools control your Kitty, the setup narrows what they may do. List the actions they need together with `set-background-image`, on a line after the include in `kitty.conf`:

```
include cimate.conf
remote_control_password "" set-background-image ls
```

Without `set-background-image` Kitty refuses the wallpaper. Leave `listen_on` as it is, `cimate` looks for Kitty at that address.

## Good to know

- When `cimate init` changes these files, Kitty reloads its configuration, which sets a zoomed font back to `font_size`.
- After `cimate off`, a newly opened Kitty may show the wallpaper for a moment.
- `cimate.sh` holds the path of the program and the values of `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_CACHE_HOME`. Run `cimate init kitty` again after changing one of these.

## Remove it from Kitty only

To remove `cimate` completely, use [`cimate uninstall`](usage.md#remove-cimate) instead.

1. Delete the line `include cimate.conf` from `kitty.conf`.
2. Delete `cimate.conf`, `cimate.sh` and `kitty.conf.cimate-bak` next to it.
3. Close every Kitty window and open it again.
