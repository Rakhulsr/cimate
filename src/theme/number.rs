use std::time::Duration;

use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize, Hash, PartialEq, Eq)]
#[serde(try_from = "i64")]
pub struct PixelSize(u32);

impl PixelSize {
    pub fn get(self) -> u32 {
        self.0
    }
}

impl Default for PixelSize {
    fn default() -> Self {
        Self(1)
    }
}

impl TryFrom<i64> for PixelSize {
    type Error = &'static str;

    fn try_from(value: i64) -> Result<Self, Self::Error> {
        u32::try_from(value)
            .ok()
            .filter(|size| *size >= 1)
            .map(Self)
            .ok_or("pixel_size is a whole number from 1 to 4294967295")
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Hash, PartialEq, Eq)]
#[serde(try_from = "i64")]
pub struct Spacing(u32);

impl Spacing {
    pub fn get(self) -> u32 {
        self.0
    }
}

impl TryFrom<i64> for Spacing {
    type Error = &'static str;

    fn try_from(value: i64) -> Result<Self, Self::Error> {
        u32::try_from(value)
            .map(Self)
            .map_err(|_| "spacing is a whole number from 0 to 4294967295")
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Hash, PartialEq, Eq)]
#[serde(try_from = "i64")]
pub struct Padding(u32);

impl Padding {
    pub fn get(self) -> u32 {
        self.0
    }
}

impl TryFrom<i64> for Padding {
    type Error = &'static str;

    fn try_from(value: i64) -> Result<Self, Self::Error> {
        u32::try_from(value)
            .map(Self)
            .map_err(|_| "padding is a whole number from 0 to 4294967295")
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Hash, PartialEq, Eq)]
#[serde(try_from = "i64")]
pub struct DarkCutoff(u8);

impl DarkCutoff {
    pub fn share(self) -> f32 {
        f32::from(self.0) / 100.0
    }
}

impl TryFrom<i64> for DarkCutoff {
    type Error = &'static str;

    fn try_from(value: i64) -> Result<Self, Self::Error> {
        u8::try_from(value)
            .ok()
            .filter(|percent| *percent <= 100)
            .map(Self)
            .ok_or("dark_cutoff is a whole number from 0 to 100")
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Hash, PartialEq, Eq)]
#[serde(try_from = "f64")]
pub struct Speed {
    bits: u64,
}

impl Speed {
    pub fn factor(self) -> f64 {
        f64::from_bits(self.bits)
    }

    pub fn shorten(self, delay: Duration) -> Duration {
        if self == Self::default() {
            delay
        } else {
            delay.div_f64(self.factor())
        }
    }
}

impl Default for Speed {
    fn default() -> Self {
        Self {
            bits: 1.0_f64.to_bits(),
        }
    }
}

impl TryFrom<f64> for Speed {
    type Error = &'static str;

    fn try_from(value: f64) -> Result<Self, Self::Error> {
        if (0.1..=10.0).contains(&value) {
            Ok(Self {
                bits: value.to_bits(),
            })
        } else {
            Err("speed is a number from 0.1 to 10.0")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_shortens_delays() {
        let delay = Duration::from_millis(100);
        assert_eq!(Speed::default().shorten(delay), delay);
        let double = Speed::try_from(2.0).unwrap();
        assert_eq!(double.shorten(delay), Duration::from_millis(50));
    }
}
