pub mod font;

use std::num::NonZeroU16;

use image::{
    RgbImage, RgbaImage,
    imageops::{self, FilterType},
};

pub type Rgb = [u8; 3];

const RAMP: [char; 10] = [' ', '.', '-', ':', '+', '=', '*', '#', '%', '@'];
const SAMPLE_COLUMNS: u32 = 2;
const SAMPLE_ROWS: u32 = 4;
const SAMPLES: usize = (SAMPLE_COLUMNS * SAMPLE_ROWS) as usize;
const FLAT_SPREAD: f32 = 0.12;
const DISPLAY_GAMMA: f32 = 2.2;
// Below 1 because glyphs never fill their cell, which darkens mid tones.
const SHADE_GAMMA: f32 = 0.6;
const CELL_ASPECT: f64 = font::CELL_WIDTH as f64 / font::CELL_HEIGHT as f64;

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
    pub fn fill(image: &RgbaImage, columns: NonZeroU16, rows: NonZeroU16) -> Self {
        let flat = flatten(image);
        let grid_aspect = f64::from(columns.get()) / f64::from(rows.get()) * CELL_ASPECT;
        let (width, height) = crop_size(flat.dimensions(), grid_aspect);
        let cropped = imageops::crop_imm(
            &flat,
            (flat.width() - width) / 2,
            (flat.height() - height) / 2,
            width,
            height,
        )
        .to_image();
        Self::sample(&cropped, columns.get(), rows.get())
    }

    fn sample(flat: &RgbImage, columns: u16, rows: u16) -> Self {
        let samples = imageops::resize(
            flat,
            u32::from(columns) * SAMPLE_COLUMNS,
            u32::from(rows) * SAMPLE_ROWS,
            FilterType::Triangle,
        );
        let glyphs = Glyphs::new();
        let cells = (0..u32::from(rows))
            .flat_map(|row| (0..u32::from(columns)).map(move |column| (column, row)))
            .map(|(column, row)| {
                let block = std::array::from_fn(|index| {
                    let index = index as u32;
                    let x = column * SAMPLE_COLUMNS + index % SAMPLE_COLUMNS;
                    let y = row * SAMPLE_ROWS + index / SAMPLE_COLUMNS;
                    samples.get_pixel(x, y).0
                });
                glyphs.cell(&block)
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

struct Glyph {
    character: char,
    shape: [f32; SAMPLES],
    density: f32,
}

impl Glyph {
    fn mismatch(&self, light: &[f32; SAMPLES], density: f32) -> f32 {
        let overlap: f32 = light.iter().zip(self.shape).map(|(a, b)| a * b).sum();
        let energy: f32 = self.shape.iter().map(|value| value * value).sum();
        let brightness = if energy > 0.0 {
            (overlap / energy).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let shape_error = light
            .iter()
            .zip(self.shape)
            .map(|(target, ink)| (target - brightness * ink).powi(2))
            .sum::<f32>()
            / SAMPLES as f32;
        shape_error + (self.density - density).powi(2)
    }
}

struct Glyphs(Vec<Glyph>);

impl Glyphs {
    fn new() -> Self {
        let characters = || ' '..='~';
        let total = |coverage: [u8; SAMPLES]| coverage.map(f32::from).iter().sum::<f32>();
        let densest = characters()
            .map(|character| total(coverage(character)))
            .fold(0.0, f32::max);
        let glyphs = characters()
            .map(|character| {
                let coverage = coverage(character);
                Glyph {
                    character,
                    shape: coverage.map(|value| f32::from(value) * SAMPLES as f32 / densest),
                    density: total(coverage) / densest,
                }
            })
            .collect();
        Self(glyphs)
    }

    fn get(&self, character: char) -> &Glyph {
        &self.0[character as usize - ' ' as usize]
    }

    fn cell(&self, samples: &[Rgb; SAMPLES]) -> Cell {
        let shades = samples.map(|color| peak(color).powf(SHADE_GAMMA));
        let light = shades.map(|value| value.powf(DISPLAY_GAMMA));
        let density = mean(shades);
        let spread =
            shades.into_iter().fold(0.0, f32::max) - shades.into_iter().fold(1.0, f32::min);

        let glyph = if spread <= FLAT_SPREAD {
            self.closest_shade(density)
        } else {
            self.closest_shape(&light, density)
        };
        Cell {
            glyph: glyph.character,
            color: average(samples),
        }
    }

    fn closest_shade(&self, density: f32) -> &Glyph {
        let distance = |glyph: &Glyph| (glyph.density - density).abs();
        RAMP.iter()
            .map(|&character| self.get(character))
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .unwrap_or(&self.0[0])
    }

    fn closest_shape(&self, light: &[f32; SAMPLES], density: f32) -> &Glyph {
        self.0
            .iter()
            .map(|glyph| (glyph.mismatch(light, density), glyph))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map_or(&self.0[0], |(_, glyph)| glyph)
    }
}

fn coverage(glyph: char) -> [u8; SAMPLES] {
    let bitmap = font::bitmap(glyph);
    let width = font::CELL_WIDTH as usize;
    let (across, down) = (SAMPLE_COLUMNS as usize, SAMPLE_ROWS as usize);
    let (block_width, block_height) = (width / across, font::CELL_HEIGHT as usize / down);
    std::array::from_fn(|sample| {
        let left = sample % across * block_width;
        let top = sample / across * block_height;
        let sum: u32 = (top..top + block_height)
            .flat_map(|y| &bitmap[y * width + left..][..block_width])
            .map(|&alpha| u32::from(alpha))
            .sum();
        (sum / (block_width * block_height) as u32) as u8
    })
}

fn crop_size((width, height): (u32, u32), aspect: f64) -> (u32, u32) {
    let (wide, tall) = (f64::from(width), f64::from(height));
    if wide / tall > aspect {
        (((tall * aspect).round() as u32).clamp(1, width), height)
    } else {
        (width, ((wide / aspect).round() as u32).clamp(1, height))
    }
}

// Resampling before flattening would bleed the hidden color of transparent pixels into neighbors.
fn flatten(image: &RgbaImage) -> RgbImage {
    RgbImage::from_fn(image.width(), image.height(), |x, y| {
        let [red, green, blue, alpha] = image.get_pixel(x, y).0;
        let over_black = |channel: u8| (u16::from(channel) * u16::from(alpha) / 255) as u8;
        image::Rgb([red, green, blue].map(over_black))
    })
}

fn mean(values: [f32; SAMPLES]) -> f32 {
    values.iter().sum::<f32>() / SAMPLES as f32
}

fn average(samples: &[Rgb; SAMPLES]) -> Rgb {
    std::array::from_fn(|channel| {
        let sum: u32 = samples.iter().map(|color| u32::from(color[channel])).sum();
        (sum as f32 / SAMPLES as f32).round() as u8
    })
}

fn peak(color: Rgb) -> f32 {
    f32::from(color.into_iter().max().unwrap_or(0)) / 255.0
}

#[cfg(test)]
mod tests {
    use image::Rgba;

    use super::*;

    fn fill(image: &RgbaImage, columns: u16, rows: u16) -> AsciiGrid {
        AsciiGrid::fill(
            image,
            NonZeroU16::new(columns).unwrap(),
            NonZeroU16::new(rows).unwrap(),
        )
    }

    fn gray(value: u8) -> Rgba<u8> {
        Rgba([value, value, value, 255])
    }

    fn only_cell(image: &RgbaImage) -> Cell {
        fill(image, 1, 1).lines().next().unwrap()[0]
    }

    fn ink(glyph: char, samples: [usize; 4]) -> u32 {
        let coverage = coverage(glyph);
        samples.map(|index| u32::from(coverage[index])).iter().sum()
    }

    #[test]
    fn filling_uses_every_cell_whatever_the_shape_of_the_image() {
        let (columns, rows) = (NonZeroU16::new(160).unwrap(), NonZeroU16::new(125).unwrap());
        for (width, height) in [(1, 1), (160, 90), (90, 160), (4000, 10), (10, 4000)] {
            let image = RgbaImage::from_pixel(width, height, Rgba([255; 4]));
            let grid = AsciiGrid::fill(&image, columns, rows);
            assert_eq!((grid.columns(), grid.rows()), (160, 125));
            assert!(grid.lines().flatten().all(|cell| cell.glyph() == '@'));
        }
    }

    #[test]
    fn grid_holds_one_printable_ascii_glyph_per_cell() {
        let image = RgbaImage::from_fn(64, 48, |x, y| {
            Rgba([x as u8 * 4, y as u8 * 5, 90, (x * y) as u8])
        });
        let grid = fill(&image, 80, 24);
        assert_eq!((grid.columns(), grid.rows()), (80, 24));
        assert_eq!(grid.lines().count(), 24);
        assert!(grid.lines().all(|line| line.len() == 80));
        assert!(
            grid.lines()
                .flatten()
                .all(|cell| matches!(cell.glyph(), ' '..='~'))
        );
    }

    #[test]
    fn cropping_keeps_the_center_of_the_image() {
        let image = RgbaImage::from_fn(90, 10, |x, _| match x {
            0..30 => Rgba([255, 0, 0, 255]),
            60.. => Rgba([0, 0, 255, 255]),
            _ => Rgba([0, 255, 0, 255]),
        });
        let grid = fill(&image, 2, 1);
        assert!(
            grid.lines()
                .flatten()
                .all(|cell| cell.color() == [0, 255, 0])
        );
    }

    #[test]
    fn black_and_white_map_to_the_ramp_ends() {
        let image = RgbaImage::from_fn(4, 4, |x, _| gray(if x < 2 { 0 } else { 255 }));
        let grid = fill(&image, 2, 1);
        let line = grid.lines().next().unwrap();
        assert_eq!((line[0].glyph(), line[0].color()), (' ', [0; 3]));
        assert_eq!((line[1].glyph(), line[1].color()), ('@', [255; 3]));
    }

    #[test]
    fn flat_black_is_blank_and_flat_white_is_full() {
        for (value, glyph) in [(0, ' '), (255, '@')] {
            let image = RgbaImage::from_pixel(8, 8, Rgba([value, value, value, 255]));
            let grid = fill(&image, 8, 4);
            assert!(grid.lines().flatten().all(|cell| cell.glyph() == glyph));
        }
    }

    #[test]
    fn hidden_colors_of_transparent_pixels_never_leak() {
        let image = RgbaImage::from_fn(40, 40, |x, _| {
            if x < 20 {
                Rgba([255, 0, 0, 0])
            } else {
                Rgba([0, 0, 255, 255])
            }
        });
        let grid = fill(&image, 7, 7);
        assert!(grid.lines().flatten().all(|cell| cell.color()[0] == 0));
        assert!(grid.lines().flatten().any(|cell| cell.color()[2] > 0));
    }

    #[test]
    fn ramp_gets_denser_at_every_step() {
        let glyphs = Glyphs::new();
        let densities = RAMP.map(|character| glyphs.get(character).density);
        assert!(densities.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!((densities[0], densities[9]), (0.0, 1.0));
    }

    #[test]
    fn glyph_shape_follows_the_bright_side_of_a_cell() {
        let (top, bottom) = ([0, 1, 2, 3], [4, 5, 6, 7]);
        let (left, right) = ([0, 2, 4, 6], [1, 3, 5, 7]);
        for (bright, dark) in [(top, bottom), (bottom, top), (left, right), (right, left)] {
            let image = RgbaImage::from_fn(2, 4, |x, y| {
                gray(if bright.contains(&((y * 2 + x) as usize)) {
                    255
                } else {
                    0
                })
            });
            let glyph = only_cell(&image).glyph();
            assert!(
                2 * ink(glyph, bright) > 3 * ink(glyph, dark),
                "{glyph:?} for {bright:?}"
            );
        }
    }

    #[test]
    fn flat_areas_stay_uniform() {
        let image = RgbaImage::from_pixel(80, 40, gray(128));
        let grid = fill(&image, 40, 20);
        let first = grid.lines().next().unwrap()[0];
        assert!(grid.lines().flatten().all(|&cell| cell == first));
    }

    #[test]
    fn cells_keep_the_color_of_the_image() {
        for color in [[170, 0, 70], [40, 60, 50], [245, 225, 215]] {
            let [red, green, blue] = color;
            let image = RgbaImage::from_pixel(8, 8, Rgba([red, green, blue, 255]));
            let grid = fill(&image, 8, 4);
            assert!(grid.lines().flatten().all(|cell| cell.color() == color));
        }
    }

    #[test]
    fn the_densest_glyph_fills_most_of_its_cell() {
        let ink: u32 = font::bitmap('@')
            .iter()
            .map(|&alpha| u32::from(alpha))
            .sum();
        let full = 255 * font::CELL_WIDTH * font::CELL_HEIGHT;
        assert!(ink * 5 >= full * 3, "{ink} of {full}");
    }
}
