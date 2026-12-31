mod artist;
pub mod font;
mod palette;
mod sampler;

use std::num::NonZeroU16;

use image::{GenericImageView, Rgba};

use crate::theme::{Fit, Theme};
use artist::Artist;

pub type Rgb = [u8; 3];

pub const SAMPLE_COLUMNS: u32 = 2;
pub const SAMPLE_ROWS: u32 = 4;
const SAMPLES: usize = (SAMPLE_COLUMNS * SAMPLE_ROWS) as usize;

pub struct Pitch {
    pub width: u32,
    pub height: u32,
}

impl Pitch {
    pub fn of(theme: &Theme) -> Self {
        let side = |pixels: u32| {
            pixels
                .saturating_mul(theme.ascii.pixel_size.get())
                .saturating_add(theme.ascii.spacing.get())
        };
        Self {
            width: side(font::CELL_WIDTH),
            height: side(font::CELL_HEIGHT),
        }
    }

    pub fn aspect(&self) -> f64 {
        f64::from(self.width) / f64::from(self.height)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    glyph: char,
    color: Rgb,
}

impl Cell {
    pub fn glyph(self) -> char {
        self.glyph
    }

    pub fn color(self) -> Rgb {
        self.color
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AsciiGrid {
    columns: u16,
    rows: u16,
    cells: Vec<Cell>,
}

impl AsciiGrid {
    pub fn fill<I>(image: &I, columns: NonZeroU16, rows: NonZeroU16, theme: &Theme) -> Self
    where
        I: GenericImageView<Pixel = Rgba<u8>>,
    {
        let (columns, rows) = (columns.get(), rows.get());
        let (width, height) = match theme.layout.fit {
            Fit::Cover => {
                let grid_aspect = f64::from(columns) / f64::from(rows) * Pitch::of(theme).aspect();
                crop_size(image.dimensions(), grid_aspect)
            }
            Fit::Contain => image.dimensions(),
        };
        let left = (image.width() - width) / 2;
        let top = (image.height() - height) / 2;
        let samples = sampler::resize(
            &*image.view(left, top, width, height),
            u32::from(columns) * SAMPLE_COLUMNS,
            u32::from(rows) * SAMPLE_ROWS,
        );
        let artist = Artist::new(theme);
        let cells = (0..u32::from(rows))
            .flat_map(|row| (0..u32::from(columns)).map(move |column| (column, row)))
            .map(|(column, row)| {
                let block = std::array::from_fn(|index| {
                    let index = index as u32;
                    let x = column * SAMPLE_COLUMNS + index % SAMPLE_COLUMNS;
                    let y = row * SAMPLE_ROWS + index / SAMPLE_COLUMNS;
                    samples.get_pixel(x, y).0
                });
                artist.cell(&block)
            })
            .collect();
        Self {
            columns,
            rows,
            cells,
        }
    }

    pub fn columns(&self) -> u16 {
        self.columns
    }

    pub fn rows(&self) -> u16 {
        self.rows
    }

    pub fn lines(&self) -> impl Iterator<Item = &[Cell]> {
        self.cells.chunks_exact(usize::from(self.columns))
    }
}

fn crop_size((width, height): (u32, u32), aspect: f64) -> (u32, u32) {
    let (wide, tall) = (f64::from(width), f64::from(height));
    if wide / tall > aspect {
        (((tall * aspect).round() as u32).clamp(1, width), height)
    } else {
        (width, ((wide / aspect).round() as u32).clamp(1, height))
    }
}

#[cfg(test)]
mod tests;
