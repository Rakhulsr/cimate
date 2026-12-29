pub mod font;
mod sampler;

use std::num::NonZeroU16;

use image::{GenericImageView, Rgba};

use crate::theme::{Charset, ColorMode, Fit, Theme};

pub type Rgb = [u8; 3];

const RAMP: [char; 10] = [' ', '.', '-', ':', '+', '=', '*', '#', '%', '@'];
const FEW: [char; 5] = [' ', '.', ':', '*', '@'];
const HEAVY: [char; 4] = [' ', '#', '%', '@'];
pub const SAMPLE_COLUMNS: u32 = 2;
pub const SAMPLE_ROWS: u32 = 4;
const SAMPLES: usize = (SAMPLE_COLUMNS * SAMPLE_ROWS) as usize;
const FLAT_SPREAD: f32 = 0.12;
const DISPLAY_GAMMA: f32 = 2.2;
// Below 1 because glyphs never fill their cell, which darkens mid tones.
const SHADE_GAMMA: f32 = 0.6;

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

#[derive(Clone)]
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

    fn select(&self, characters: &[char]) -> Vec<Glyph> {
        characters
            .iter()
            .map(|&character| self.get(character).clone())
            .collect()
    }
}

enum Palette {
    ByShape {
        shades: Vec<Glyph>,
        shapes: Vec<Glyph>,
    },
    ByOrder(Vec<char>),
}

impl Palette {
    fn new(theme: &Theme) -> Self {
        if let Some(characters) = &theme.ascii.custom_chars {
            return Self::ByOrder(characters.iter().collect());
        }
        let glyphs = Glyphs::new();
        let (shades, shapes) = match theme.ascii.charset {
            Charset::Minimal => (glyphs.select(&FEW), glyphs.select(&FEW)),
            Charset::Standard => (glyphs.select(&RAMP), glyphs.0),
            Charset::Detailed => (glyphs.0.clone(), glyphs.0),
            Charset::Blocks => (glyphs.select(&HEAVY), glyphs.select(&HEAVY)),
        };
        Self::ByShape { shades, shapes }
    }

    fn choose(&self, lightness: [f32; SAMPLES]) -> char {
        let shades = lightness.map(|value| value.powf(SHADE_GAMMA));
        let density = mean(shades);
        match self {
            Self::ByOrder(characters) => {
                let last = characters.len().saturating_sub(1);
                let index = (density * last as f32).round() as usize;
                characters.get(index.min(last)).copied().unwrap_or(' ')
            }
            Self::ByShape {
                shades: flat,
                shapes,
            } => {
                let spread =
                    shades.into_iter().fold(0.0, f32::max) - shades.into_iter().fold(1.0, f32::min);
                if spread <= FLAT_SPREAD {
                    closest(flat, |glyph| (glyph.density - density).abs())
                } else {
                    let light = shades.map(|value| value.powf(DISPLAY_GAMMA));
                    closest(shapes, |glyph| glyph.mismatch(&light, density))
                }
            }
        }
    }
}

fn closest(glyphs: &[Glyph], distance: impl Fn(&Glyph) -> f32) -> char {
    glyphs
        .iter()
        .map(|glyph| (distance(glyph), glyph.character))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(' ', |(_, character)| character)
}

struct Artist<'a> {
    theme: &'a Theme,
    palette: Palette,
}

impl<'a> Artist<'a> {
    fn new(theme: &'a Theme) -> Self {
        Self {
            theme,
            palette: Palette::new(theme),
        }
    }

    fn cell(&self, samples: &[Rgb; SAMPLES]) -> Cell {
        let coloring = &self.theme.color;
        let samples = samples.map(|color| coloring.contrast.apply(color));
        let lightness = samples.map(peak);
        if mean(lightness) < coloring.dark_cutoff.share() {
            return Cell {
                glyph: ' ',
                color: [0; 3],
            };
        }
        let lightness = if self.theme.ascii.invert {
            lightness.map(|value| 1.0 - value)
        } else {
            lightness
        };
        let color = average(&samples);
        Cell {
            glyph: self.palette.choose(lightness),
            color: match coloring.mode {
                ColorMode::Original => color,
                ColorMode::Grayscale => [luma(color); 3],
                ColorMode::Mono => coloring.tint.color(),
            },
        }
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

fn mean(values: [f32; SAMPLES]) -> f32 {
    values.iter().sum::<f32>() / SAMPLES as f32
}

fn average(samples: &[Rgb; SAMPLES]) -> Rgb {
    std::array::from_fn(|channel| {
        let sum: u32 = samples.iter().map(|color| u32::from(color[channel])).sum();
        (sum as f32 / SAMPLES as f32).round() as u8
    })
}

fn luma([red, green, blue]: Rgb) -> u8 {
    let sum = 299 * u32::from(red) + 587 * u32::from(green) + 114 * u32::from(blue);
    ((sum + 500) / 1000) as u8
}

fn peak(color: Rgb) -> f32 {
    f32::from(color.into_iter().max().unwrap_or(0)) / 255.0
}

#[cfg(test)]
mod tests {
    use image::RgbaImage;

    use super::*;

    fn fill(image: &RgbaImage, columns: u16, rows: u16) -> AsciiGrid {
        AsciiGrid::fill(
            image,
            NonZeroU16::new(columns).unwrap(),
            NonZeroU16::new(rows).unwrap(),
            &Theme::default(),
        )
    }

    fn themed(image: &RgbaImage, theme: &str) -> AsciiGrid {
        AsciiGrid::fill(
            image,
            NonZeroU16::new(20).unwrap(),
            NonZeroU16::new(10).unwrap(),
            &toml_edit::de::from_str(theme).unwrap(),
        )
    }

    fn colorful() -> RgbaImage {
        RgbaImage::from_fn(80, 80, |x, y| Rgba([x as u8 * 3, y as u8 * 3, 90, 255]))
    }

    fn glyphs(grid: &AsciiGrid) -> String {
        grid.lines().flatten().map(|cell| cell.glyph()).collect()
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
            let grid = AsciiGrid::fill(&image, columns, rows, &Theme::default());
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

    #[test]
    fn a_charset_limits_the_glyphs_to_printable_ascii() {
        for (charset, allowed) in [
            ("minimal", " .:*@"),
            ("blocks", " #%@"),
            ("standard", ""),
            ("detailed", ""),
        ] {
            let grid = themed(&colorful(), &format!("[ascii]\ncharset = \"{charset}\""));
            let used = glyphs(&grid);
            assert!(used.chars().all(|glyph| matches!(glyph, ' '..='~')));
            assert!(
                allowed.is_empty() || used.chars().all(|glyph| allowed.contains(glyph)),
                "{charset}: {used}"
            );
        }
    }

    #[test]
    fn own_characters_are_used_from_dark_to_bright() {
        let theme = "[ascii]\ncustom_chars = \"abc\"";
        for (value, glyph) in [(0, 'a'), (80, 'b'), (255, 'c')] {
            let grid = themed(&RgbaImage::from_pixel(8, 8, gray(value)), theme);
            assert!(glyphs(&grid).chars().all(|used| used == glyph), "{value}");
        }
        let grid = themed(&colorful(), "[ascii]\ncustom_chars = \"x\"");
        assert!(glyphs(&grid).chars().all(|used| used == 'x'));
    }

    #[test]
    fn inverting_swaps_blank_and_dense() {
        for (value, glyph) in [(0, '@'), (255, ' ')] {
            let image = RgbaImage::from_pixel(8, 8, gray(value));
            let grid = themed(&image, "[ascii]\ninvert = true");
            assert!(glyphs(&grid).chars().all(|used| used == glyph));
        }
    }

    #[test]
    fn areas_darker_than_the_cutoff_are_blank() {
        let image = RgbaImage::from_pixel(8, 8, gray(100));
        for (cutoff, is_blank) in [(0, false), (39, false), (40, true), (100, true)] {
            for invert in [false, true] {
                let theme = format!("[ascii]\ninvert = {invert}\n[color]\ndark_cutoff = {cutoff}");
                let used = glyphs(&themed(&image, &theme));
                assert_eq!(used.trim().is_empty(), is_blank, "{theme}");
            }
        }
    }

    #[test]
    fn the_color_mode_decides_the_color_of_every_cell() {
        let gray = themed(&colorful(), "[color]\nmode = \"grayscale\"");
        assert!(gray.lines().flatten().all(|cell| {
            let [red, green, blue] = cell.color();
            red == green && green == blue
        }));
        let mono = themed(&colorful(), "[color]\nmode = \"mono\"\ntint = \"#102030\"");
        assert!(
            mono.lines()
                .flatten()
                .all(|cell| cell.color() == [16, 32, 48])
        );
        assert_eq!(glyphs(&gray), glyphs(&mono));
    }
}
