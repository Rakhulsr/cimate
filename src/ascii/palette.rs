use super::{SAMPLE_COLUMNS, SAMPLE_ROWS, SAMPLES, font};
use crate::theme::{Charset, Theme};

const RAMP: [char; 10] = [' ', '.', '-', ':', '+', '=', '*', '#', '%', '@'];
const FEW: [char; 5] = [' ', '.', ':', '*', '@'];
const HEAVY: [char; 4] = [' ', '#', '%', '@'];
const FLAT_SPREAD: f32 = 0.12;
const DISPLAY_GAMMA: f32 = 2.2;
const SHADE_GAMMA: f32 = 0.6;

#[derive(Clone)]
pub(super) struct Glyph {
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

pub(super) enum Palette {
    ByShape {
        shades: Vec<Glyph>,
        shapes: Vec<Glyph>,
    },
    ByOrder(Vec<char>),
}

impl Palette {
    pub(super) fn new(theme: &Theme) -> Self {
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

    pub(super) fn choose(&self, lightness: [f32; SAMPLES]) -> char {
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

pub(super) fn coverage(glyph: char) -> [u8; SAMPLES] {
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

pub(super) fn mean(values: [f32; SAMPLES]) -> f32 {
    values.iter().sum::<f32>() / SAMPLES as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ramp_gets_denser_at_every_step() {
        let glyphs = Glyphs::new();
        let densities = RAMP.map(|character| glyphs.get(character).density);
        assert!(densities.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!((densities[0], densities[9]), (0.0, 1.0));
    }
}
