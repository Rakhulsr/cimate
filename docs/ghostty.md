# Ghostty

[What `cimate init ghostty` changes](#what-cimate-init-ghostty-changes) | [Differences from Kitty](#differences-from-kitty) | [Troubleshooting](#troubleshooting) | [Uninstall](#uninstall)

You need Ghostty 1.2.0 or newer on Linux; it was tested with 1.4.0.

```sh
cimate init ghostty
cimate convert picture.jpg
```

Open windows show the wallpaper at once, Ghostty does not have to be restarted. Kitty and Ghostty can both be set up; `convert`, `config`, `on` and `off` then change both.

## What `cimate init ghostty` changes

Kitty and Ghostty share one [`config.toml`](config.md#where-the-settings-are). If it exists already, for example because Kitty was set up first, nothing is asked and Ghostty takes the same settings. Otherwise `cimate init ghostty` asks for them, and it asks again when you run it a second time to change them.

For Ghostty it works in `$XDG_CONFIG_HOME/ghostty`, or `~/.config/ghostty` by default:

- adds one line, `config-file = ?~/.local/share/cimate/ghostty.conf` with the full path, to `config.ghostty` if that file exists and to `config` otherwise;
- copies the original to the same name with `.cimate-bak` first.

The included file names the wallpaper and lets it cover the window. It holds no settings of `cimate`, and nothing else in your config is changed. `cimate` replaces it with every new wallpaper and tells the open Ghostty windows to reload their configuration. While `cimate` is on, it wins over a `background-image` of your own; after `cimate off` yours is shown again.

Inside Ghostty plain `cimate init` does the same. The name is needed only in another terminal.

## Differences from Kitty

- **A video moves with at most 5 frames per second**, whatever `fps` says. Ghostty can only change the image by loading its whole configuration again. With a 1280x720 wallpaper that took 20 to 30% of one processor core per window in our tests. A lower `fps` costs less.
- **Key sequences do not work while a video moves.** A reload ends a sequence of keys that was started but not finished, such as `ctrl+a>n`. Single shortcuts and typing are not affected.
- **Ghostty reports a change.** It shows "Reloaded the configuration" for a moment when the wallpaper changes. While a video moves, `cimate` replaces your `app-notifications` to hide that, and gives it back afterwards. To hide it always, add this to the config of Ghostty:

  ```
  app-notifications = no-config-reload
  ```

- **Ghostty cannot start the background process when it is opened**, Kitty can. `cimate convert`, `cimate on` and a changed `cimate config` start it, and it stays while a Kitty or Ghostty is open. After opening only Ghostty the wallpaper is there, but a video stands still and a saved `config.toml` is not applied. Run `cimate off` and `cimate on` to start it.

A Ghostty that keeps running without a window, for example with `quit-after-last-window-closed = false`, counts as open: a video goes on until `cimate off`.

The frames for Ghostty are kept in memory, in `$XDG_RUNTIME_DIR/cimate`. Without that variable a video shows its first frame.

## Troubleshooting

**`Ghostty is not set up yet`.** `cimate convert` was run in Ghostty before `cimate init`. Run `cimate init ghostty`, then convert again.

**`cannot tell whether this terminal is Kitty or Ghostty`.** One terminal was opened from the other and `TERM` was changed, so the signs of both are present. Nothing was changed. Run `cimate init kitty` or `cimate init ghostty`.

**The wallpaper does not appear.** A `config-file` after the line of `cimate` may set another `background-image`. A Ghostty started with another `XDG_CONFIG_HOME` than the shell that ran `cimate` does not read the wallpaper.

## Uninstall

1. Run `cimate off`.
2. Remove the `config-file` line of `cimate` from the config of Ghostty and delete `~/.local/share/cimate/ghostty.conf`. If you keep using `cimate` in Kitty, run `cimate on` and stop here.
3. Continue with step 2 of [uninstalling](kitty.md#uninstall).
