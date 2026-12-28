use std::str::FromStr;

use image::{RgbImage, imageops};

use crate::{
    Error, Result,
    ascii::{AsciiGrid, Converter},
    renderer::Size,
};

const MAX_SIDE: u32 = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resolution(pub Size);

impl FromStr for Resolution {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        let normalized = text.to_ascii_lowercase();
        let (width, height) = match normalized.as_str() {
            "1080p" => (1920, 1080),
            "1440p" => (2560, 1440),
            "4k" | "2160p" => (3840, 2160),
            custom => custom
                .split_once('x')
                .and_then(|(width, height)| {
                    Some((width.parse::<u32>().ok()?, height.parse::<u32>().ok()?))
                })
                .filter(|(width, height)| {
                    (1..=MAX_SIDE).contains(width) && (1..=MAX_SIDE).contains(height)
                })
                .ok_or_else(|| Error::InvalidResolution(text.to_owned()))?,
        };
        Ok(Self(Size { width, height }))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    Contain,
    Cover,
}

pub fn compose(
    image: &RgbImage,
    converter: &Converter,
    canvas: Size,
    cell: Size,
    fit: Fit,
) -> Result<AsciiGrid> {
    let columns = canvas.width / cell.width.max(1);
    let rows = canvas.height / cell.height.max(1);
    if columns == 0 || rows == 0 {
        return Err(Error::FontTooLarge {
            width: canvas.width,
            height: canvas.height,
        });
    }
    let area = Size {
        width: columns * cell.width,
        height: rows * cell.height,
    };
    Ok(match fit {
        Fit::Cover => converter.convert(&crop_to_aspect(image, area), columns, rows),
        Fit::Contain => {
            let (width, height) = (image.width() as f32, image.height() as f32);
            let scale = (area.width as f32 / width).min(area.height as f32 / height);
            let used_columns = (width * scale / cell.width as f32).round() as u32;
            let used_rows = (height * scale / cell.height as f32).round() as u32;
            converter
                .convert(
                    image,
                    used_columns.clamp(1, columns),
                    used_rows.clamp(1, rows),
                )
                .centered_in(columns, rows)
        }
    })
}

fn crop_to_aspect(image: &RgbImage, target: Size) -> RgbImage {
    let (width, height) = (u64::from(image.width()), u64::from(image.height()));
    let (target_width, target_height) = (u64::from(target.width), u64::from(target.height));
    let crop_width = (height * target_width / target_height).clamp(1, width) as u32;
    let crop_height = (width * target_height / target_width).clamp(1, height) as u32;
    let left = (image.width() - crop_width) / 2;
    let top = (image.height() - crop_height) / 2;
    imageops::crop_imm(image, left, top, crop_width, crop_height).to_image()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ascii::{ColorMode, charset::Charset};

    const CELL: Size = Size {
        width: 10,
        height: 20,
    };
    const CANVAS: Size = Size {
        width: 1920,
        height: 1080,
    };

    fn converter() -> Converter {
        Converter {
            charset: Charset::standard(),
            color: ColorMode::Source,
        }
    }

    #[test]
    fn parses_presets_and_custom_sizes() {
        for (text, width, height) in [
            ("1080p", 1920, 1080),
            ("1440p", 2560, 1440),
            ("4K", 3840, 2160),
            ("800x600", 800, 600),
        ] {
            assert_eq!(
                text.parse::<Resolution>().unwrap().0,
                Size { width, height }
            );
        }
    }

    #[test]
    fn rejects_invalid_sizes() {
        for text in ["", "x", "0x10", "10x", "9000x10", "-1x5", "720"] {
            assert!(text.parse::<Resolution>().is_err(), "{text}");
        }
    }

    #[test]
    fn both_fits_fill_the_canvas_grid() {
        let image = RgbImage::from_pixel(100, 100, image::Rgb([255; 3]));
        for fit in [Fit::Contain, Fit::Cover] {
            let grid = compose(&image, &converter(), CANVAS, CELL, fit).unwrap();
            assert_eq!((grid.columns(), grid.rows()), (192, 54));
        }
    }

    #[test]
    fn contain_leaves_bars_and_cover_does_not() {
        let image = RgbImage::from_pixel(100, 100, image::Rgb([255; 3]));
        let corner = |fit| {
            compose(&image, &converter(), CANVAS, CELL, fit)
                .unwrap()
                .get(0, 0)
                .unwrap()
                .glyph
        };
        assert_eq!(corner(Fit::Contain), ' ');
        assert_eq!(corner(Fit::Cover), '@');
    }

    #[test]
    fn crop_keeps_the_target_aspect() {
        let target = Size {
            width: 200,
            height: 100,
        };
        assert_eq!(
            crop_to_aspect(&RgbImage::new(100, 100), target).dimensions(),
            (100, 50)
        );
        assert_eq!(
            crop_to_aspect(&RgbImage::new(400, 100), target).dimensions(),
            (200, 100)
        );
    }

    #[test]
    fn huge_fonts_are_rejected() {
        let canvas = Size {
            width: 5,
            height: 5,
        };
        let image = RgbImage::new(1, 1);
        assert!(compose(&image, &converter(), canvas, CELL, Fit::Cover).is_err());
    }
}
