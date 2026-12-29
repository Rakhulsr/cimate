use std::{
    env, fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};

use serde::de::DeserializeOwned;

use super::base_directory;
use crate::{Error, Result};

const BYTE_ORDER_MARK: char = '\u{feff}';
const CONFIG_FILE: &str = "config.toml";
pub const TEMPLATE: &str = include_str!("template.toml");

pub struct Directories {
    portable: Option<PathBuf>,
    user: PathBuf,
}

impl Directories {
    pub fn find() -> Result<Self> {
        Ok(Self {
            portable: env::current_exe()
                .ok()
                .and_then(|program| program.parent().map(Path::to_owned)),
            user: base_directory("XDG_CONFIG_HOME", ".config")?.join("cimate"),
        })
    }

    pub fn user(&self) -> &Path {
        &self.user
    }

    pub fn user_config(&self) -> PathBuf {
        self.user.join(CONFIG_FILE)
    }

    pub fn config(&self) -> Result<Option<(PathBuf, String)>> {
        for directory in self.portable.iter().chain([&self.user]) {
            let path = directory.join(CONFIG_FILE);
            if let Some(text) = read(&path)? {
                return Ok(Some((path, text)));
            }
        }
        Ok(None)
    }

    pub fn export(&self) -> Result<()> {
        fs::create_dir_all(&self.user).map_err(|source| Error::access(&self.user, source))?;
        write_if_missing(&self.user_config(), TEMPLATE)
    }
}

pub fn parse<T: DeserializeOwned>(path: &Path, text: &str) -> Result<T> {
    toml_edit::de::from_str(text).map_err(|error| Error::invalid_config(path, error))
}

fn read(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(match text.strip_prefix(BYTE_ORDER_MARK) {
            Some(text) => text.to_owned(),
            None => text,
        })),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(source) => Err(Error::access(path, source)),
    }
}

fn write_if_missing(path: &Path, text: &str) -> Result<()> {
    let mut file = match fs::File::create_new(path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::AlreadyExists => return Ok(()),
        Err(source) => return Err(Error::access(path, source)),
    };
    file.write_all(text.as_bytes()).map_err(|source| {
        let _ = fs::remove_file(path);
        Error::access(path, source)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_config_beside_the_program_wins_over_the_one_of_the_user() {
        let root = tempfile::tempdir().unwrap();
        let (portable, user) = (root.path().join("program"), root.path().join("user"));
        let directories = Directories {
            portable: Some(portable.clone()),
            user: user.clone(),
        };
        assert_eq!(directories.config().unwrap(), None);
        for directory in [user, portable] {
            fs::create_dir(&directory).unwrap();
            let path = directory.join(CONFIG_FILE);
            fs::write(&path, "\u{feff}[ascii]").unwrap();
            let found = directories.config().unwrap();
            assert_eq!(found, Some((path, "[ascii]".into())));
        }
    }
}
