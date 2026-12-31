# Ghostty

This page covers what is special about Ghostty. For the first steps see [Getting started](../README.md#getting-started). You need Ghostty 1.2.0 or newer on Linux.

## What `cimate init` changes

It works in `$XDG_CONFIG_HOME/ghostty`, or `~/.config/ghostty` by default, on the file `config.ghostty` if it exists and on `config` otherwise:

- It copies the file to the same name with `.cimate-bak` at the end.
- It adds one line, `config-file = ?/home/you/.local/share/cimate/ghostty.conf`.

It also installs a systemd service of your user, `~/.config/systemd/user/cimate.service`. The service starts the [background process](how-it-works.md#the-background-process) when Ghostty is opened, so a video plays again after a restart of the computer.

Nothing else in your config is changed. The included file names the wallpaper and lets it cover the window. `cimate` replaces it with every new wallpaper and tells the open windows to reload their configuration, so Ghostty does not have to be restarted.

While `cimate` is on, its wallpaper is shown instead of a `background-image` of your own. After `cimate off` yours is shown again.

## Limits

- **A video shows at most 5 frames per second**, whatever `fps` says. Ghostty can only change the image by loading its whole configuration again. In our tests with a wallpaper of `1280x720` that took 20 to 30% of one processor core per window. A lower `fps` costs less.
- **Without systemd a video stands still after you reopen Ghostty**, and a saved `config.toml` is not applied. Run `cimate off` and `cimate on`.
- **Key sequences such as `ctrl+a>n` do not work while a video plays**, because a reload ends a sequence that is not finished. Single shortcuts and typing are not affected.
- **A video goes on without a window** if Ghostty keeps running, for example with `quit-after-last-window-closed = false`. Run `cimate off` to end it.
- **A video needs `XDG_RUNTIME_DIR`**, which most distributions set. Without it only the first frame is shown.

## Hide "Reloaded the configuration"

Ghostty shows this message for a moment when the wallpaper changes. To hide it, add this line to the config of Ghostty:

```
app-notifications = no-config-reload
```

While a video plays, `cimate` hides the message itself. It replaces your `app-notifications` during that time and gives it back afterwards.

## Remove it from Ghostty only

To remove `cimate` completely, use [`cimate uninstall`](usage.md#remove-cimate) instead.

1. Run `cimate off`.
2. Delete the `config-file` line of `cimate` from the config of Ghostty, and the copy that ends in `.cimate-bak`.
3. Delete `~/.local/share/cimate/ghostty.conf`.
4. Run `systemctl --user disable --now cimate` and delete `~/.config/systemd/user/cimate.service`.
5. Run `cimate on` to show the wallpaper in Kitty again.
