# Kitty

[What `cimate init` changes](#what-cimate-init-changes) | [The background process](#the-background-process) | [Troubleshooting](#troubleshooting) | [Uninstall](#uninstall)

## What `cimate init` changes

Run it inside Kitty, or run `cimate init kitty` in any terminal. In a terminal that is neither Kitty nor Ghostty, `cimate init` sets up Kitty.

It writes `config.toml`, the one beside the program if there is one, and moves settings of version 0.2.0 into it. A file that would stay the same is not written. It draws nothing itself; a running [background process](#the-background-process) applies what it wrote.

For Kitty it works in `$KITTY_CONFIG_DIRECTORY`, or `~/.config/kitty` by default:

- writes `cimate.conf` and `cimate.sh`, replacing earlier ones if they differ;
- adds `include cimate.conf` to `kitty.conf` if it is not there, after copying the original to `kitty.conf.cimate-bak`.

| Line in `cimate.conf` | Why |
|:--|:--|
| `allow_remote_control password` | lets `cimate` talk to Kitty |
| `remote_control_password "" set-background-image` | limits that to changing the background image |
| `listen_on unix:cimate` | the socket through which the background process reaches Kitty, with the same limit; read by Kitty only when it starts |
| `geninclude cimate.sh` | runs `cimate.sh`, which starts the [background process](#the-background-process) when Kitty is opened |
| `background_image <wallpaper>` | shows the wallpaper in new windows |
| `background_image_layout cscaled` | covers the window without distortion |
| `background_image_linear yes` | keeps the glyphs smooth when scaled |
| `resize_debounce_time 0` | redraws at once during a resize, so no part of the window flashes black; programs in the terminal redraw more often meanwhile |
| `background_tint 0.0` | no dimming by Kitty, `brightness` does it |

Kitty reloads its configuration when these files change, which sets a zoomed font back to `font_size`. Running `cimate init` again changes nothing and leaves the zoom alone.

Because the include is the last line, these values replace earlier ones. If you already allow remote control for other tools, this narrows it: list the actions they need together with `set-background-image` on a line of your own after the include, for example `remote_control_password "" set-background-image ls`. Without `set-background-image`, Kitty refuses the wallpaper. Leave `listen_on` as it is; `cimate.sh` looks for Kitty at that address.

## The background process

While Kitty is open, one background process keeps a video moving in every Kitty and draws the wallpaper again when [`config.toml` is saved](config.md#where-the-settings-are). It is there for still images too, where it sleeps between saves and uses no processor time.

- It ends when the last Kitty is closed, or the last Ghostty if [that is set up](ghostty.md) too. Nothing of `cimate` runs after that.
- When Kitty is opened, `cimate.sh` starts it with the last file, also after a restart of the computer. A `config.toml` changed in the meantime is applied. Another Kitty opened later uses the same process.
- If the file was moved or deleted, or its drive is not mounted yet, the wallpaper stays as it was and the reason is in `~/.local/share/cimate/player.log`. It is tried again when `config.toml` is changed, or when Kitty is opened after all its windows were closed.
- A file whose name is not valid UTF-8 or contains a line break is not remembered.
- `cimate.sh` holds the path of the program that ran `cimate init`, and the values of `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_CACHE_HOME` if they were set. Run `cimate init` again after changing one of these.
- `cimate off` ends it and removes the wallpaper from every Kitty, without changing a setting. It is not started again until `cimate on` or the next `cimate convert`. `cimate.conf` still names the wallpaper, so a Kitty opened meanwhile may show it for a moment. If a running Kitty refuses or does not answer, `cimate off` says that the wallpaper may still be visible there.
- It needs a Kitty that was started after the first `cimate init`. Without one, a still image is drawn once and nothing stays behind, and a video is refused.

## Troubleshooting

**`cannot reach Kitty; run cimate init kitty, close every Kitty window and open it again`.** Kitty opens the socket that a video needs only when it starts. Closing one window is not enough while others of the same Kitty are open. The message also appears when a video is converted in another terminal.

**`wallpaper saved to ..., but Kitty did not accept it`.** Kitty does not allow remote control. Run `cimate init kitty` and restart Kitty. If it stays, a line after `include cimate.conf` in `kitty.conf` may replace `allow_remote_control` or `remote_control_password`.

**`cannot run kitten`.** `kitten` comes with Kitty and has to be in `PATH`.

**`cannot run ffmpeg, install it to use a video`.** Install `ffmpeg` with the package manager of your distribution. Images work without it.

**Saving `config.toml` changes nothing.** Look at `~/.local/share/cimate/player.log`: it names the line with the mistake, or says that the image was moved or deleted. If it is empty, run `cimate convert` again.

**A video does not move after Kitty was closed or the computer restarted.** Settings written by version 0.2.1 or older do not start it again. Run `cimate init kitty` once with the current version, close every Kitty window and open it again.

**A new version behaves like the old one.** The process of the old version keeps running after an update. Run `cimate convert` again to replace it.

**The wallpaper is hard to see, or text is hard to read.** Raise or lower `brightness`, for example `cimate config brightness 30`.

## Uninstall

1. Remove `include cimate.conf` from `kitty.conf`, delete `cimate.conf` and `cimate.sh` next to it, and restart Kitty.
2. Run `cimate off` to end the background process. Delete `~/.local/bin/cimate`, or run `cargo uninstall cimate` if it was built from source.
3. Delete `~/.config/cimate`, `~/.local/share/cimate` and `~/.cache/cimate`. The installer may have added a line that loads `~/.config/cimate/env.sh` to `~/.profile`, `~/.bashrc`, `~/.bash_profile` or `~/.zshrc`, and a file `~/.config/fish/conf.d/cimate.env.fish`; remove those too.
