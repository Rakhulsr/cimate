mod animation;
mod video;

use std::{path::Path, time::Duration};

use image::{
    DynamicImage, GenericImageView, ImageDecoder, ImageFormat, ImageReader, Rgba, RgbaImage,
    metadata::Orientation,
};

use crate::{Error, Result, config::FrameRate};
use animation::Animation;
use video::{Opened, Video};

pub struct Frame {
    pub image: RgbaImage,
    pub delay: Duration,
}

pub trait Round {
    fn next(&mut self) -> Result<Option<Frame>>;
    fn restart(&mut self) -> Result<()>;
}

pub type Moving = Box<dyn Round>;

pub enum Source {
    Still(Picture),
    Moving(Moving),
}

pub fn open(path: &Path, video_size: (u32, u32), video_rate: FrameRate) -> Result<Source> {
    let format = ImageReader::open(path)
        .and_then(ImageReader::with_guessed_format)
        .map_err(|source| Error::Read {
            path: path.to_owned(),
            source,
        })?
        .format();
    let animation = match format {
        Some(ImageFormat::Gif) => Animation::open(path, animation::Format::Gif)?,
        Some(ImageFormat::WebP) => Animation::open(path, animation::Format::WebP)?,
        Some(_) => None,
        None => {
            return Ok(match Video::open(path, video_size, video_rate)? {
                Opened::Still(image) => Source::Still(Picture {
                    pixels: image.into(),
                    orientation: Orientation::NoTransforms,
                }),
                Opened::Moving(video) => Source::Moving(Box::new(video)),
            });
        }
    };
    match animation {
        Some(animation) => Ok(Source::Moving(Box::new(animation))),
        None => decode(path).map(Source::Still),
    }
}

// Pixels stay as decoded and are turned while reading: a converted or rotated copy would double the
// memory a large photo takes.
#[derive(Debug)]
pub struct Picture {
    pixels: DynamicImage,
    orientation: Orientation,
}

impl GenericImageView for Picture {
    type Pixel = Rgba<u8>;

    fn dimensions(&self) -> (u32, u32) {
        let (width, height) = self.pixels.dimensions();
        match self.orientation {
            Orientation::NoTransforms
            | Orientation::Rotate180
            | Orientation::FlipHorizontal
            | Orientation::FlipVertical => (width, height),
            Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH => (height, width),
        }
    }

    fn get_pixel(&self, x: u32, y: u32) -> Rgba<u8> {
        let (width, height) = self.pixels.dimensions();
        let (x, y) = match self.orientation {
            Orientation::NoTransforms => (x, y),
            Orientation::Rotate90 => (y, height - 1 - x),
            Orientation::Rotate180 => (width - 1 - x, height - 1 - y),
            Orientation::Rotate270 => (width - 1 - y, x),
            Orientation::FlipHorizontal => (width - 1 - x, y),
            Orientation::FlipVertical => (x, height - 1 - y),
            Orientation::Rotate90FlipH => (y, x),
            Orientation::Rotate270FlipH => (width - 1 - y, height - 1 - x),
        };
        self.pixels.get_pixel(x, y)
    }
}

pub fn decode(path: &Path) -> Result<Picture> {
    let read_error = |source| Error::Read {
        path: path.to_owned(),
        source,
    };
    let decode_error = |source| Error::Decode {
        path: path.to_owned(),
        source,
    };

    let mut decoder = ImageReader::open(path)
        .and_then(ImageReader::with_guessed_format)
        .map_err(read_error)?
        .into_decoder()
        .map_err(decode_error)?;
    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 {
        return Err(Error::InvalidDimensions {
            path: path.to_owned(),
            width,
            height,
        });
    }
    let orientation = decoder.orientation().map_err(decode_error)?;
    Ok(Picture {
        pixels: DynamicImage::from_decoder(decoder).map_err(decode_error)?,
        orientation,
    })
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};

    use image::codecs::gif::GifEncoder;

    use super::*;

    fn seen(picture: &Picture) -> RgbaImage {
        RgbaImage::from_fn(picture.width(), picture.height(), |x, y| {
            picture.get_pixel(x, y)
        })
    }

    #[test]
    fn a_turned_photo_reads_as_if_it_had_been_rotated() {
        let pixels = DynamicImage::from(RgbaImage::from_fn(5, 3, |x, y| {
            Rgba([x as u8, y as u8, 0, 255])
        }));
        for orientation in (1..=8).filter_map(Orientation::from_exif) {
            let mut rotated = pixels.clone();
            rotated.apply_orientation(orientation);
            let picture = Picture {
                pixels: pixels.clone(),
                orientation,
            };
            assert_eq!(seen(&picture), rotated.into_rgba8(), "{orientation:?}");
        }
    }

    #[test]
    fn decodes_lossless_formats_by_content() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("image.bin");
        let original = RgbaImage::from_fn(6, 4, |x, y| Rgba([x as u8 * 40, y as u8 * 60, 9, 255]));
        for format in [
            ImageFormat::Png,
            ImageFormat::Bmp,
            ImageFormat::Tiff,
            ImageFormat::WebP,
            ImageFormat::Qoi,
        ] {
            original.save_with_format(&path, format).unwrap();
            assert_eq!(seen(&decode(&path).unwrap()), original, "{format:?}");
        }
    }

    #[test]
    fn decodes_jpeg() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("image.jpg");
        image::RgbImage::new(16, 8).save(&path).unwrap();
        assert_eq!(decode(&path).unwrap().dimensions(), (16, 8));
    }

    #[test]
    fn keeps_transparency() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("image.png");
        let original = RgbaImage::from_pixel(2, 2, Rgba([200, 100, 50, 0]));
        original.save(&path).unwrap();
        assert_eq!(seen(&decode(&path).unwrap()), original);
    }

    #[test]
    fn animated_gif_yields_its_first_frame() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("image.gif");
        let first = RgbaImage::from_pixel(4, 3, Rgba([255, 0, 0, 255]));
        let second = RgbaImage::from_pixel(4, 3, Rgba([0, 0, 255, 255]));
        GifEncoder::new(File::create(&path).unwrap())
            .encode_frames([first.clone(), second].map(image::Frame::new))
            .unwrap();
        assert_eq!(seen(&decode(&path).unwrap()), first);
    }

    #[test]
    fn missing_file_is_a_read_error() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("missing.png");
        assert!(matches!(decode(&path), Err(Error::Read { .. })));
        assert!(matches!(
            open(&path, (640, 360), FrameRate::default()),
            Err(Error::Read { .. })
        ));
    }

    #[test]
    fn an_image_without_pixels_is_rejected() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("image.gif");
        fs::write(&path, animation::tests::tiny_frames_gif((0, 0), &[10])).unwrap();
        for result in [
            decode(&path).map(Source::Still),
            open(&path, (640, 360), FrameRate::default()),
        ] {
            assert!(matches!(
                result,
                Err(Error::InvalidDimensions {
                    width: 0,
                    height: 0,
                    ..
                })
            ));
        }
    }

    #[test]
    fn a_file_with_one_picture_is_a_still() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("image.bin");
        let original = RgbaImage::from_pixel(6, 4, Rgba([200, 30, 10, 255]));
        for format in [ImageFormat::Png, ImageFormat::WebP, ImageFormat::Gif] {
            original.save_with_format(&path, format).unwrap();
            let Source::Still(picture) = open(&path, (640, 360), FrameRate::default()).unwrap()
            else {
                panic!("{format:?} was taken for an animation");
            };
            assert_eq!(seen(&picture), original, "{format:?}");
        }
    }

    #[test]
    fn corrupt_and_empty_files_are_decode_errors() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("image.png");
        for content in [&b"not an image"[..], b""] {
            fs::write(&path, content).unwrap();
            assert!(matches!(decode(&path), Err(Error::Decode { .. })));
        }
    }
}
