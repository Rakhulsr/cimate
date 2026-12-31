mod canvas;
mod size;

use std::{
    fs,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

use image::{
    DynamicImage, GenericImageView, ImageEncoder, ImageFormat, ImageResult, Rgba,
    codecs::png::{CompressionType, FilterType, PngEncoder},
};

use crate::{
    Error, Result,
    ascii::{AsciiGrid, Pitch, SAMPLE_COLUMNS, SAMPLE_ROWS},
    config::{Config, base_directory},
    decoder::Source,
    file,
    theme::Fit,
};
pub use canvas::draw;
pub use size::Size;

pub fn visible_detail(image: (u32, u32), config: &Config) -> (u32, u32) {
    let (columns, rows) = config.size.cells(image, &config.theme);
    let height = u32::from(rows.get()) * SAMPLE_ROWS;
    let most_wide = u32::from(columns.get()) * SAMPLE_COLUMNS * 2;
    let aspect = match config.theme.layout.fit {
        Fit::Cover => {
            f64::from(columns.get()) / f64::from(rows.get()) * Pitch::of(&config.theme).aspect()
        }
        Fit::Contain => f64::from(image.0.max(1)) / f64::from(image.1.max(1)),
    };
    let width = (f64::from(height) * aspect).round() as u32;
    (width.clamp(1, most_wide), height)
}

pub fn render<I>(image: I, config: &Config) -> DynamicImage
where
    I: GenericImageView<Pixel = Rgba<u8>>,
{
    let grid = arrange(&image, config);
    drop(image);
    draw(&grid, config)
}

pub fn compose(source: Source, path: &Path, config: &Config) -> Result<(DynamicImage, bool)> {
    Ok(match source {
        Source::Still(picture) => (render(picture, config), false),
        Source::Moving(mut frames) => {
            let first = frames.next()?.ok_or_else(|| Error::NoFrames {
                path: path.to_owned(),
            })?;
            (render(first.image, &config.while_moving()), true)
        }
    })
}

pub fn arrange<I>(image: &I, config: &Config) -> AsciiGrid
where
    I: GenericImageView<Pixel = Rgba<u8>>,
{
    let (columns, rows) = config.size.cells(image.dimensions(), &config.theme);
    AsciiGrid::fill(image, columns, rows, &config.theme)
}

pub fn data_directory() -> Result<PathBuf> {
    Ok(base_directory("XDG_DATA_HOME", ".local/share")?.join("cimate"))
}

pub fn default_path() -> Result<PathBuf> {
    Ok(data_directory()?.join("wallpaper.png"))
}

#[derive(Clone, Copy, Debug)]
pub enum Encoding {
    Quick,
    Small,
}

pub fn encode(wallpaper: &DynamicImage, encoding: Encoding) -> Result<Vec<u8>> {
    let (compression, filter) = match encoding {
        Encoding::Quick => (CompressionType::Fast, FilterType::Adaptive),
        Encoding::Small => (CompressionType::Level(6), FilterType::NoFilter),
    };
    let mut png = Vec::new();
    PngEncoder::new_with_quality(&mut png, compression, filter)
        .write_image(
            wallpaper.as_bytes(),
            wallpaper.width(),
            wallpaper.height(),
            wallpaper.color().into(),
        )
        .map_err(Error::Encode)?;
    Ok(png)
}

pub fn save(wallpaper: &DynamicImage, path: &Path) -> Result<()> {
    let write_error = |source| Error::Write {
        path: path.to_owned(),
        source,
    };
    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory).map_err(|source| write_error(source.into()))?;
    }
    file::replace(path, |file| -> ImageResult<()> {
        let mut writer = BufWriter::new(file);
        wallpaper.write_to(&mut writer, ImageFormat::Png)?;
        Ok(writer.flush()?)
    })
    .map_err(write_error)
}

#[cfg(test)]
mod tests;
