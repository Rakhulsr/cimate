use std::path::{self, Path, PathBuf};

use crate::{
    Error, Result,
    config::{Brightness, Config},
    decoder,
    terminal::kitty,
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
    config.image =
        Some(path::absolute(image_path).map_err(|source| Error::access(image_path, source))?);
    let wallpaper = draw(image_path, &config)?;
    config.save(&config_path)?;
    kitty::set_background(&wallpaper)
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

fn change(apply: impl FnOnce(&mut Config)) -> Result<()> {
    let config_path = Config::default_path()?;
    let mut config = Config::load(&config_path)?;
    apply(&mut config);
    config.save(&config_path)?;
    match &config.image {
        Some(image) => kitty::set_background(&draw(image, &config)?),
        None => Ok(()),
    }
}

fn draw(image_path: &Path, config: &Config) -> Result<PathBuf> {
    let image = decoder::decode(image_path)?;
    let path = wallpaper::default_path()?;
    wallpaper::save(
        &wallpaper::render(&image, config.size, config.brightness),
        &path,
    )?;
    Ok(path)
}
