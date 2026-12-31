use std::path::{Path, PathBuf};

use crate::{
    Error, Result,
    config::Config,
    decoder::{self, Source},
    player,
    terminal::{
        Terminal, ghostty,
        kitty::{self, kitties::Kitties},
    },
    wallpaper,
};

pub(super) fn name_own_terminal(error: Error) -> Error {
    let is_about_kitty = matches!(
        error,
        Error::NoKittySocket | Error::Kitten(_) | Error::KittyRefused { .. }
    );
    let is_new_to_ghostty = matches!(Terminal::current(), Ok(Some(Terminal::Ghostty)))
        && matches!(ghostty::is_set_up(), Ok(false));
    if is_about_kitty && is_new_to_ghostty {
        Error::GhosttyNotSetUp
    } else {
        error
    }
}

pub(super) struct Drawn {
    wallpaper: PathBuf,
    config: Config,
    moves: bool,
}

pub(super) fn draw(image_path: &Path, config: Config) -> Result<Drawn> {
    let wallpaper = wallpaper::default_path()?;
    let source = decoder::open(image_path, &config.while_moving())?;
    let needs_socket = !ghostty::is_set_up()? || kitty::is_inside_kitty_without_socket();
    if needs_socket && matches!(source, Source::Moving(_)) {
        Kitties::own_address()?;
    }
    let (picture, moves) = wallpaper::compose(source, image_path, &config)?;
    player::stop()?;
    wallpaper::save(&picture, &wallpaper)?;
    Ok(Drawn {
        wallpaper,
        config,
        moves,
    })
}

pub(super) fn present(drawn: &Drawn, image_path: &Path) -> Result<()> {
    if ghostty::is_set_up()? {
        return present_everywhere(drawn, image_path);
    }
    let is_shown = kitty::set_background(&drawn.wallpaper);
    if drawn.moves {
        is_shown?;
        let kitty = Kitties::own_address()?;
        return player::launch(image_path, Some(&drawn.config), true, Some(&kitty)).map(drop);
    }
    let _ = kitty::share_background(&drawn.wallpaper);
    if Kitties::can_reach_own()
        && let Ok(kitty) = Kitties::own_address()
    {
        let _ = player::launch(image_path, Some(&drawn.config), false, Some(&kitty));
    }
    is_shown
}

fn present_everywhere(drawn: &Drawn, image_path: &Path) -> Result<()> {
    ghostty::show(&drawn.wallpaper)?;
    let kitty = kitty::restore_background(&drawn.wallpaper).map_err(|error| match error {
        Error::FrameRefused { .. } => Error::KittyRefused {
            image: drawn.wallpaper.clone(),
        },
        error => error,
    })?;
    if kitty.is_none() && ghostty::running()?.is_none() {
        return Ok(());
    }
    let launched = player::launch(
        image_path,
        Some(&drawn.config),
        drawn.moves,
        kitty.as_deref(),
    );
    if drawn.moves {
        launched.map(drop)
    } else {
        Ok(())
    }
}
