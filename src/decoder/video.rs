use std::{
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Command, Stdio},
};

use image::RgbaImage;

use super::{Frame, Round};
use crate::{Error, Result, config::FrameRate};

const DECODER_THREADS: &str = "2";

struct Clip {
    path: PathBuf,
    width: u32,
    height: u32,
    rate: FrameRate,
}

impl Clip {
    fn command(&self) -> Command {
        let (width, height) = (self.width, self.height);
        let mut command = Command::new("ffmpeg");
        command
            .args(["-nostdin", "-v", "error", "-protocol_whitelist", "file"])
            .args(["-threads", DECODER_THREADS, "-i"])
            .arg(&self.path)
            .args(["-an", "-sn", "-dn", "-pix_fmt", "rgba", "-f", "rawvideo"])
            .arg("-vf")
            .arg(format!(
                "fps={},\
                 scale={width}:{height}:force_original_aspect_ratio=increase:flags=bilinear,\
                 crop={width}:{height}",
                self.rate
            ))
            .stdin(Stdio::null());
        command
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
        Error::Video {
            path: self.path.clone(),
            reason: reason.into(),
        }
    }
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
    pub fn open(path: &Path, (width, height): (u32, u32), rate: FrameRate) -> Result<Opened> {
        let clip = Clip {
            path: std::path::absolute(path).map_err(|source| Error::access(path, source))?,
            width,
            height,
            rate,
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
}
