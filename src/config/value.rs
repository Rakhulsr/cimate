use std::{
    fmt::{self, Display},
    str::FromStr,
    time::Duration,
};

use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize, Hash, PartialEq, Eq)]
#[serde(try_from = "i64")]
pub struct Brightness(pub(super) u8);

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
pub struct FrameRate(pub(super) u32);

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
}
