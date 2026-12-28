mod gif;
mod png;
mod video;

use std::{fs::File, path::Path};

use rayon::prelude::*;

use crate::{
    Error, Result,
    animator::{Animation, TimedGrid},
    renderer::Renderer,
};

pub use self::{gif::Palette, png::write_png};

const BATCH_BYTES: usize = 256 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputFormat {
    Text,
    Png,
    Gif,
    Mp4,
}

impl OutputFormat {
    pub fn from_path(path: &Path) -> Result<Self> {
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase);
        match extension.as_deref() {
            Some("txt") => Ok(Self::Text),
            Some("png") => Ok(Self::Png),
            Some("gif") => Ok(Self::Gif),
            Some("mp4") => Ok(Self::Mp4),
            _ => Err(Error::UnsupportedOutput(path.to_owned())),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct AnimationOptions {
    pub fps: u32,
    pub crf: u8,
    pub palette: Palette,
}

pub trait FrameSink {
    fn write(&mut self, frames: &[TimedGrid], renderer: &Renderer) -> Result<()>;
    fn finish(self: Box<Self>) -> Result<()>;
}

pub fn write_animation(
    animation: &Animation,
    renderer: &Renderer,
    path: &Path,
    options: AnimationOptions,
    mut on_progress: impl FnMut(usize, usize),
) -> Result<()> {
    let mut sink: Box<dyn FrameSink> = match OutputFormat::from_path(path)? {
        OutputFormat::Gif => Box::new(gif::GifSink::create(path, renderer, options)?),
        OutputFormat::Mp4 => Box::new(video::VideoSink::create(path, renderer, options)?),
        OutputFormat::Text | OutputFormat::Png => {
            return Err(Error::UnsupportedOutput(path.to_owned()));
        }
    };

    let total = animation.len();
    let batch = batch_size(renderer);
    for start in (0..total).step_by(batch) {
        let end = (start + batch).min(total);
        let frames: Vec<TimedGrid> = (start..end)
            .into_par_iter()
            .filter_map(|index| animation.frame(index))
            .collect();
        sink.write(&frames, renderer)?;
        on_progress(end, total);
    }
    sink.finish()
}

fn batch_size(renderer: &Renderer) -> usize {
    let canvas = renderer.canvas();
    let frame_bytes = canvas.width as usize * canvas.height as usize * 3;
    (BATCH_BYTES / frame_bytes).clamp(1, rayon::current_num_threads().max(1))
}

fn create_file(path: &Path) -> Result<File> {
    File::create(path).map_err(|source| Error::Write {
        path: path.to_owned(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_comes_from_the_extension() {
        for (name, format) in [
            ("a.txt", OutputFormat::Text),
            ("a.PNG", OutputFormat::Png),
            ("a.b.gif", OutputFormat::Gif),
            ("a.mp4", OutputFormat::Mp4),
        ] {
            assert_eq!(OutputFormat::from_path(Path::new(name)).unwrap(), format);
        }
        assert!(OutputFormat::from_path(Path::new("gif")).is_err());
        assert!(OutputFormat::from_path(Path::new("a.webm")).is_err());
    }
}
