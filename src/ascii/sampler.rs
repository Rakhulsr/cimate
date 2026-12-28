use std::ops::Range;

use image::{GenericImageView, Rgb, RgbImage, Rgba};

struct Span {
    pixels: Range<u32>,
    weights: Vec<f32>,
}

// `imageops::resize` gives the same result but keeps a float copy of the image, one row per output
// row, which takes as much memory as a large photo itself.
pub fn resize<I>(image: &I, width: u32, height: u32) -> RgbImage
where
    I: GenericImageView<Pixel = Rgba<u8>>,
{
    let columns: Vec<Span> = spans(image.width(), width).collect();
    let mut line = vec![[0.0; 3]; image.width() as usize];
    let mut samples = RgbImage::new(width, height);
    for (y, rows) in (0..).zip(spans(image.height(), height)) {
        line.fill([0.0; 3]);
        for (row, weight) in rows.pixels.zip(rows.weights) {
            for (x, sum) in (0..).zip(&mut line) {
                add(
                    sum,
                    over_black(image.get_pixel(x, row)).map(f32::from),
                    weight,
                );
            }
        }
        for (x, column) in (0..).zip(&columns) {
            let mut sum = [0.0; 3];
            let pixels = &line[column.pixels.start as usize..column.pixels.end as usize];
            for (&color, &weight) in pixels.iter().zip(&column.weights) {
                add(&mut sum, color, weight);
            }
            samples.put_pixel(x, y, Rgb(sum.map(|channel| channel.round() as u8)));
        }
    }
    samples
}

fn spans(from: u32, to: u32) -> impl Iterator<Item = Span> {
    let ratio = from as f32 / to as f32;
    let reach = ratio.max(1.0);
    (0..to).map(move |index| {
        let center = (index as f32 + 0.5) * ratio;
        let start = ((center - reach).floor() as u32).min(from - 1);
        let end = ((center + reach).ceil() as u32).clamp(start + 1, from);
        let mut weights: Vec<f32> = (start..end)
            .map(|pixel| (1.0 - ((pixel as f32 - (center - 0.5)) / reach).abs()).max(0.0))
            .collect();
        let total: f32 = weights.iter().sum();
        weights.iter_mut().for_each(|weight| *weight /= total);
        Span {
            pixels: start..end,
            weights,
        }
    })
}

fn add(sum: &mut [f32; 3], color: [f32; 3], weight: f32) {
    for (total, channel) in sum.iter_mut().zip(color) {
        *total += channel * weight;
    }
}

// Resampling before this would bleed the hidden color of transparent pixels into neighbors.
fn over_black(Rgba([red, green, blue, alpha]): Rgba<u8>) -> [u8; 3] {
    [red, green, blue].map(|channel| (u16::from(channel) * u16::from(alpha) / 255) as u8)
}

#[cfg(test)]
mod tests {
    use image::{
        DynamicImage, RgbaImage,
        imageops::{self, FilterType},
    };

    use super::*;

    #[test]
    fn matches_the_triangle_filter_of_the_image_crate() {
        let image = RgbaImage::from_fn(97, 61, |x, y| {
            Rgba([
                (x * 37 % 256) as u8,
                (y * 53 % 256) as u8,
                (x * y % 256) as u8,
                255,
            ])
        });
        for (width, height) in [(1, 1), (20, 33), (97, 61), (200, 150), (13, 400)] {
            let expected = imageops::resize(&image, width, height, FilterType::Triangle);
            assert_eq!(
                resize(&image, width, height),
                DynamicImage::from(expected).into_rgb8(),
                "{width}x{height}"
            );
        }
    }
}
