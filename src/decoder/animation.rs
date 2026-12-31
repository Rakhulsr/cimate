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
pub(super) mod tests;
