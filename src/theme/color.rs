use serde::Deserialize;

use crate::ascii::Rgb;

#[derive(Clone, Copy, Debug, Deserialize, Hash, PartialEq, Eq)]
#[serde(try_from = "String")]
pub struct Tint(Rgb);

impl Tint {
    pub fn color(self) -> Rgb {
        self.0
    }
}

impl Default for Tint {
    fn default() -> Self {
        Self([255; 3])
    }
}

impl TryFrom<String> for Tint {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        parse_color(&text)
            .map(Self)
            .ok_or("tint is a color like \"#33FF99\"")
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Hash, PartialEq, Eq)]
#[serde(try_from = "String")]
pub enum Background {
    Terminal,
    Solid(Rgb),
}

impl Default for Background {
    fn default() -> Self {
        Self::Solid([0; 3])
    }
}

impl TryFrom<String> for Background {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        if text == "terminal" {
            return Ok(Self::Terminal);
        }
        parse_color(&text)
            .map(Self::Solid)
            .ok_or("background is \"terminal\" or a color like \"#101020\"")
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Hash, PartialEq, Eq)]
#[serde(try_from = "f64")]
pub struct Contrast {
    bits: u64,
}

impl Contrast {
    pub fn apply(self, color: Rgb) -> Rgb {
        if self == Self::default() {
            return color;
        }
        let factor = f64::from_bits(self.bits);
        color.map(|channel| {
            let value = (f64::from(channel) / 255.0 - 0.5) * factor + 0.5;
            (value.clamp(0.0, 1.0) * 255.0).round() as u8
        })
    }
}

impl Default for Contrast {
    fn default() -> Self {
        Self {
            bits: 1.0_f64.to_bits(),
        }
    }
}

impl TryFrom<f64> for Contrast {
    type Error = &'static str;

    fn try_from(value: f64) -> Result<Self, Self::Error> {
        if value.is_finite() && value > 0.0 {
            Ok(Self {
                bits: value.to_bits(),
            })
        } else {
            Err("contrast is a number above 0.0")
        }
    }
}

fn parse_color(text: &str) -> Option<Rgb> {
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let [_, red, green, blue] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some([red, green, blue])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_moves_colors_away_from_the_middle() {
        let color = [0, 100, 200];
        assert_eq!(Contrast::default().apply(color), color);
        let strong = Contrast::try_from(2.0).unwrap().apply(color);
        assert!(strong[1] < 100 && strong[2] > 200);
        let weak = Contrast::try_from(0.5).unwrap().apply(color);
        assert!(weak[0] > 0 && weak[2] < 200);
        let extreme = Contrast::try_from(f64::MAX).unwrap().apply(color);
        assert_eq!(extreme, [0, 0, 255]);
    }
}
