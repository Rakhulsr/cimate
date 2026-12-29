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
    pub fn text(self) -> &'static str {
        match self {
            Self::Default => "",
            Self::Airy => include_str!("builtin/airy.toml"),
            Self::Chunky => include_str!("builtin/chunky.toml"),
            Self::Mono => include_str!("builtin/mono.toml"),
        }
    }
}
