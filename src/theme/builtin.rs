use std::fmt::{self, Display};

use serde::Deserialize;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum BuiltIn {
    #[default]
    Default,
    Airy,
    Chunky,
    Mono,
}

impl BuiltIn {
    pub const ALL: [Self; 4] = [Self::Default, Self::Airy, Self::Chunky, Self::Mono];

    pub fn description(self) -> &'static str {
        match self {
            Self::Default => "small characters in the colors of the image",
            Self::Airy => "room between the characters",
            Self::Chunky => "large characters",
            Self::Mono => "one color, green",
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Self::Default => "",
            Self::Airy => include_str!("builtin/airy.toml"),
            Self::Chunky => include_str!("builtin/chunky.toml"),
            Self::Mono => include_str!("builtin/mono.toml"),
        }
    }
}

impl Display for BuiltIn {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Default => "default",
            Self::Airy => "airy",
            Self::Chunky => "chunky",
            Self::Mono => "mono",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_is_read_back_from_its_name() {
        for theme in BuiltIn::ALL {
            let text = format!("theme = \"{theme}\"");
            let settings: std::collections::HashMap<String, BuiltIn> =
                toml_edit::de::from_str(&text).unwrap();
            assert_eq!(settings["theme"], theme);
        }
    }
}
