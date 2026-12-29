use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use image::{
    AnimationDecoder, Frames, ImageDecoder, ImageResult, Limits,
    codecs::{gif::GifDecoder, webp::WebPDecoder},
};

use super::{Frame, Round};
use crate::{Error, Result, theme::Speed};

const LARGEST_CANVAS: u64 = 4096 * 4096;
const GIF_TRAILER: u8 = b';';

const SHORTEST_BELIEVABLE_DELAY: Duration = Duration::from_millis(20);
const BROWSER_DEFAULT_DELAY: Duration = Duration::from_millis(100);

fn believable(delay: Duration) -> Duration {
    if delay < SHORTEST_BELIEVABLE_DELAY {
        BROWSER_DEFAULT_DELAY
    } else {
        delay
    }
}

impl From<image::Frame> for Frame {
    fn from(frame: image::Frame) -> Self {
        Self {
            delay: believable(frame.delay().into()),
            image: frame.into_buffer(),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Format {
    Gif,
    WebP,
}

struct Clip {
    path: PathBuf,
    format: Format,
    bytes: Arc<[u8]>,
}

impl Clip {
    fn read(path: &Path, format: Format) -> Result<Self> {
        let mut bytes = fs::read(path).map_err(|source| Error::Read {
            path: path.to_owned(),
            source,
        })?;
        if matches!(format, Format::Gif) {
            bytes.push(GIF_TRAILER);
        }
        Ok(Self {
            path: path.to_owned(),
            format,
            bytes: bytes.into(),
        })
    }

    fn frames(&self) -> Result<Option<Frames<'static>>> {
        let bytes = Cursor::new(Arc::clone(&self.bytes));
        match self.format {
            Format::Gif => {
                let mut decoder = self.decoded(GifDecoder::new(bytes))?;
                self.decoded(decoder.set_limits(Limits::default()))?;
                Ok(Some(decoder.into_frames()))
            }
            Format::WebP => {
                let decoder = self.decoded(WebPDecoder::new(bytes))?;
                if !decoder.has_animation() {
                    return Ok(None);
                }
                self.check_canvas(decoder.dimensions())?;
                Ok(Some(decoder.into_frames()))
            }
        }
    }

    fn check_canvas(&self, (width, height): (u32, u32)) -> Result<()> {
        if (1..=LARGEST_CANVAS).contains(&(u64::from(width) * u64::from(height))) {
            Ok(())
        } else {
            Err(Error::InvalidDimensions {
                path: self.path.clone(),
                width,
                height,
            })
        }
    }

    fn decoded<T>(&self, result: ImageResult<T>) -> Result<T> {
        result.map_err(|source| Error::Decode {
            path: self.path.clone(),
            source,
        })
    }

    fn no_frames(&self) -> Error {
        Error::NoFrames {
            path: self.path.clone(),
        }
    }
}

pub(super) struct Animation {
    clip: Clip,
    speed: Speed,
    frames: Frames<'static>,
}

impl Animation {
    pub fn open(path: &Path, format: Format, speed: Speed) -> Result<Option<Self>> {
        let clip = Clip::read(path, format)?;
        let Some(mut frames) = clip.frames()? else {
            return Ok(None);
        };
        let first = clip.decoded(frames.next().ok_or_else(|| clip.no_frames())?)?;
        let Some(second) = frames.next() else {
            return Ok(None);
        };
        clip.decoded(second)?;
        clip.check_canvas(first.buffer().dimensions())?;
        let frames = clip.frames()?.ok_or_else(|| clip.no_frames())?;
        Ok(Some(Self {
            clip,
            speed,
            frames,
        }))
    }
}

impl Round for Animation {
    fn next(&mut self) -> Result<Option<Frame>> {
        let next = self.frames.next().transpose();
        Ok(self.clip.decoded(next)?.map(|frame| {
            let frame = Frame::from(frame);
            Frame {
                delay: self.speed.shorten(frame.delay),
                ..frame
            }
        }))
    }

    fn restart(&mut self) -> Result<()> {
        self.frames = self.clip.frames()?.ok_or_else(|| self.clip.no_frames())?;
        Ok(())
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::iter;

    use image::{Delay, ImageFormat, Rgba, RgbaImage, codecs::gif::GifEncoder};

    use super::*;
    use crate::{
        config::Config,
        decoder::{self, Moving, Source},
    };

    const COLORS: [[u8; 4]; 3] = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]];

    pub fn tiny_frames_gif((width, height): (u16, u16), delays: &[u16]) -> Vec<u8> {
        let mut gif = b"GIF89a".to_vec();
        gif.extend(width.to_le_bytes());
        gif.extend(height.to_le_bytes());
        gif.extend([0x80, 0, 0, 0, 0, 0, 255, 255, 255]);
        for delay in delays {
            gif.extend([0x21, 0xf9, 4, 0]);
            gif.extend(delay.to_le_bytes());
            gif.extend([0, 0]);
            gif.extend([0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 0x44, 1, 0]);
        }
        gif.push(GIF_TRAILER);
        gif
    }

    fn noise(seed: u32) -> RgbaImage {
        RgbaImage::from_fn(32, 24, |x, y| {
            let value = (x * 37 + y * 91 + seed * 53) % 200;
            Rgba([value as u8, (value / 2) as u8, seed as u8 * 60, 255])
        })
    }

    fn gif(images: impl IntoIterator<Item = RgbaImage>) -> Vec<u8> {
        let mut bytes = Vec::new();
        GifEncoder::new(&mut bytes)
            .encode_frames(images.into_iter().map(|image| {
                image::Frame::from_parts(image, 0, 0, Delay::from_numer_denom_ms(50, 1))
            }))
            .unwrap();
        bytes
    }

    fn webp((width, height): (u32, u32), frames: &[(RgbaImage, u32)]) -> Vec<u8> {
        let three = |value: u32| value.to_le_bytes()[..3].to_vec();
        let chunk = |name: &[u8], content: Vec<u8>| {
            [name, &(content.len() as u32).to_le_bytes(), &content].concat()
        };
        let canvas = [
            vec![0b0001_0010, 0, 0, 0],
            three(width - 1),
            three(height - 1),
        ]
        .concat();
        let mut body = b"WEBP".to_vec();
        body.extend(chunk(b"VP8X", canvas));
        body.extend(chunk(b"ANIM", vec![0; 6]));
        for (image, delay) in frames {
            let mut still = Cursor::new(Vec::new());
            image.write_to(&mut still, ImageFormat::WebP).unwrap();
            let position = vec![0; 6];
            let size = [three(image.width() - 1), three(image.height() - 1)].concat();
            let timing = [three(*delay), vec![0b10]].concat();
            let picture = still.into_inner()[12..].to_vec();
            body.extend(chunk(b"ANMF", [position, size, timing, picture].concat()));
        }
        chunk(b"RIFF", body)
    }

    fn open(bytes: &[u8]) -> Result<Source> {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("animation.bin");
        fs::write(&path, bytes).unwrap();
        decoder::open(&path, &Config::default())
    }

    fn repeat(mut frames: Moving) -> impl Iterator<Item = Result<Frame>> {
        iter::from_fn(move || {
            let next = frames.next().and_then(|frame| match frame {
                Some(frame) => Ok(Some(frame)),
                None => frames.restart().and_then(|()| frames.next()),
            });
            next.transpose()
        })
    }

    fn animation(bytes: &[u8]) -> impl Iterator<Item = Result<Frame>> + use<> {
        match open(bytes).unwrap() {
            Source::Moving(frames) => repeat(frames),
            Source::Still(_) => panic!("taken for a still"),
        }
    }

    #[test]
    fn delays_too_short_to_be_meant_become_a_tenth_of_a_second() {
        for (asked, used) in [
            (0, 100),
            (10, 100),
            (19, 100),
            (20, 20),
            (16_777_215, 16_777_215),
        ] {
            let delay = believable(Duration::from_millis(asked));
            assert_eq!(delay, Duration::from_millis(used), "{asked}");
        }
    }

    #[test]
    fn frames_keep_their_order_and_delay_in_every_round() {
        let frames = animation(&tiny_frames_gif((3, 2), &[0, 2, 30]));
        let delays: Vec<u128> = frames
            .take(7)
            .map(|frame| frame.unwrap().delay.as_millis())
            .collect();
        assert_eq!(delays, [100, 20, 300, 100, 20, 300, 100]);

        let images = COLORS.map(|color| RgbaImage::from_pixel(8, 6, Rgba(color)));
        let frames = animation(&gif(images.clone())).take(7);
        for (frame, expected) in frames.zip(images.iter().cycle()) {
            assert_eq!(frame.unwrap().image, *expected);
        }
    }

    #[test]
    fn the_speed_changes_every_delay() {
        for (speed, expected) in [(0.5, [200, 40, 600]), (2.0, [50, 10, 150])] {
            let directory = tempfile::tempdir().unwrap();
            let path = directory.path().join("animation.gif");
            fs::write(&path, tiny_frames_gif((3, 2), &[0, 2, 30])).unwrap();
            let speed = Speed::try_from(speed).unwrap();
            let mut frames = Animation::open(&path, Format::Gif, speed).unwrap().unwrap();
            let delays = expected.map(|_| frames.next().unwrap().unwrap().delay.as_millis());
            assert_eq!(delays, expected);
        }
    }

    #[test]
    fn an_animated_webp_plays_in_a_loop() {
        let images = [1, 2, 3].map(noise);
        let bytes = webp((32, 24), &images.clone().map(|image| (image, 40)));
        for (frame, expected) in animation(&bytes).take(7).zip(images.iter().cycle()) {
            let frame = frame.unwrap();
            assert_eq!(frame.image, *expected);
            assert_eq!(frame.delay, Duration::from_millis(40));
        }
    }

    #[test]
    fn an_animated_format_with_one_frame_is_a_still() {
        for bytes in [
            gif([noise(1)]),
            webp((32, 24), &[(noise(1), 40)]),
            tiny_frames_gif((1, 1), &[10]),
        ] {
            assert!(matches!(open(&bytes), Ok(Source::Still(_))));
        }
    }

    #[test]
    fn a_missing_trailer_is_not_damage() {
        let mut bytes = gif([1, 2, 3].map(noise));
        assert_eq!(bytes.pop(), Some(GIF_TRAILER));
        assert!(animation(&bytes).take(7).all(|frame| frame.is_ok()));

        let mut still = gif([noise(1)]);
        still.pop();
        assert!(matches!(open(&still), Ok(Source::Still(_))));
    }

    #[test]
    fn a_later_frame_cut_in_half_is_an_error_when_it_is_reached() {
        let gif = gif([1, 2, 3].map(noise));
        let webp = webp((32, 24), &[1, 2, 3].map(|seed| (noise(seed), 40)));
        for bytes in [gif, webp] {
            let mut frames = animation(&bytes[..bytes.len() - 40]);
            assert!(frames.next().unwrap().is_ok());
            assert!(frames.next().unwrap().is_ok());
            assert!(matches!(frames.next(), Some(Err(Error::Decode { .. }))));
        }
    }

    #[test]
    fn damage_in_the_first_two_frames_is_found_while_opening() {
        let gif = gif([1, 2].map(noise));
        let webp = webp((32, 24), &[1, 2].map(|seed| (noise(seed), 40)));
        for bytes in [&gif[..gif.len() - 40], &webp[..webp.len() - 40], &gif[..9]] {
            assert!(matches!(open(bytes), Err(Error::Decode { .. })));
        }
    }

    #[test]
    fn a_gif_without_frames_is_reported() {
        let bytes = tiny_frames_gif((4, 4), &[]);
        assert!(matches!(open(&bytes), Err(Error::NoFrames { .. })));
    }

    #[test]
    fn an_animation_with_an_unusable_canvas_is_rejected() {
        let small = [1, 2].map(|seed| (noise(seed), 40));
        for bytes in [
            tiny_frames_gif((0, 0), &[10, 10]),
            tiny_frames_gif((4097, 4096), &[10, 10]),
            webp((4097, 4096), &small),
            webp((40_000, 40_000), &small),
        ] {
            assert!(matches!(open(&bytes), Err(Error::InvalidDimensions { .. })));
        }
    }

    #[test]
    fn a_file_deleted_during_playback_keeps_playing() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("animation.gif");
        fs::write(&path, tiny_frames_gif((2, 2), &[10, 10])).unwrap();
        let Source::Moving(frames) = decoder::open(&path, &Config::default()).unwrap() else {
            panic!("taken for a still");
        };
        fs::remove_file(&path).unwrap();
        assert!(repeat(frames).take(5).all(|frame| frame.is_ok()));
    }
}
