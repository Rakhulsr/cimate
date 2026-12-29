use std::{
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Command, Stdio},
};

use image::RgbaImage;

use super::{Frame, Round};
use crate::{
    Error, Result,
    config::{Config, FrameRate},
    theme::{Fit, Speed},
    wallpaper::visible_detail,
};

const DECODER_THREADS: &str = "2";
const PROBED_SIZE: &str = "scale=1280:1280:force_original_aspect_ratio=decrease";

struct Clip {
    path: PathBuf,
    width: u32,
    height: u32,
    rate: FrameRate,
    speed: Speed,
    fit: Fit,
}

impl Clip {
    fn command(&self) -> Command {
        let mut command = Command::new("ffmpeg");
        read_input(&mut command, &self.path)
            .args(["-pix_fmt", "rgba", "-f", "rawvideo", "-vf"])
            .arg(self.filter());
        command
    }

    fn filter(&self) -> String {
        let (width, height) = (self.width, self.height);
        let speed = if self.speed == Speed::default() {
            String::new()
        } else {
            format!("setpts=PTS/{},", self.speed.factor())
        };
        let scale = match self.fit {
            Fit::Cover => format!(
                "scale={width}:{height}:force_original_aspect_ratio=increase:flags=bilinear,\
                 crop={width}:{height}"
            ),
            Fit::Contain => format!("scale={width}:{height}:flags=bilinear"),
        };
        format!("{speed}fps={},{scale}", self.rate)
    }

    fn start(&self) -> Result<Decoding> {
        let mut process = self
            .command()
            .arg("pipe:1")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(Error::Ffmpeg)?;
        let output = process.stdout.take();
        Ok(Decoding {
            process,
            output,
            frames: 0,
        })
    }

    fn frame_bytes(&self) -> usize {
        self.width as usize * self.height as usize * 4
    }

    fn image(&self, pixels: Vec<u8>) -> Result<RgbaImage> {
        RgbaImage::from_raw(self.width, self.height, pixels)
            .ok_or_else(|| self.failure("a frame is incomplete"))
    }

    fn failure(&self, reason: impl Into<String>) -> Error {
        failure(&self.path, reason)
    }
}

fn read_input<'a>(command: &'a mut Command, path: &Path) -> &'a mut Command {
    command
        .args(["-nostdin", "-v", "error", "-protocol_whitelist", "file"])
        .args(["-threads", DECODER_THREADS, "-i"])
        .arg(path)
        .args(["-an", "-sn", "-dn"])
        .stdin(Stdio::null())
}

fn failure(path: &Path, reason: impl Into<String>) -> Error {
    Error::Video {
        path: path.to_owned(),
        reason: reason.into(),
    }
}

fn dimensions(path: &Path) -> Result<(u32, u32)> {
    let probe = read_input(&mut Command::new("ffmpeg"), path)
        .args(["-vf", PROBED_SIZE, "-frames:v", "1"])
        .args(["-c:v", "ppm", "-f", "image2pipe", "pipe:1"])
        .output()
        .map_err(Error::Ffmpeg)?;
    ppm_dimensions(&probe.stdout).ok_or_else(|| {
        let message = String::from_utf8_lossy(&probe.stderr);
        failure(path, first_reason(&message))
    })
}

fn ppm_dimensions(image: &[u8]) -> Option<(u32, u32)> {
    let header = String::from_utf8_lossy(&image[..image.len().min(32)]);
    let mut words = header.split_ascii_whitespace();
    if words.next() != Some("P6") {
        return None;
    }
    let mut side = || words.next()?.parse::<u32>().ok().filter(|side| *side > 0);
    Some((side()?, side()?))
}

struct Decoding {
    process: Child,
    output: Option<ChildStdout>,
    frames: u64,
}

impl Decoding {
    fn read_frame(&mut self, bytes: usize) -> std::io::Result<Vec<u8>> {
        let mut pixels = Vec::with_capacity(bytes);
        if let Some(output) = &mut self.output {
            output.take(bytes as u64).read_to_end(&mut pixels)?;
        }
        Ok(pixels)
    }
}

impl Drop for Decoding {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

pub(super) enum Opened {
    Still(RgbaImage),
    Moving(Video),
}

pub(super) struct Video {
    clip: Clip,
    decoding: Decoding,
}

impl Video {
    pub fn open(path: &Path, config: &Config) -> Result<Opened> {
        let path = std::path::absolute(path).map_err(|source| Error::access(path, source))?;
        let fit = config.theme.layout.fit;
        let original = match fit {
            Fit::Cover => (1, 1),
            Fit::Contain => dimensions(&path)?,
        };
        let (width, height) = visible_detail(original, config);
        let clip = Clip {
            path,
            width,
            height,
            rate: config.frame_rate,
            speed: config.theme.animation.speed,
            fit,
        };
        let probe = clip
            .command()
            .args(["-frames:v", "2", "pipe:1"])
            .output()
            .map_err(Error::Ffmpeg)?;
        let mut pixels = probe.stdout;
        match pixels.len() / clip.frame_bytes() {
            0 => {
                let message = String::from_utf8_lossy(&probe.stderr);
                Err(clip.failure(first_reason(&message)))
            }
            1 => {
                pixels.truncate(clip.frame_bytes());
                clip.image(pixels).map(Opened::Still)
            }
            _ => {
                let decoding = clip.start()?;
                Ok(Opened::Moving(Self { clip, decoding }))
            }
        }
    }
}

impl Round for Video {
    fn next(&mut self) -> Result<Option<Frame>> {
        let pixels = self
            .decoding
            .read_frame(self.clip.frame_bytes())
            .map_err(|error| self.clip.failure(error.to_string()))?;
        if !pixels.is_empty() {
            self.decoding.frames += 1;
            return Ok(Some(Frame {
                image: self.clip.image(pixels)?,
                delay: self.clip.rate.interval(),
            }));
        }
        let status = self
            .decoding
            .process
            .wait()
            .map_err(|error| self.clip.failure(error.to_string()))?;
        if !status.success() {
            return Err(self.clip.failure(format!("ffmpeg stopped with {status}")));
        }
        if self.decoding.frames == 0 {
            return Err(self.clip.failure(ErrorKind::UnexpectedEof.to_string()));
        }
        Ok(None)
    }

    fn restart(&mut self) -> Result<()> {
        self.decoding = self.clip.start()?;
        Ok(())
    }
}

fn first_reason(message: &str) -> &str {
    let line = message.lines().next().unwrap_or("it has no video");
    match line.split_once("] ") {
        Some((source, reason)) if source.starts_with('[') => reason,
        _ => line,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reason_is_shown_without_the_internals_of_ffmpeg() {
        for (message, reason) in [
            (
                "[in#0 @ 0x55b1] moov atom not found\nmore\n",
                "moov atom not found",
            ),
            ("a [b] c", "a [b] c"),
            ("", "it has no video"),
        ] {
            assert_eq!(first_reason(message), reason);
        }
    }

    fn filter(theme: &str) -> String {
        let theme: crate::theme::Theme = toml_edit::de::from_str(theme).unwrap();
        Clip {
            path: PathBuf::new(),
            width: 64,
            height: 36,
            rate: FrameRate::default(),
            speed: theme.animation.speed,
            fit: theme.layout.fit,
        }
        .filter()
    }

    #[test]
    fn the_theme_decides_how_ffmpeg_prepares_the_frames() {
        assert_eq!(
            filter(""),
            "fps=10,scale=64:36:force_original_aspect_ratio=increase:flags=bilinear,crop=64:36"
        );
        assert_eq!(
            filter("[layout]\nfit = \"contain\"\n[animation]\nspeed = 2.5"),
            "setpts=PTS/2.5,fps=10,scale=64:36:flags=bilinear"
        );
    }

    #[test]
    fn the_size_of_a_video_is_read_from_its_first_frame() {
        assert_eq!(
            ppm_dimensions(b"P6\n1280 720\n255\n\0\xff"),
            Some((1280, 720))
        );
        for bytes in [&b""[..], b"P6", b"P6\n12", b"P6\n0 5\n255\n", b"P5\n1 1\n"] {
            assert_eq!(ppm_dimensions(bytes), None);
        }
    }
}
