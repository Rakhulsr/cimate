pub mod setup;
pub mod source;
pub mod watch;

use std::{
    env,
    fmt::{self, Display},
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    str::FromStr,
    time::Duration,
};

use serde::Deserialize;
use toml_edit::{DocumentMut, Item, TableLike, TomlError, Value};

use crate::{
    Error, Result, file,
    state::State,
    theme::{Animation, Ascii, Coloring, Layout, Theme, builtin::BuiltIn},
    wallpaper::Size,
};
use source::{Directories, TEMPLATE};

#[derive(Clone, Copy, Debug, Deserialize, Hash, PartialEq, Eq)]
#[serde(try_from = "i64")]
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

impl TryFrom<i64> for Brightness {
    type Error = &'static str;

    fn try_from(value: i64) -> Result<Self, Self::Error> {
        value.to_string().parse()
    }
}

impl Display for Brightness {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Hash, PartialEq, Eq)]
#[serde(try_from = "i64")]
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

impl TryFrom<i64> for FrameRate {
    type Error = &'static str;

    fn try_from(value: i64) -> Result<Self, Self::Error> {
        value.to_string().parse()
    }
}

impl Display for FrameRate {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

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

#[derive(Clone, Copy, Debug)]
pub enum Change {
    Theme(BuiltIn),
    Brightness(Brightness),
    Size(Size),
    FrameRate(FrameRate),
}

impl Change {
    pub fn save(self, directories: &Directories) -> Result<()> {
        let (path, text) = match directories.config()? {
            Some(found) => found,
            None => (directories.user_config(), TEMPLATE.to_owned()),
        };
        source::parse::<Settings>(&path, &text)?;
        let mut document = open(&path, &text)?;
        self.apply(&mut document);
        write(&path, &document)
    }

    fn apply(self, document: &mut DocumentMut) {
        let (section, key, value) = match self {
            Self::Theme(theme) => (None, "theme", Value::from(theme.to_string())),
            Self::Brightness(brightness) => (
                Some("color"),
                "brightness",
                Value::from(i64::from(brightness.percent())),
            ),
            Self::Size(size) => (Some("wallpaper"), "size", Value::from(size.to_string())),
            Self::FrameRate(rate) => (Some("wallpaper"), "fps", Value::from(i64::from(rate.0))),
        };
        let table: &mut dyn TableLike = match section {
            Some(name) => {
                let section = document.entry(name).or_insert_with(toml_edit::table);
                let Some(section) = section.as_table_like_mut() else {
                    return;
                };
                section
            }
            None => document.as_table_mut(),
        };
        match table.get_mut(key).and_then(Item::as_value_mut) {
            Some(old) => {
                let decor = old.decor().clone();
                *old = value;
                *old.decor_mut() = decor;
            }
            None => {
                table.insert(key, Item::Value(value));
            }
        }
    }
}

fn open(path: &Path, text: &str) -> Result<DocumentMut> {
    text.parse()
        .map_err(|error: TomlError| Error::invalid_config(path, error))
}

fn write(path: &Path, document: &DocumentMut) -> Result<()> {
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| file::write(path, document.to_string()))
        .map_err(|source| Error::access(path, source))
}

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

fn old_settings(directories: &Directories) -> Result<Option<(DocumentMut, State)>> {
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

    fn after(change: Change, text: &str) -> String {
        let mut document = open(Path::new("config.toml"), text).unwrap();
        change.apply(&mut document);
        document.to_string()
    }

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

    #[test]
    fn a_change_keeps_everything_else() {
        let text =
            "# mine\n[color]\nbrightness = 20 # dim\ncontrast = 1.5\n\n[wallpaper]\nfps = 5\n";
        assert_eq!(
            after(Change::Brightness("40".parse().unwrap()), text),
            text.replace("20", "40")
        );
        assert_eq!(
            after(Change::FrameRate("24".parse().unwrap()), text),
            text.replace("fps = 5", "fps = 24")
        );
        let themed = "theme = \"airy\" # look\n[ascii]\nspacing = 2\n";
        assert_eq!(
            after(Change::Theme(BuiltIn::Mono), themed),
            themed.replace("airy", "mono")
        );
    }

    #[test]
    fn a_missing_theme_is_added_outside_every_table() {
        let text = "# mine\n[color]\nbrightness = 20\n";
        let changed = after(Change::Theme(BuiltIn::Chunky), text);
        assert_eq!(changed, format!("theme = \"chunky\"\n{text}"));
        let settings: Settings = source::parse(Path::new("config.toml"), &changed).unwrap();
        assert_eq!(settings.theme, BuiltIn::Chunky);
    }

    #[test]
    fn a_change_adds_what_is_missing() {
        for text in [
            "",
            "# mine\n[ascii]\nspacing = 2\n",
            "[wallpaper]\nfps = 5\n",
        ] {
            let changed = after(Change::Size("800x600".parse().unwrap()), text);
            assert!(changed.starts_with(text), "{changed}");
            let settings: Settings = source::parse(Path::new("config.toml"), &changed).unwrap();
            assert_eq!(settings.wallpaper.size.to_string(), "800x600");
        }
    }
}
