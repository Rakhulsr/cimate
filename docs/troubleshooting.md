# Troubleshooting

Look for the message or the problem you see. If the background process has stopped, the reason is in `~/.local/share/cimate/player.log`.

## Error messages

| Message | What to do |
|:--|:--|
| `cannot reach Kitty` | Run `cimate init kitty`, close **every** Kitty window and open it again. Kitty opens its connection for `cimate` only when it starts |
| `Kitty did not accept it` | The same steps. If the message stays, a line after `include cimate.conf` in `kitty.conf` replaces `allow_remote_control` or `remote_control_password`, see [Remote control](kitty.md#remote-control-for-other-tools) |
| `cannot run kitten` | `kitten` comes with Kitty. Add the folder it is in to your `PATH` |
| `Ghostty is not set up yet` | Run `cimate init ghostty`, then convert again |
| `cannot find Ghostty` | Install Ghostty, or add the folder it is in to your `PATH` |
| `cannot tell whether this terminal is Kitty or Ghostty` | One terminal was opened from the other. Name the one you mean: `cimate init kitty` or `cimate init ghostty` |
| `cannot run ffmpeg` | Install `ffmpeg` with the package manager of your distribution. Images work without it |
| `config.toml is not valid` | The message names the line with the mistake. Correct it and save |

## The wallpaper does not appear

- **In Kitty:** was every window closed after the first `cimate init`? One window that stays open keeps the old Kitty running.
- **In Ghostty:** a `config-file` after the line of `cimate` may set another `background-image`. A Ghostty started with another `XDG_CONFIG_HOME` than the shell that ran `cimate` does not find the wallpaper.
- **After `cimate off`:** run `cimate on`.
- **On a server you reached with `ssh`:** run `cimate` on your own computer. On the server it cannot reach your terminal.

`cimate` also works inside tmux.

## Saving config.toml changes nothing

1. Run `cimate config`. If the file has a mistake, it names the line.
2. If it prints your settings, run `cimate off` and `cimate on` to start the background process again.
3. If nothing changes, read `~/.local/share/cimate/player.log`. The image may have been moved or deleted.

## A video stands still

Run `cimate off` and `cimate on` to start it now. If it stands still again the next time you open the terminal:

- **In Ghostty:** run `cimate init ghostty` once. It installs a service that needs systemd and says so if there is none. `systemctl --user status cimate` shows whether the service is running.
- **In Kitty:** run `cimate init kitty`, close every Kitty window and open it again. This is needed once after version 0.2.1 or older.

## A video is slow or uses much processor time

Show fewer frames, for example with `cimate config fps 5`. Ghostty shows at most 5 frames per second, whatever `fps` says, see [Limits](ghostty.md#limits).

## A new version behaves like the old one

The process of the old version is still running. Run `cimate off` and `cimate on`.

## Report a problem

[Open an issue](https://github.com/Rakhulsr/cimate/issues) with what you did, what happened, and the output of `cimate --version` and of `kitty --version` or `ghostty --version`.
