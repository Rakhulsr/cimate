use std::{io, path::PathBuf};

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("cannot read {}", .path.display())]
    Read { path: PathBuf, source: io::Error },
    #[error("cannot decode {}", .path.display())]
    Decode {
        path: PathBuf,
        source: image::ImageError,
    },
    #[error("{} has no frames", .path.display())]
    NoFrames { path: PathBuf },
    #[error("cannot draw {}, a size of {width}x{height} is not supported", .path.display())]
    InvalidDimensions {
        path: PathBuf,
        width: u32,
        height: u32,
    },
    #[error("cannot run ffmpeg, install it to use a video")]
    Ffmpeg(#[source] io::Error),
    #[error("cannot play {}: {reason}", .path.display())]
    Video { path: PathBuf, reason: String },
    #[error("cannot reach Kitty; run `cimate init`, close every Kitty window and open it again")]
    NoKittySocket,
    #[error("lost the connection to Kitty")]
    Kitty(#[source] io::Error),
    #[error("Kitty did not accept a frame: {reply}")]
    FrameRefused { reply: String },
    #[error("cannot start the background player")]
    Launch(#[source] io::Error),
    #[error("the wallpaper does not move: {reason}")]
    Player { reason: String },
    #[error("cannot encode a frame")]
    Encode(#[source] image::ImageError),
    #[error("set HOME to an absolute path")]
    NoHomeDirectory,
    #[error("cannot access {}", .path.display())]
    Access { path: PathBuf, source: io::Error },
    #[error("invalid setting {line:?} in {}", .path.display())]
    InvalidSetting { path: PathBuf, line: String },
    #[error("cannot write {}", .path.display())]
    Write {
        path: PathBuf,
        source: image::ImageError,
    },
    #[error("cannot run kitten")]
    Kitten(#[source] io::Error),
    #[error(
        "wallpaper saved to {}, but Kitty did not accept it; run `cimate init` and restart Kitty",
        .image.display()
    )]
    KittyRefused { image: PathBuf },
}

impl Error {
    pub(crate) fn access(path: &std::path::Path, source: io::Error) -> Self {
        Self::Access {
            path: path.to_owned(),
            source,
        }
    }
}
