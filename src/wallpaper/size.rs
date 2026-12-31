use std::{
    fmt::{self, Display},
    num::NonZeroU16,
    str::FromStr,
};

use serde::Deserialize;

use crate::{
    ascii::Pitch,
    theme::{Fit, Theme},
};

const SMALLEST: (u32, u32) = (640, 360);
const LARGEST: (u32, u32) = (7680, 4320);
const LARGEST_MOVING: (u32, u32) = (1280, 720);

#[derive(Clone, Copy, Debug, Deserialize, Hash, PartialEq, Eq)]
#[serde(try_from = "String")]
pub struct Size {
    pub(super) width: u32,
    pub(super) height: u32,
}

impl Size {
    pub(crate) const COMMON: [Self; 3] = [
        Self {
            width: 1920,
            height: 1080,
        },
        Self {
            width: 2560,
            height: 1440,
        },
        Self {
            width: 3840,
            height: 2160,
        },
    ];

    pub fn while_moving(self) -> Self {
        let (width, height) = (u64::from(self.width), u64::from(self.height));
        let (most_wide, most_tall) = (u64::from(LARGEST_MOVING.0), u64::from(LARGEST_MOVING.1));
        let (over, under) = [(1, 1), (most_wide, width), (most_tall, height)]
            .into_iter()
            .min_by(|a, b| (a.0 * b.1).cmp(&(b.0 * a.1)))
            .unwrap_or((1, 1));
        Self {
            width: (width * over / under) as u32,
            height: (height * over / under) as u32,
        }
    }

    pub(super) fn cells(self, image: (u32, u32), theme: &Theme) -> (NonZeroU16, NonZeroU16) {
        let pitch = Pitch::of(theme);
        let padding = theme.layout.padding.get().saturating_mul(2);
        let most = |pixels: u32, pitch: u32| {
            let cells = (pixels / pitch).saturating_sub(padding);
            u16::try_from(cells).unwrap_or(u16::MAX).max(1)
        };
        let columns = most(self.width, pitch.width);
        let rows = most(self.height, pitch.height);
        let (columns, rows) = match theme.layout.fit {
            Fit::Cover => (columns, rows),
            Fit::Contain => {
                let wide = f64::from(image.0.max(1)) / f64::from(pitch.width);
                let tall = f64::from(image.1.max(1)) / f64::from(pitch.height);
                let scale = (f64::from(columns) / wide).min(f64::from(rows) / tall);
                (
                    ((wide * scale).round() as u16).clamp(1, columns),
                    ((tall * scale).round() as u16).clamp(1, rows),
                )
            }
        };
        (
            NonZeroU16::new(columns).unwrap_or(NonZeroU16::MIN),
            NonZeroU16::new(rows).unwrap_or(NonZeroU16::MIN),
        )
    }
}

impl Default for Size {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
        }
    }
}

impl Display for Size {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}x{}", self.width, self.height)
    }
}

impl FromStr for Size {
    type Err = &'static str;

    fn from_str(text: &str) -> std::result::Result<Self, Self::Err> {
        let side = |text: &str, least: u32, most: u32| {
            text.parse()
                .ok()
                .filter(|pixels| (least..=most).contains(pixels))
        };
        text.split_once('x')
            .and_then(|(width, height)| {
                Some(Self {
                    width: side(width, SMALLEST.0, LARGEST.0)?,
                    height: side(height, SMALLEST.1, LARGEST.1)?,
                })
            })
            .ok_or("size is WIDTHxHEIGHT, from 640x360 to 7680x4320")
    }
}

impl TryFrom<String> for Size {
    type Error = &'static str;

    fn try_from(text: String) -> std::result::Result<Self, Self::Error> {
        text.parse()
    }
}
