mod change;
mod migration;
pub mod setup;
pub mod source;
mod value;
pub mod watch;

use std::{
    env,
    path::{Path, PathBuf},
};

use serde::Deserialize;
use toml_edit::{DocumentMut, Item};

use crate::{
    Error, Result,
    theme::{Animation, Ascii, Coloring, Layout, Theme, builtin::BuiltIn},
    wallpaper::Size,
};
pub use change::Change;
use change::open;
pub use migration::migrate;
use source::Directories;
pub use value::{Brightness, FrameRate};

#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Config {
    pub size: Size,
    pub frame_rate: FrameRate,
    pub theme: Theme,
}

impl Config {
    pub fn load(directories: &Directories) -> Result<Self> {
        match directories.config()? {
            Some((path, text)) => Self::read(&path, &text),
            None => Ok(Self::default()),
        }
    }

    fn read(path: &Path, text: &str) -> Result<Self> {
        let settings: Settings = source::parse(path, text)?;
        let mut document = open(path, settings.theme.text())?;
        overlay(&mut document, &open(path, text)?);
        toml_edit::de::from_document::<Settings>(document)
            .map(Self::from)
            .map_err(|error| Error::invalid_config(path, error))
    }

    pub fn while_moving(&self) -> Self {
        Self {
            size: self.size.while_moving(),
            ..self.clone()
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Settings {
    theme: BuiltIn,
    wallpaper: Wallpaper,
    ascii: Ascii,
    color: Coloring,
    layout: Layout,
    animation: Animation,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Wallpaper {
    size: Size,
    fps: FrameRate,
}

impl From<Settings> for Config {
    fn from(settings: Settings) -> Self {
        Self {
            size: settings.wallpaper.size,
            frame_rate: settings.wallpaper.fps,
            theme: Theme {
                ascii: settings.ascii,
                color: settings.color,
                layout: settings.layout,
                animation: settings.animation,
            },
        }
    }
}

fn overlay(theme: &mut DocumentMut, own: &DocumentMut) {
    for (name, item) in own.iter() {
        let section = theme.get_mut(name).and_then(Item::as_table_like_mut);
        if let (Some(section), Some(values)) = (section, item.as_table_like()) {
            for (key, value) in values.iter() {
                section.insert(key, value.clone());
            }
        } else {
            theme.insert(name, item.clone());
        }
    }
}

pub(crate) const BASE_DIRECTORIES: [&str; 3] =
    ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"];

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
    use super::{source::TEMPLATE, *};

    fn read(text: &str) -> Config {
        Config::read(Path::new("config.toml"), text).unwrap()
    }

    #[test]
    fn the_template_is_the_default_and_shows_every_default_value() {
        let mut defaults = Config::default();
        defaults.theme.color.brightness = Some(Brightness::default());
        assert_eq!(read(TEMPLATE), defaults);

        let shown: String = TEMPLATE
            .lines()
            .filter(|line| !line.contains("custom_chars"))
            .map(|line| match line.strip_prefix("# ") {
                Some(value) if value.contains(" = ") => format!("{value}\n"),
                _ => format!("{line}\n"),
            })
            .collect();
        assert_eq!(shown.matches(" = ").count(), 16);
        assert_eq!(read(&shown), defaults);
    }

    #[test]
    fn own_values_replace_those_of_the_theme() {
        let airy = read("theme = \"airy\"").theme;
        assert_eq!(airy.ascii.spacing.get(), 3);
        for own in [
            "[ascii]\nspacing = 5",
            "ascii = { spacing = 5 }",
            "ascii.spacing = 5",
        ] {
            let mut theme = read(&format!("theme = \"airy\"\n{own}")).theme;
            assert_eq!(theme.ascii.spacing.get(), 5, "{own}");
            theme.ascii.spacing = airy.ascii.spacing;
            assert_eq!(theme, airy, "{own}");
        }
        let text = "theme = \"mono\"\n[layout]\npadding = 2\n[wallpaper]\nfps = 5\n";
        let config = read(text);
        assert_eq!(config.theme.layout.padding.get(), 2);
        assert_eq!(config.frame_rate.to_string(), "5");
        assert_eq!(config.theme.color, read("theme = \"mono\"").theme.color);
    }

    #[test]
    fn every_theme_differs_and_leaves_the_brightness_to_the_user() {
        let themes = ["default", "airy", "chunky", "mono"]
            .map(|name| read(&format!("theme = \"{name}\"")).theme);
        assert_eq!(themes[0], Theme::default());
        for (index, theme) in themes.iter().enumerate() {
            assert_eq!(theme.color.brightness, None);
            assert!(!themes[..index].contains(theme));
        }
    }

    #[test]
    fn an_unknown_theme_is_an_error_with_the_known_ones() {
        let error = Config::read(Path::new("config.toml"), "theme = \"nope\"").unwrap_err();
        let message = error.to_string();
        for word in ["config.toml", "nope", "default", "airy", "chunky", "mono"] {
            assert!(message.contains(word), "{message}");
        }
    }
}
