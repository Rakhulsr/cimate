use std::path::Path;

use image::{DynamicImage, ImageDecoder, ImageReader, RgbaImage};

use crate::{Error, Result};

pub fn decode(path: &Path) -> Result<RgbaImage> {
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
    let orientation = decoder.orientation().map_err(decode_error)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(decode_error)?;
    image.apply_orientation(orientation);
    Ok(image.into_rgba8())
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};

    use image::{Frame, ImageFormat, Rgba, codecs::gif::GifEncoder};

    use super::*;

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
            assert_eq!(decode(&path).unwrap(), original, "{format:?}");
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
        assert_eq!(decode(&path).unwrap(), original);
    }

    #[test]
    fn animated_gif_yields_its_first_frame() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("image.gif");
        let first = RgbaImage::from_pixel(4, 3, Rgba([255, 0, 0, 255]));
        let second = RgbaImage::from_pixel(4, 3, Rgba([0, 0, 255, 255]));
        GifEncoder::new(File::create(&path).unwrap())
            .encode_frames([Frame::new(first.clone()), Frame::new(second)])
            .unwrap();
        assert_eq!(decode(&path).unwrap(), first);
    }

    #[test]
    fn missing_file_is_a_read_error() {
        let directory = tempfile::tempdir().unwrap();
        let result = decode(&directory.path().join("missing.png"));
        assert!(matches!(result, Err(Error::Read { .. })));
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
