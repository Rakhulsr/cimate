use std::{
    env,
    fmt::{self, Display},
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    str::FromStr,
    time::Duration,
};

use crate::{Error, Result, wallpaper::Size};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Brightness(u8);

impl Brightness {
    pub fn percent(self) -> u8 {
        self.0
    }
}

impl Default for Brightness {
    fn default() -> Self {
        Self(15)
    }
}

impl FromStr for Brightness {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        text.parse()
            .ok()
            .filter(|percent| *percent <= 100)
            .map(Self)
            .ok_or("brightness is a whole number from 0 to 100")
    }
}

impl Display for Brightness {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct FrameRate(u32);

impl FrameRate {
    pub fn interval(self) -> Duration {
        Duration::from_secs(1) / self.0
    }
}

impl Default for FrameRate {
    fn default() -> Self {
        Self(10)
    }
}

impl FromStr for FrameRate {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        text.parse()
            .ok()
            .filter(|rate| (1..=30).contains(rate))
            .map(Self)
            .ok_or("fps is a whole number from 1 to 30")
    }
}

impl Display for FrameRate {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Config {
    pub brightness: Brightness,
    pub size: Size,
    pub frame_rate: FrameRate,
    pub image: Option<PathBuf>,
}

impl Config {
    pub fn default_path() -> Result<PathBuf> {
        Ok(base_directory("XDG_CONFIG_HOME", ".config")?.join("cimate/config"))
    }

    pub fn load(path: &Path) -> Result<Self> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(source) => return Err(Error::access(path, source)),
        };
        let mut config = Self::default();
        for line in text.lines() {
            let invalid = || Error::InvalidSetting {
                path: path.to_owned(),
                line: line.to_owned(),
            };
            match line.split_once('=').ok_or_else(invalid)? {
                ("brightness", value) => {
                    config.brightness = value.parse().map_err(|_| invalid())?;
                }
                ("size", value) => config.size = value.parse().map_err(|_| invalid())?,
                ("fps", value) => config.frame_rate = value.parse().map_err(|_| invalid())?,
                ("image", value) => config.image = Some(value.into()),
                _ => return Err(invalid()),
            }
        }
        Ok(config)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let mut text = format!(
            "brightness={}\nsize={}\nfps={}\n",
            self.brightness, self.size, self.frame_rate
        );
        let image = self.image.as_deref().and_then(Path::to_str);
        if let Some(image) = image.filter(|image| !image.contains(['\n', '\r'])) {
            text.push_str(&format!("image={image}\n"));
        }
        path.parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::write(path, text))
            .map_err(|source| Error::access(path, source))
    }
}

pub(crate) fn base_directory(variable: &str, under_home: &str) -> Result<PathBuf> {
    let absolute = |name| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    absolute(variable)
        .or_else(|| absolute("HOME").map(|home| home.join(under_home)))
        .ok_or(Error::NoHomeDirectory)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_accepted_only_inside_their_ranges() {
        for text in ["0", "15", "100"] {
            assert_eq!(text.parse::<Brightness>().unwrap().to_string(), text);
        }
        for text in ["101", "-1", "", "1.5"] {
            assert!(text.parse::<Brightness>().is_err(), "{text:?}");
        }
        for text in ["1", "10", "30"] {
            assert_eq!(text.parse::<FrameRate>().unwrap().to_string(), text);
        }
        for text in ["0", "31", "-1", "", "7.5"] {
            assert!(text.parse::<FrameRate>().is_err(), "{text:?}");
        }
    }

    #[test]
    fn settings_survive_saving() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("nested/config");
        assert_eq!(Config::load(&path).unwrap(), Config::default());
        let config = Config {
            brightness: "40".parse().unwrap(),
            size: "800x600".parse().unwrap(),
            frame_rate: "24".parse().unwrap(),
            image: Some("/photos/a = b.jpg".into()),
        };
        config.save(&path).unwrap();
        assert_eq!(Config::load(&path).unwrap(), config);
    }
    #[test]
    fn settings_from_before_a_setting_existed_still_load() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config");
        fs::write(&path, "brightness=40\nsize=800x600\n").unwrap();
        let config = Config::load(&path).unwrap();
        assert_eq!(config.brightness.percent(), 40);
        assert_eq!(config.frame_rate, FrameRate::default());
    }
}
