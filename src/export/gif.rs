use std::{
    fs::File,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use gif::{Encoder, Frame, Repeat};
use rayon::prelude::*;

use super::{AnimationOptions, FrameSink, create_file};
use crate::{
    Error, Result,
    animator::TimedGrid,
    color::{Rgb, blend, mix},
    renderer::Renderer,
};

const MAX_FPS: u32 = 50;
const MIN_DELAY: u64 = 2;
const CUBE_COLORS: u8 = 216;
const GRAY_LEVELS: u32 = 40;
const CUBE_BACKGROUND: u8 = 255;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Palette {
    Ramp { foreground: Rgb },
    Cube,
}

impl Palette {
    fn colors(self, background: Rgb) -> Vec<u8> {
        match self {
            Self::Ramp { foreground } => (0..=255u8)
                .flat_map(|level| mix(background, foreground, f32::from(level) / 255.0))
                .collect(),
            Self::Cube => (0..CUBE_COLORS)
                .map(|index| [index / 36 * 51, index / 6 % 6 * 51, index % 6 * 51])
                .chain((1..GRAY_LEVELS).map(gray))
                .chain([background])
                .flatten()
                .collect(),
        }
    }

    fn background_index(self) -> u8 {
        match self {
            Self::Ramp { .. } => 0,
            Self::Cube => CUBE_BACKGROUND,
        }
    }

    fn index(self, background: Rgb, color: Rgb) -> u8 {
        match self {
            Self::Ramp { foreground } => ramp_index(background, foreground, color),
            Self::Cube => cube_index(color),
        }
    }
}

fn gray(level: u32) -> Rgb {
    [(level * 255 / GRAY_LEVELS) as u8; 3]
}

fn ramp_index(background: Rgb, foreground: Rgb, color: Rgb) -> u8 {
    let (mut projection, mut length) = (0i32, 0i32);
    for ((base, end), value) in background.into_iter().zip(foreground).zip(color) {
        let base = i32::from(base);
        let axis = i32::from(end) - base;
        projection += (i32::from(value) - base) * axis;
        length += axis * axis;
    }
    if length == 0 {
        return 0;
    }
    (projection * 255 / length).clamp(0, 255) as u8
}

fn cube_index(color: Rgb) -> u8 {
    let [red, green, blue] = color.map(|channel| ((u32::from(channel) + 25) / 51) as u8);
    let average = color.into_iter().map(u32::from).sum::<u32>() / 3;
    let level = ((average * GRAY_LEVELS + 127) / 255).clamp(1, GRAY_LEVELS - 1);
    if distance(color, gray(level)) < distance(color, [red * 51, green * 51, blue * 51]) {
        CUBE_COLORS + (level - 1) as u8
    } else {
        red * 36 + green * 6 + blue
    }
}

fn distance(left: Rgb, right: Rgb) -> u32 {
    left.into_iter()
        .zip(right)
        .map(|(left, right)| u32::from(left.abs_diff(right)).pow(2))
        .sum()
}

pub(super) struct GifSink {
    encoder: Encoder<BufWriter<File>>,
    path: PathBuf,
    palette: Palette,
    width: u16,
    height: u16,
    elapsed: Duration,
}

impl GifSink {
    pub(super) fn create(
        path: &Path,
        renderer: &Renderer,
        options: AnimationOptions,
    ) -> Result<Self> {
        if options.fps > MAX_FPS {
            return Err(Error::GifFrameRate(options.fps));
        }
        let canvas = renderer.canvas();
        let invalid = |_| Error::InvalidCanvas {
            width: canvas.width,
            height: canvas.height,
        };
        let width = u16::try_from(canvas.width).map_err(invalid)?;
        let height = u16::try_from(canvas.height).map_err(invalid)?;
        let colors = options.palette.colors(renderer.background());
        let writer = BufWriter::new(create_file(path)?);
        let mut encoder = Encoder::new(writer, width, height, &colors)?;
        encoder.set_repeat(Repeat::Infinite)?;
        Ok(Self {
            encoder,
            path: path.to_owned(),
            palette: options.palette,
            width,
            height,
            elapsed: Duration::ZERO,
        })
    }

    fn encode(&self, frame: &TimedGrid, renderer: &Renderer) -> Frame<'static> {
        let (palette, background) = (self.palette, renderer.background());
        let pixels = renderer.paint(
            &frame.grid,
            [palette.background_index()],
            |color, coverage| [palette.index(background, blend(background, color, coverage))],
        );
        let mut encoded = Frame::from_indexed_pixels(self.width, self.height, pixels, None);
        encoded.make_lzw_pre_encoded();
        encoded
    }
}

impl FrameSink for GifSink {
    fn write(&mut self, frames: &[TimedGrid], renderer: &Renderer) -> Result<()> {
        let encoded: Vec<Frame<'static>> = frames
            .par_iter()
            .map(|frame| self.encode(frame, renderer))
            .collect();
        for (mut frame, timed) in encoded.into_iter().zip(frames) {
            let start = centiseconds(self.elapsed);
            self.elapsed += timed.delay;
            let delay = centiseconds(self.elapsed)
                .saturating_sub(start)
                .max(MIN_DELAY);
            frame.delay = u16::try_from(delay).unwrap_or(u16::MAX);
            self.encoder.write_lzw_pre_encoded_frame(&frame)?;
        }
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<()> {
        let Self { encoder, path, .. } = *self;
        encoder
            .into_inner()?
            .flush()
            .map_err(|source| Error::Write { path, source })
    }
}

fn centiseconds(duration: Duration) -> u64 {
    (duration.as_secs_f64() * 100.0).round() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup(palette: Palette, background: Rgb, color: Rgb) -> Rgb {
        let colors = palette.colors(background);
        let start = usize::from(palette.index(background, color)) * 3;
        [colors[start], colors[start + 1], colors[start + 2]]
    }

    #[test]
    fn palettes_have_256_colors_and_keep_the_background() {
        let background = [12, 34, 56];
        for palette in [
            Palette::Cube,
            Palette::Ramp {
                foreground: [255; 3],
            },
        ] {
            let colors = palette.colors(background);
            assert_eq!(colors.len(), 768);
            let start = usize::from(palette.background_index()) * 3;
            assert_eq!(colors[start..start + 3], background);
        }
    }

    #[test]
    fn cube_lookup_stays_close_to_the_requested_color() {
        for color in [
            [0; 3],
            [255; 3],
            [128; 3],
            [255, 0, 0],
            [10, 200, 90],
            [77, 78, 76],
        ] {
            let found = lookup(Palette::Cube, [0; 3], color);
            assert!(distance(found, color) <= 3 * 26 * 26, "{color:?} {found:?}");
        }
    }

    #[test]
    fn ramp_lookup_is_exact_at_both_ends() {
        let (background, foreground) = ([10, 20, 30], [0, 255, 70]);
        let palette = Palette::Ramp { foreground };
        assert_eq!(lookup(palette, background, background), background);
        assert_eq!(lookup(palette, background, foreground), foreground);
    }

    #[test]
    fn identical_ramp_ends_do_not_divide_by_zero() {
        assert_eq!(ramp_index([5; 3], [5; 3], [200; 3]), 0);
    }
}
