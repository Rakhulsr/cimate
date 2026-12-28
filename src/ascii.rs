pub mod charset;
pub mod output;

use image::{
    RgbImage,
    imageops::{self, FilterType},
};

use crate::color::{Rgb, luminance, scale};
use charset::Charset;

pub const TERMINAL_CELL_ASPECT: f32 = 0.5;
const MAX_COLOR_BOOST: f32 = 2.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub glyph: char,
    pub color: Rgb,
}

impl Cell {
    pub const BLANK: Self = Self {
        glyph: ' ',
        color: [0; 3],
    };
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AsciiGrid {
    columns: u32,
    rows: u32,
    cells: Vec<Cell>,
}

impl AsciiGrid {
    pub fn from_fn(columns: u32, rows: u32, mut cell: impl FnMut(u32, u32) -> Cell) -> Self {
        let (columns, rows) = (columns.max(1), rows.max(1));
        let cells = (0..rows)
            .flat_map(|row| (0..columns).map(move |column| (column, row)))
            .map(|(column, row)| cell(column, row))
            .collect();
        Self {
            columns,
            rows,
            cells,
        }
    }

    pub fn columns(&self) -> u32 {
        self.columns
    }

    pub fn rows(&self) -> u32 {
        self.rows
    }

    pub fn lines(&self) -> impl Iterator<Item = &[Cell]> {
        self.cells.chunks_exact(self.columns as usize)
    }

    pub fn get(&self, column: u32, row: u32) -> Option<Cell> {
        if column >= self.columns || row >= self.rows {
            return None;
        }
        let index = row as usize * self.columns as usize + column as usize;
        self.cells.get(index).copied()
    }

    pub fn centered_in(&self, columns: u32, rows: u32) -> Self {
        let left = columns.saturating_sub(self.columns) / 2;
        let top = rows.saturating_sub(self.rows) / 2;
        Self::from_fn(columns, rows, |column, row| {
            column
                .checked_sub(left)
                .zip(row.checked_sub(top))
                .and_then(|(column, row)| self.get(column, row))
                .unwrap_or(Cell::BLANK)
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorMode {
    Source,
    Monochrome(Rgb),
}

#[derive(Clone, Debug)]
pub struct Converter {
    pub charset: Charset,
    pub color: ColorMode,
}

impl Converter {
    pub fn convert(&self, image: &RgbImage, columns: u32, rows: u32) -> AsciiGrid {
        let (columns, rows) = (columns.max(1), rows.max(1));
        let thumbnail = imageops::resize(image, columns, rows, FilterType::Triangle);
        AsciiGrid::from_fn(columns, rows, |column, row| {
            let pixel = thumbnail.get_pixel(column, row).0;
            Cell {
                glyph: self.charset.glyph_for(luminance(pixel)),
                color: match self.color {
                    ColorMode::Source => boost(pixel),
                    ColorMode::Monochrome(color) => color,
                },
            }
        })
    }

    pub fn convert_to_width(&self, image: &RgbImage, columns: u32, cell_aspect: f32) -> AsciiGrid {
        let rows = rows_for(image.dimensions(), columns, cell_aspect);
        self.convert(image, columns, rows)
    }
}

pub fn rows_for((width, height): (u32, u32), columns: u32, cell_aspect: f32) -> u32 {
    let ratio = height as f32 / width.max(1) as f32;
    ((columns as f32 * ratio * cell_aspect).round() as u32).max(1)
}

fn boost(color: Rgb) -> Rgb {
    let peak = color.into_iter().max().unwrap_or(0).max(1);
    scale(color, (255.0 / f32::from(peak)).sqrt().min(MAX_COLOR_BOOST))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn converter(color: ColorMode) -> Converter {
        Converter {
            charset: Charset::standard(),
            color,
        }
    }

    #[test]
    fn rows_follow_the_cell_aspect() {
        assert_eq!(rows_for((100, 100), 80, 0.5), 40);
        assert_eq!(rows_for((200, 100), 80, 0.5), 20);
        assert_eq!(rows_for((10_000, 1), 80, 0.5), 1);
    }

    #[test]
    fn black_and_white_map_to_the_ramp_ends() {
        let image = RgbImage::from_fn(2, 1, |x, _| image::Rgb([x as u8 * 255; 3]));
        let grid = converter(ColorMode::Source).convert(&image, 2, 1);
        assert_eq!(grid.get(0, 0).unwrap().glyph, ' ');
        assert_eq!(grid.get(1, 0).unwrap().glyph, '@');
        assert_eq!(grid.get(1, 0).unwrap().color, [255; 3]);
    }

    #[test]
    fn monochrome_ignores_source_colors() {
        let image = RgbImage::from_pixel(4, 4, image::Rgb([200, 10, 10]));
        let grid = converter(ColorMode::Monochrome([1, 2, 3])).convert(&image, 2, 2);
        assert!(grid.lines().flatten().all(|cell| cell.color == [1, 2, 3]));
    }

    #[test]
    fn centering_pads_with_blanks() {
        let cell = Cell {
            glyph: '#',
            color: [9; 3],
        };
        let grid = AsciiGrid::from_fn(1, 1, |_, _| cell).centered_in(3, 3);
        assert_eq!((grid.columns(), grid.rows()), (3, 3));
        assert_eq!(grid.get(1, 1), Some(cell));
        assert_eq!(grid.get(0, 0), Some(Cell::BLANK));
        assert_eq!(grid.get(3, 0), None);
    }

    #[test]
    fn boost_brightens_without_overflow() {
        assert_eq!(boost([0; 3]), [0; 3]);
        assert_eq!(boost([255, 0, 0]), [255, 0, 0]);
        assert!(boost([64, 32, 0])[0] > 64);
    }
}
