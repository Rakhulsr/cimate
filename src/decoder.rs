use std::{fs::File, io::BufReader, path::Path, time::Duration};

use image::{
    AnimationDecoder, DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageReader, Limits,
    RgbImage, RgbaImage, codecs::gif::GifDecoder,
};

use crate::{
    Error, Result,
    color::{Rgb, blend},
};

const MIN_DELAY: Duration = Duration::from_millis(20);
const FALLBACK_DELAY: Duration = Duration::from_millis(100);

pub struct SourceFrame {
    pub image: RgbImage,
    pub delay: Duration,
}

pub type SourceFrames = Box<dyn Iterator<Item = Result<SourceFrame>>>;

pub enum Source {
    Still(RgbImage),
    Animated(SourceFrames),
}

impl Source {
    pub fn open(path: &Path, background: Rgb) -> Result<Self> {
        let read_error = |source| Error::Read {
            path: path.to_owned(),
            source,
        };
        let decode_error = |source| decode_error(path, source);

        let reader = ImageReader::open(path)
            .and_then(ImageReader::with_guessed_format)
            .map_err(read_error)?;
        if reader.format() == Some(ImageFormat::Gif) {
            return open_gif(path, reader.into_inner(), background);
        }

        let mut decoder = reader.into_decoder().map_err(decode_error)?;
        let orientation = decoder.orientation().map_err(decode_error)?;
        let mut image = DynamicImage::from_decoder(decoder).map_err(decode_error)?;
        image.apply_orientation(orientation);
        Ok(Self::Still(flatten(&image.into_rgba8(), background)))
    }

    pub fn into_first_image(self, path: &Path) -> Result<RgbImage> {
        match self {
            Self::Still(image) => Ok(image),
            Self::Animated(mut frames) => match frames.next() {
                Some(frame) => Ok(frame?.image),
                None => Err(Error::NoFrames(path.to_owned())),
            },
        }
    }
}

fn open_gif(path: &Path, reader: BufReader<File>, background: Rgb) -> Result<Source> {
    let mut decoder = GifDecoder::new(reader).map_err(|source| decode_error(path, source))?;
    decoder
        .set_limits(Limits::default())
        .map_err(|source| decode_error(path, source))?;

    let owned_path = path.to_owned();
    let mut frames = decoder
        .into_frames()
        .map(move |frame| -> Result<SourceFrame> {
            let frame = frame.map_err(|source| decode_error(&owned_path, source))?;
            let (numerator, denominator) = frame.delay().numer_denom_ms();
            Ok(SourceFrame {
                image: flatten(frame.buffer(), background),
                delay: normalize_delay(numerator, denominator),
            })
        });

    let first = frames
        .next()
        .ok_or_else(|| Error::NoFrames(path.to_owned()))??;
    match frames.next() {
        None => Ok(Source::Still(first.image)),
        Some(second) => Ok(Source::Animated(Box::new(
            [Ok(first), second].into_iter().chain(frames),
        ))),
    }
}

fn decode_error(path: &Path, source: ImageError) -> Error {
    Error::Decode {
        path: path.to_owned(),
        source,
    }
}

fn normalize_delay(numerator: u32, denominator: u32) -> Duration {
    let millis = f64::from(numerator) / f64::from(denominator.max(1));
    let delay = Duration::from_secs_f64(millis / 1000.0);
    if delay < MIN_DELAY {
        FALLBACK_DELAY
    } else {
        delay
    }
}

fn flatten(image: &RgbaImage, background: Rgb) -> RgbImage {
    RgbImage::from_fn(image.width(), image.height(), |x, y| {
        let [red, green, blue, alpha] = image.get_pixel(x, y).0;
        image::Rgb(blend(background, [red, green, blue], alpha))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn very_short_delays_use_the_browser_fallback() {
        assert_eq!(normalize_delay(0, 1), FALLBACK_DELAY);
        assert_eq!(normalize_delay(10, 1), FALLBACK_DELAY);
        assert_eq!(normalize_delay(40, 1), Duration::from_millis(40));
    }

    #[test]
    fn transparent_pixels_take_the_background() {
        let image = RgbaImage::from_raw(2, 1, vec![9, 9, 9, 0, 1, 2, 3, 255]).unwrap();
        assert_eq!(
            flatten(&image, [50, 60, 70]).into_raw(),
            [50, 60, 70, 1, 2, 3]
        );
    }

    #[test]
    fn decodes_every_lossless_format_by_content() {
        let directory = tempfile::tempdir().unwrap();
        let original = RgbImage::from_fn(6, 4, |x, y| image::Rgb([x as u8 * 40, y as u8 * 60, 9]));
        for format in [
            ImageFormat::Png,
            ImageFormat::Bmp,
            ImageFormat::Tiff,
            ImageFormat::WebP,
            ImageFormat::Qoi,
            ImageFormat::Pnm,
        ] {
            let path = directory.path().join("image.bin");
            original.save_with_format(&path, format).unwrap();
            let decoded = Source::open(&path, [0; 3])
                .and_then(|source| source.into_first_image(&path))
                .unwrap();
            assert_eq!(decoded, original, "{format:?}");
        }
    }

    #[test]
    fn decodes_jpeg() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("image.jpg");
        RgbImage::new(16, 8).save(&path).unwrap();
        let decoded = Source::open(&path, [0; 3])
            .and_then(|source| source.into_first_image(&path))
            .unwrap();
        assert_eq!(decoded.dimensions(), (16, 8));
    }

    #[test]
    fn reports_missing_and_corrupt_files() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("image.png");
        assert!(matches!(
            Source::open(&path, [0; 3]),
            Err(Error::Read { .. })
        ));
        std::fs::write(&path, b"not an image").unwrap();
        assert!(matches!(
            Source::open(&path, [0; 3]),
            Err(Error::Decode { .. })
        ));
    }
}
