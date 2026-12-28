use std::{io, path::PathBuf};

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("cannot read {}", .path.display())]
    Read { path: PathBuf, source: io::Error },
    #[error("cannot write {}", .path.display())]
    Write { path: PathBuf, source: io::Error },
    #[error("cannot decode {}", .path.display())]
    Decode {
        path: PathBuf,
        source: image::ImageError,
    },
    #[error("cannot encode {}", .path.display())]
    EncodeImage {
        path: PathBuf,
        source: image::ImageError,
    },
    #[error("cannot encode GIF")]
    EncodeGif(#[from] gif::EncodingError),
    #[error("{} contains no frames", .0.display())]
    NoFrames(PathBuf),
    #[error("invalid character set: {0}")]
    InvalidCharset(&'static str),
    #[error("invalid color {0:?}, expected #rrggbb")]
    InvalidColor(String),
    #[error("invalid resolution {0:?}, expected 1080p, 1440p, 4k or WIDTHxHEIGHT up to 8192x8192")]
    InvalidResolution(String),
    #[error("the font file is not a valid TTF or OTF font")]
    InvalidFont(#[from] ab_glyph::InvalidFont),
    #[error("the font has no glyph for {0:?}")]
    MissingGlyph(char),
    #[error("font size {0} is out of range, expected 4 to 512")]
    InvalidFontSize(u32),
    #[error("canvas {width}x{height} is out of range, expected 1x1 to 16384x16384")]
    InvalidCanvas { width: u32, height: u32 },
    #[error("font size is too large for a {width}x{height} canvas")]
    FontTooLarge { width: u32, height: u32 },
    #[error("unsupported output format: {}", .0.display())]
    UnsupportedOutput(PathBuf),
    #[error("GIF supports at most 50 FPS, got {0}")]
    GifFrameRate(u32),
    #[error("ffmpeg was not found, install it to export MP4")]
    FfmpegNotFound,
    #[error("cannot run ffmpeg")]
    FfmpegIo(#[source] io::Error),
    #[error("ffmpeg failed: {0}")]
    FfmpegFailed(String),
}
