use super::{
    Cell, Rgb, SAMPLES,
    palette::{Palette, mean},
};
use crate::theme::{ColorMode, Theme};

pub(super) struct Artist<'a> {
    theme: &'a Theme,
    palette: Palette,
}

impl<'a> Artist<'a> {
    pub(super) fn new(theme: &'a Theme) -> Self {
        Self {
            theme,
            palette: Palette::new(theme),
        }
    }

    pub(super) fn cell(&self, samples: &[Rgb; SAMPLES]) -> Cell {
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
