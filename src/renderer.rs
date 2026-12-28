use std::{collections::HashMap, fs, path::Path};

use ab_glyph::{Font, FontArc, PxScale, ScaleFont, point};
use image::RgbImage;

use crate::{
    Error, Result,
    ascii::AsciiGrid,
    color::{Rgb, blend},
};

const BUNDLED_FONT: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf");
const MAX_CANVAS_SIDE: u32 = 16_384;

pub fn load_font(path: Option<&Path>) -> Result<FontArc> {
    match path {
        None => Ok(FontArc::try_from_slice(BUNDLED_FONT)?),
        Some(path) => {
            let data = fs::read(path).map_err(|source| Error::Read {
                path: path.to_owned(),
                source,
            })?;
            Ok(FontArc::try_from_vec(data)?)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

impl Size {
    pub fn aspect(self) -> f32 {
        self.width as f32 / self.height.max(1) as f32
    }
}

pub struct GlyphAtlas {
    cell: Size,
    masks: HashMap<char, Vec<u8>>,
}

impl GlyphAtlas {
    pub fn new(
        font: &FontArc,
        font_size: u32,
        glyphs: impl IntoIterator<Item = char>,
    ) -> Result<Self> {
        if !(4..=512).contains(&font_size) {
            return Err(Error::InvalidFontSize(font_size));
        }
        let height = font_size as f32;
        let natural = font.as_scaled(PxScale::from(height));
        let advance = natural.h_advance(natural.glyph_id('M'));
        if advance <= 0.0 {
            return Err(Error::MissingGlyph('M'));
        }
        let width = advance.round().max(1.0);
        let scale = PxScale {
            x: height * width / advance,
            y: height,
        };
        let cell = Size {
            width: width as u32,
            height: font_size,
        };

        let mut masks = HashMap::new();
        for glyph in glyphs {
            if glyph != ' ' && !masks.contains_key(&glyph) {
                masks.insert(glyph, rasterize(font, scale, cell, glyph)?);
            }
        }
        Ok(Self { cell, masks })
    }

    pub fn cell(&self) -> Size {
        self.cell
    }
}

fn rasterize(font: &FontArc, scale: PxScale, cell: Size, character: char) -> Result<Vec<u8>> {
    let id = font.glyph_id(character);
    if id.0 == 0 {
        return Err(Error::MissingGlyph(character));
    }
    let mut mask = vec![0; cell.width as usize * cell.height as usize];
    let baseline = font.as_scaled(scale).ascent();
    let glyph = id.with_scale_and_position(scale, point(0.0, baseline));
    if let Some(outline) = font.outline_glyph(glyph) {
        let bounds = outline.px_bounds();
        let (left, top) = (bounds.min.x as i64, bounds.min.y as i64);
        outline.draw(|x, y, coverage| {
            let (x, y) = (left + i64::from(x), top + i64::from(y));
            if (0..i64::from(cell.width)).contains(&x) && (0..i64::from(cell.height)).contains(&y) {
                let index = y as usize * cell.width as usize + x as usize;
                mask[index] = (coverage * 255.0).round() as u8;
            }
        });
    }
    Ok(mask)
}

pub struct Renderer {
    atlas: GlyphAtlas,
    canvas: Size,
    background: Rgb,
}

impl Renderer {
    pub fn new(atlas: GlyphAtlas, canvas: Size, background: Rgb) -> Result<Self> {
        let valid = 1..=MAX_CANVAS_SIDE;
        if !valid.contains(&canvas.width) || !valid.contains(&canvas.height) {
            return Err(Error::InvalidCanvas {
                width: canvas.width,
                height: canvas.height,
            });
        }
        Ok(Self {
            atlas,
            canvas,
            background,
        })
    }

    pub fn fitting(atlas: GlyphAtlas, grid: &AsciiGrid, background: Rgb) -> Result<Self> {
        let cell = atlas.cell();
        let canvas = Size {
            width: grid.columns().saturating_mul(cell.width),
            height: grid.rows().saturating_mul(cell.height),
        };
        Self::new(atlas, canvas, background)
    }

    pub fn canvas(&self) -> Size {
        self.canvas
    }

    pub fn background(&self) -> Rgb {
        self.background
    }

    pub fn render(&self, grid: &AsciiGrid) -> RgbImage {
        let pixels = self.paint(grid, self.background, |color, coverage| {
            blend(self.background, color, coverage)
        });
        RgbImage::from_raw(self.canvas.width, self.canvas.height, pixels).unwrap_or_default()
    }

    pub(crate) fn paint<const CHANNELS: usize>(
        &self,
        grid: &AsciiGrid,
        background: [u8; CHANNELS],
        shade: impl Fn(Rgb, u8) -> [u8; CHANNELS],
    ) -> Vec<u8> {
        let (width, height) = (self.canvas.width as usize, self.canvas.height as usize);
        let cell_width = self.atlas.cell.width as usize;
        let cell_height = self.atlas.cell.height as usize;
        let columns = (width / cell_width).min(grid.columns() as usize);
        let rows = (height / cell_height).min(grid.rows() as usize);
        let left = (width - columns * cell_width) / 2;
        let top = (height - rows * cell_height) / 2;

        let mut pixels = background.repeat(width * height);
        for (row, line) in grid.lines().take(rows).enumerate() {
            for (column, cell) in line.iter().take(columns).enumerate() {
                let Some(mask) = self.atlas.masks.get(&cell.glyph) else {
                    continue;
                };
                let origin = (top + row * cell_height) * width + left + column * cell_width;
                for (y, strip) in mask.chunks_exact(cell_width).enumerate() {
                    for (x, &coverage) in strip.iter().enumerate() {
                        if coverage > 0 {
                            let start = (origin + y * width + x) * CHANNELS;
                            pixels[start..start + CHANNELS]
                                .copy_from_slice(&shade(cell.color, coverage));
                        }
                    }
                }
            }
        }
        pixels
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ascii::Cell;

    fn atlas(glyphs: &str) -> GlyphAtlas {
        GlyphAtlas::new(&load_font(None).unwrap(), 20, glyphs.chars()).unwrap()
    }

    fn solid(glyph: char, columns: u32, rows: u32) -> AsciiGrid {
        AsciiGrid::from_fn(columns, rows, |_, _| Cell {
            glyph,
            color: [255, 0, 0],
        })
    }

    #[test]
    fn bundled_font_covers_every_builtin_glyph() {
        use crate::{animator::EFFECT_GLYPHS, ascii::charset::Charset};
        let glyphs = [Charset::standard(), Charset::dense(), Charset::blocks()]
            .into_iter()
            .flat_map(|charset| charset.glyphs().to_vec())
            .chain(EFFECT_GLYPHS.chars());
        assert!(GlyphAtlas::new(&load_font(None).unwrap(), 16, glyphs).is_ok());
    }

    #[test]
    fn missing_glyphs_and_bad_sizes_are_errors() {
        let font = load_font(None).unwrap();
        assert!(matches!(
            GlyphAtlas::new(&font, 16, ['漢']),
            Err(Error::MissingGlyph('漢'))
        ));
        assert!(matches!(
            GlyphAtlas::new(&font, 1, ['a']),
            Err(Error::InvalidFontSize(1))
        ));
    }

    #[test]
    fn blank_grid_is_pure_background() {
        let grid = solid(' ', 3, 2);
        let renderer = Renderer::fitting(atlas("#"), &grid, [7, 8, 9]).unwrap();
        let image = renderer.render(&grid);
        assert_eq!(image.width(), 3 * renderer.atlas.cell().width);
        assert_eq!(image.height(), 40);
        assert!(image.pixels().all(|pixel| pixel.0 == [7, 8, 9]));
    }

    #[test]
    fn full_block_fills_the_middle_of_its_cell() {
        let grid = solid('█', 1, 1);
        let renderer = Renderer::fitting(atlas("█"), &grid, [0; 3]).unwrap();
        let image = renderer.render(&grid);
        let center = image.get_pixel(image.width() / 2, image.height() / 2);
        assert_eq!(center.0, [255, 0, 0]);
    }

    #[test]
    fn oversized_grids_are_clipped() {
        let canvas = Size {
            width: 50,
            height: 50,
        };
        let renderer = Renderer::new(atlas("#"), canvas, [0; 3]).unwrap();
        assert_eq!(renderer.render(&solid('#', 40, 40)).dimensions(), (50, 50));
    }

    #[test]
    fn empty_canvas_is_rejected() {
        let canvas = Size {
            width: 0,
            height: 10,
        };
        assert!(Renderer::new(atlas("#"), canvas, [0; 3]).is_err());
    }
}
