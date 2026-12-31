use std::{fs, path::Path};

use toml_edit::{DocumentMut, Item, TableLike, TomlError, Value};

use super::{
    Brightness, FrameRate, Settings,
    source::{self, Directories, TEMPLATE},
};
use crate::{Error, Result, file, theme::builtin::BuiltIn, wallpaper::Size};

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

    pub(super) fn apply(self, document: &mut DocumentMut) {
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

pub(super) fn open(path: &Path, text: &str) -> Result<DocumentMut> {
    text.parse()
        .map_err(|error: TomlError| Error::invalid_config(path, error))
}

pub(super) fn write(path: &Path, document: &DocumentMut) -> Result<()> {
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| file::write(path, document.to_string()))
        .map_err(|source| Error::access(path, source))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(change: Change, text: &str) -> String {
        let mut document = open(Path::new("config.toml"), text).unwrap();
        change.apply(&mut document);
        document.to_string()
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
