use std::{
    fmt::{self, Display},
    path::{Path, PathBuf},
};

use toml_edit::DocumentMut;

use super::{
    Brightness, Change, Config, FrameRate, Settings, old_settings, open,
    source::{self, Directories, TEMPLATE},
    write,
};
use crate::{Result, theme::builtin::BuiltIn, wallpaper::Size};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Answers {
    pub theme: BuiltIn,
    pub size: Size,
    pub frame_rate: FrameRate,
    pub brightness: Brightness,
}

pub struct Questions {
    pub theme: Question<BuiltIn>,
    pub size: Question<Size>,
    pub frame_rate: Question<FrameRate>,
    pub brightness: Question<Brightness>,
}

pub struct Question<T> {
    pub choices: Vec<Choice<T>>,
    pub selected: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Choice<T> {
    Value { value: T, label: String },
    Own,
}

impl<T> Display for Choice<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Value { label, .. } => label,
            Self::Own => "type your own",
        })
    }
}

impl<T: Copy + Display + PartialEq> Question<T> {
    // The first of the listed values is the default.
    fn new(listed: &[T], label: impl Fn(T) -> String, current: T) -> Self {
        let mut choices: Vec<Choice<T>> = listed
            .iter()
            .enumerate()
            .map(|(index, &value)| {
                let recommended = if index == 0 { " (recommended)" } else { "" };
                Choice::Value {
                    value,
                    label: format!("{}{recommended}", label(value)),
                }
            })
            .collect();
        let selected = match listed.iter().position(|&value| value == current) {
            Some(index) => index,
            None => {
                choices.push(Choice::Value {
                    value: current,
                    label: format!("{current} (current)"),
                });
                listed.len()
            }
        };
        Self { choices, selected }
    }

    fn or_own(mut self) -> Self {
        self.choices.push(Choice::Own);
        self
    }
}

impl Questions {
    pub(crate) fn load(directories: &Directories) -> Result<Self> {
        // Damaged 0.2.0 settings are reported before anything is asked.
        let old = old_settings(directories)?;
        let (path, text) = match (directories.config()?, old) {
            (Some(found), _) => found,
            (None, Some((document, _))) => (directories.user_config(), document.to_string()),
            (None, None) => (directories.user_config(), TEMPLATE.to_owned()),
        };
        Ok(Self::new(Answers::read(&path, &text)?))
    }

    fn new(current: Answers) -> Self {
        Self {
            theme: Question::new(
                &BuiltIn::ALL,
                |theme| format!("{theme} - {}", theme.description()),
                current.theme,
            ),
            size: Question::new(&Size::COMMON, |size| size.to_string(), current.size).or_own(),
            frame_rate: Question::new(
                &[10, 5, 15, 30].map(FrameRate),
                |rate| rate.to_string(),
                current.frame_rate,
            ),
            brightness: Question::new(
                &[15, 30, 50].map(Brightness),
                |brightness| brightness.to_string(),
                current.brightness,
            )
            .or_own(),
        }
    }
}

impl Answers {
    fn read(path: &Path, text: &str) -> Result<Self> {
        let config = Config::read(path, text)?;
        Ok(Self {
            theme: source::parse::<Settings>(path, text)?.theme,
            size: config.size,
            frame_rate: config.frame_rate,
            brightness: config.theme.brightness(),
        })
    }

    fn applied(self, path: &Path, text: &str) -> Result<Option<DocumentMut>> {
        let current = Self::read(path, text)?;
        let changes: Vec<Change> = [
            (self.theme != current.theme).then_some(Change::Theme(self.theme)),
            (self.size != current.size).then_some(Change::Size(self.size)),
            (self.frame_rate != current.frame_rate).then_some(Change::FrameRate(self.frame_rate)),
            (self.brightness != current.brightness).then_some(Change::Brightness(self.brightness)),
        ]
        .into_iter()
        .flatten()
        .collect();
        if changes.is_empty() {
            return Ok(None);
        }
        let mut document = open(path, text)?;
        for change in changes {
            change.apply(&mut document);
        }
        Ok(Some(document))
    }

    pub(crate) fn save(answers: Option<Self>, directories: &Directories) -> Result<PathBuf> {
        let found = directories.config()?;
        let exists = found.is_some();
        let (path, text) =
            found.unwrap_or_else(|| (directories.user_config(), TEMPLATE.to_owned()));
        let answers = match answers {
            Some(answers) => answers,
            None => Self::read(&path, &text)?,
        };
        match answers.applied(&path, &text)? {
            Some(document) => write(&path, &document)?,
            None if !exists => write(&path, &open(&path, &text)?)?,
            None => {}
        }
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown<T>(question: &Question<T>) -> Vec<String> {
        question.choices.iter().map(Choice::to_string).collect()
    }

    fn selected<T: Copy>(question: &Question<T>) -> Option<T> {
        match question.choices[question.selected] {
            Choice::Value { value, .. } => Some(value),
            Choice::Own => None,
        }
    }

    fn other() -> Answers {
        Answers {
            theme: BuiltIn::Mono,
            size: "2560x1440".parse().unwrap(),
            frame_rate: "30".parse().unwrap(),
            brightness: "50".parse().unwrap(),
        }
    }

    #[test]
    fn the_default_comes_first_is_recommended_and_preselected() {
        let questions = Questions::new(Answers::default());
        let all = [
            shown(&questions.theme),
            shown(&questions.size),
            shown(&questions.frame_rate),
            shown(&questions.brightness),
        ];
        for labels in all {
            assert!(labels[0].ends_with(" (recommended)"), "{labels:?}");
            let recommended = labels.iter().filter(|label| label.contains("recommended"));
            assert_eq!(recommended.count(), 1, "{labels:?}");
        }
        assert_eq!(questions.theme.selected, 0);
        assert_eq!(questions.size.selected, 0);
        assert_eq!(questions.frame_rate.selected, 0);
        assert_eq!(questions.brightness.selected, 0);
        assert_eq!(selected(&questions.size), Some(Size::default()));
        assert_eq!(selected(&questions.frame_rate), Some(FrameRate::default()));
        assert_eq!(selected(&questions.brightness), Some(Brightness::default()));
    }

    #[test]
    fn the_current_value_is_preselected() {
        let current = other();
        let questions = Questions::new(current);
        assert_eq!(selected(&questions.theme), Some(current.theme));
        assert_eq!(selected(&questions.size), Some(current.size));
        assert_eq!(selected(&questions.frame_rate), Some(current.frame_rate));
        assert_eq!(selected(&questions.brightness), Some(current.brightness));
        assert!(shown(&questions.theme)[0].contains("(recommended)"));
    }

    #[test]
    fn an_unlisted_current_value_is_one_more_choice() {
        let current = Answers {
            size: "800x600".parse().unwrap(),
            frame_rate: "24".parse().unwrap(),
            ..Answers::default()
        };
        let questions = Questions::new(current);
        assert_eq!(
            shown(&questions.size),
            [
                "1920x1080 (recommended)",
                "2560x1440",
                "3840x2160",
                "800x600 (current)",
                "type your own",
            ]
        );
        assert_eq!(selected(&questions.size), Some(current.size));
        assert_eq!(
            shown(&questions.frame_rate),
            ["10 (recommended)", "5", "15", "30", "24 (current)"]
        );
        assert_eq!(selected(&questions.frame_rate), Some(current.frame_rate));
    }

    #[test]
    fn the_template_answers_with_the_defaults() {
        let read = Answers::read(Path::new("config.toml"), TEMPLATE).unwrap();
        assert_eq!(read, Answers::default());
    }

    #[test]
    fn only_the_differing_answers_change_the_file() {
        let path = Path::new("config.toml");
        let text = "# mine\ntheme = \"airy\"\n[color]\nbrightness = 20 # dim\ncontrast = 1.5\n";
        let current = Answers::read(path, text).unwrap();
        assert!(current.applied(path, text).unwrap().is_none());

        let brighter = Answers {
            brightness: "40".parse().unwrap(),
            ..current
        };
        let changed = brighter.applied(path, text).unwrap().unwrap();
        assert_eq!(changed.to_string(), text.replace("20", "40"));

        let changed = other().applied(path, text).unwrap().unwrap().to_string();
        assert_eq!(Answers::read(path, &changed).unwrap(), other());
        for kept in ["# mine\n", "# dim", "contrast = 1.5"] {
            assert!(changed.contains(kept), "{changed}");
        }
    }
}
