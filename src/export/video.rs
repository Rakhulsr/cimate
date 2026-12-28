use std::{
    ffi::OsString,
    io::{ErrorKind, Read, Write},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    thread::{self, JoinHandle},
    time::Duration,
};

use rayon::prelude::*;

use super::{AnimationOptions, FrameSink};
use crate::{Error, Result, animator::TimedGrid, renderer::Renderer};

pub(super) struct VideoSink {
    child: Child,
    stdin: Option<ChildStdin>,
    log: Option<JoinHandle<String>>,
    fps: u32,
    elapsed: Duration,
    written: u64,
}

impl VideoSink {
    pub(super) fn create(
        path: &Path,
        renderer: &Renderer,
        options: AnimationOptions,
    ) -> Result<Self> {
        let canvas = renderer.canvas();
        let [red, green, blue] = renderer.background();
        let filters = format!(
            "pad=ceil(iw/2)*2:ceil(ih/2)*2:color=0x{red:02x}{green:02x}{blue:02x},\
             scale=out_color_matrix=bt709:out_range=tv,format=yuv420p,\
             setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709"
        );
        let mut target = OsString::from("file:");
        target.push(path);

        let mut child = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(["-f", "rawvideo", "-pixel_format", "rgb24"])
            .arg("-video_size")
            .arg(format!("{}x{}", canvas.width, canvas.height))
            .arg("-framerate")
            .arg(options.fps.to_string())
            .args(["-i", "pipe:0", "-an", "-vf", &filters])
            .args(["-c:v", "libx264", "-preset", "medium", "-crf"])
            .arg(options.crf.to_string())
            .args(["-movflags", "+faststart", "-f", "mp4"])
            .arg(target)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|source| match source.kind() {
                ErrorKind::NotFound => Error::FfmpegNotFound,
                _ => Error::FfmpegIo(source),
            })?;

        let stdin = child.stdin.take();
        let log = child.stderr.take().map(|mut stderr| {
            thread::spawn(move || {
                let mut bytes = Vec::new();
                let _ = stderr.read_to_end(&mut bytes);
                String::from_utf8_lossy(&bytes).trim().to_owned()
            })
        });
        Ok(Self {
            child,
            stdin,
            log,
            fps: options.fps,
            elapsed: Duration::ZERO,
            written: 0,
        })
    }

    fn close(&mut self) -> Result<()> {
        drop(self.stdin.take());
        let status = self.child.wait().map_err(Error::FfmpegIo)?;
        let log = self
            .log
            .take()
            .and_then(|handle| handle.join().ok())
            .unwrap_or_default();
        if status.success() {
            Ok(())
        } else {
            Err(Error::FfmpegFailed(format!("{status}: {log}")))
        }
    }

    fn send(&mut self, pixels: &[u8]) -> Result<()> {
        let outcome = match self.stdin.as_mut() {
            Some(stdin) => stdin.write_all(pixels),
            None => Err(ErrorKind::BrokenPipe.into()),
        };
        outcome.or_else(|source| {
            self.close()?;
            Err(Error::FfmpegIo(source))
        })
    }
}

impl FrameSink for VideoSink {
    fn write(&mut self, frames: &[TimedGrid], renderer: &Renderer) -> Result<()> {
        let images: Vec<_> = frames
            .par_iter()
            .map(|frame| renderer.render(&frame.grid))
            .collect();
        for (image, frame) in images.iter().zip(frames) {
            self.elapsed += frame.delay;
            let due = (self.elapsed.as_secs_f64() * f64::from(self.fps)).round() as u64;
            while self.written < due {
                self.send(image.as_raw())?;
                self.written += 1;
            }
        }
        Ok(())
    }

    fn finish(mut self: Box<Self>) -> Result<()> {
        self.close()
    }
}

impl Drop for VideoSink {
    fn drop(&mut self) {
        if self.stdin.take().is_some() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}
