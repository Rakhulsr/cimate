use std::{
    io::{BufWriter, Write},
    path::Path,
};

use image::{ImageFormat, RgbImage};

use super::create_file;
use crate::{Error, Result};

pub fn write_png(image: &RgbImage, path: &Path) -> Result<()> {
    let mut buffer = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut buffer, ImageFormat::Png)
        .map_err(|source| Error::EncodeImage {
            path: path.to_owned(),
            source,
        })?;
    let mut writer = BufWriter::new(create_file(path)?);
    writer
        .write_all(buffer.get_ref())
        .and_then(|()| writer.flush())
        .map_err(|source| Error::Write {
            path: path.to_owned(),
            source,
        })
}
