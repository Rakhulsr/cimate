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
