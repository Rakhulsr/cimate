use image::{DynamicImage, ImageBuffer, Pixel, Rgb, RgbImage, Rgba, RgbaImage};

use super::Size;
use crate::{
    ascii::{
        AsciiGrid, Pitch,
        font::{self, CELL_WIDTH},
    },
    config::{Brightness, Config},
    theme::Background,
};

pub fn draw(grid: &AsciiGrid, config: &Config) -> DynamicImage {
    let Size { width, height } = config.size;
    match config.theme.color.background {
        Background::Solid(background) => {
            let canvas = RgbImage::from_pixel(width, height, Rgb(background));
            paint(canvas, grid, config, |color, alpha| {
                Rgb(std::array::from_fn(|channel| {
                    let ink = u16::from(color[channel]) * u16::from(alpha);
                    let rest = u16::from(background[channel]) * u16::from(255 - alpha);
                    ((ink + rest) / 255) as u8
                }))
            })
            .into()
        }
        Background::Terminal => {
            let canvas = RgbaImage::new(width, height);
            paint(canvas, grid, config, |[red, green, blue], alpha| {
                Rgba([red, green, blue, alpha])
            })
            .into()
        }
    }
}

fn paint<P>(
    mut canvas: ImageBuffer<P, Vec<u8>>,
    grid: &AsciiGrid,
    config: &Config,
    shade: impl Fn([u8; 3], u8) -> P,
) -> ImageBuffer<P, Vec<u8>>
where
    P: Pixel<Subpixel = u8>,
{
    let (width, height) = canvas.dimensions();
    let pitch = Pitch::of(&config.theme);
    let pixel = config.theme.ascii.pixel_size.get();
    let spacing = config.theme.ascii.spacing.get();
    let start = |cells: u16, pitch: u32, side: u32| {
        let used = u32::from(cells)
            .saturating_mul(pitch)
            .saturating_sub(spacing);
        side.saturating_sub(used) / 2
    };
    let left = start(grid.columns(), pitch.width, width);
    let top = start(grid.rows(), pitch.height, height);
    let block = |origin: u32, offset: u32, side: u32| {
        let first = origin.saturating_add(offset.saturating_mul(pixel));
        first.min(side)..first.saturating_add(pixel).min(side)
    };

    for (row, line) in (0u32..).zip(grid.lines()) {
        let cell_top = top.saturating_add(row.saturating_mul(pitch.height));
        for (column, cell) in (0u32..).zip(line) {
            let cell_left = left.saturating_add(column.saturating_mul(pitch.width));
            let color = dim(cell.color(), config.theme.brightness());
            for (offset, &alpha) in (0u32..).zip(font::bitmap(cell.glyph())) {
                let ink = shade(color, alpha);
                for y in block(cell_top, offset / CELL_WIDTH, height) {
                    for x in block(cell_left, offset % CELL_WIDTH, width) {
                        canvas.put_pixel(x, y, ink);
                    }
                }
            }
        }
    }
    canvas
}

fn dim(color: [u8; 3], brightness: Brightness) -> [u8; 3] {
    color.map(|channel| (u16::from(channel) * u16::from(brightness.percent()) / 100) as u8)
}
