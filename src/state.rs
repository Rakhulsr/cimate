use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use crate::{Error, Result, file, wallpaper::data_directory};

const OFF: &str = "power=off";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Power {
    #[default]
    On,
    Off,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct State {
    pub image: Option<PathBuf>,
    pub power: Power,
}

impl State {
    pub fn load() -> Result<Self> {
        let path = path()?;
        match fs::read_to_string(&path) {
            Ok(text) => Ok(Self::parse(&text)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(Error::access(&path, source)),
        }
    }

    pub fn save(&self) -> Result<()> {
        let path = path()?;
        path.parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| file::write(&path, self.to_text()))
            .map_err(|source| Error::access(&path, source))
    }

    fn parse(text: &str) -> Self {
        Self {
            image: text
                .lines()
                .find_map(|line| line.strip_prefix("image="))
                .map(PathBuf::from),
            power: if text.lines().any(|line| line == OFF) {
                Power::Off
            } else {
                Power::On
            },
        }
    }

    fn to_text(&self) -> String {
        let image = self
            .image
            .as_deref()
            .and_then(Path::to_str)
            .filter(|image| !image.contains(['\n', '\r']))
            .map(|image| format!("image={image}\n"))
            .unwrap_or_default();
        match self.power {
            Power::On => image,
            Power::Off => format!("{image}{OFF}\n"),
        }
    }
}

fn path() -> Result<PathBuf> {
    Ok(data_directory()?.join("state"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_shown_last_survives_saving() {
        for image in [None, Some("/photos/a = b.jpg".into())] {
            for power in [Power::On, Power::Off] {
                let state = State {
                    image: image.clone(),
                    power,
                };
                assert_eq!(State::parse(&state.to_text()), state);
            }
        }
        assert_eq!(State::parse(""), State::default());
    }

    #[test]
    fn a_state_of_an_older_version_is_on() {
        let state = State::parse("image=/photos/power=off\n");
        assert_eq!(state.power, Power::On);
    }
}
