use std::path::{self, Path, PathBuf};

use crate::{
    Error, Result,
    config::{Brightness, Config, FrameRate},
    decoder::{self, Source},
    player,
    terminal::kitty::{self, kitties::Kitties},
    wallpaper::{self, Size},
};

pub fn init() -> Result<PathBuf> {
    let directory = kitty::config_directory()?;
    kitty::init(&directory, &wallpaper::default_path()?)?;
    Ok(directory)
}

pub fn convert(image_path: &Path) -> Result<()> {
    let config_path = Config::default_path()?;
    let mut config = Config::load(&config_path)?;
    if player::is_background_process() {
        return player::play(image_path, &config);
    }
    let image = path::absolute(image_path).map_err(|source| Error::access(image_path, source))?;
    let drawn = draw(image_path, &config)?;
    config.image = Some(image.clone());
    config.save(&config_path)?;
    present(&drawn, &image)
}

pub fn settings() -> Result<Config> {
    Config::load(&Config::default_path()?)
}

pub fn set_brightness(brightness: Brightness) -> Result<()> {
    change(|config| config.brightness = brightness)
}

pub fn set_size(size: Size) -> Result<()> {
    change(|config| config.size = size)
}

pub fn set_frame_rate(frame_rate: FrameRate) -> Result<()> {
    change(|config| config.frame_rate = frame_rate)
}

fn change(apply: impl FnOnce(&mut Config)) -> Result<()> {
    let config_path = Config::default_path()?;
    let mut config = Config::load(&config_path)?;
    apply(&mut config);
    config.save(&config_path)?;
    match &config.image {
        Some(image) => present(&draw(image, &config)?, image),
        None => Ok(()),
    }
}

struct Drawn {
    wallpaper: PathBuf,
    moves: bool,
}

fn draw(image_path: &Path, config: &Config) -> Result<Drawn> {
    let wallpaper = wallpaper::default_path()?;
    let moving_size = config.size.while_moving();
    let (picture, moves) =
        match decoder::open(image_path, moving_size.visible_detail(), config.frame_rate)? {
            Source::Still(picture) => {
                player::stop()?;
                let picture = wallpaper::render(picture, config.size, config.brightness);
                (picture, false)
            }
            Source::Moving(mut frames) => {
                Kitties::own_address()?;
                let first = frames.next()?.ok_or_else(|| Error::NoFrames {
                    path: image_path.to_owned(),
                })?;
                player::stop()?;
                let picture = wallpaper::render(first.image, moving_size, config.brightness);
                (picture, true)
            }
        };
    wallpaper::save(&picture, &wallpaper)?;
    Ok(Drawn { wallpaper, moves })
}

fn present(drawn: &Drawn, image_path: &Path) -> Result<()> {
    kitty::set_background(&drawn.wallpaper)?;
    if drawn.moves {
        player::launch(image_path)?;
    }
    Ok(())
}
