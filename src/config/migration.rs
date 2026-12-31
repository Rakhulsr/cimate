use std::{fs, io::ErrorKind};

use toml_edit::DocumentMut;

use super::{
    change::{Change, open, write},
    source::{Directories, TEMPLATE},
};
use crate::{Error, Result, state::State};

pub fn migrate(directories: &Directories) -> Result<()> {
    let Some((document, state)) = old_settings(directories)? else {
        return Ok(());
    };
    let old = directories.user().join("config");
    state.save()?;
    write(&directories.user_config(), &document)?;
    match fs::rename(&old, directories.user().join("config.bak")) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(Error::access(&old, error)),
        _ => Ok(()),
    }
}

pub(super) fn old_settings(directories: &Directories) -> Result<Option<(DocumentMut, State)>> {
    let old = directories.user().join("config");
    let new = directories.user_config();
    if !old.is_file() || new.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(&old).map_err(|source| Error::access(&old, source))?;
    let mut document = open(&new, TEMPLATE)?;
    let mut state = State::load()?;
    for line in text.lines() {
        let invalid = || Error::invalid_config(&old, format!("invalid setting {line:?}"));
        let (key, value) = line.split_once('=').ok_or_else(invalid)?;
        let change = match key {
            "brightness" => Change::Brightness(value.parse().map_err(|_| invalid())?),
            "size" => Change::Size(value.parse().map_err(|_| invalid())?),
            "fps" => Change::FrameRate(value.parse().map_err(|_| invalid())?),
            "image" => {
                state.image.get_or_insert_with(|| value.into());
                continue;
            }
            _ => return Err(invalid()),
        };
        change.apply(&mut document);
    }
    Ok(Some((document, state)))
}
