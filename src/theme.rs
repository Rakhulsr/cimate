pub mod builtin;

use std::time::Duration;

use serde::Deserialize;

use crate::{ascii::Rgb, config::Brightness};

#[derive(Clone, Debug, Default, Deserialize, Hash, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Theme {
    pub ascii: Ascii,
    pub color: Coloring,
    pub layout: Layout,
    pub animation: Animation,
}

impl Theme {
    pub fn brightness(&self) -> Brightness {
        self.color.brightness.unwrap_or_default()
    }
}

#[derive(Clone, Debug, Default, Deserialize, Hash, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Ascii {
    pub charset: Charset,
    pub custom_chars: Option<Characters>,
    pub pixel_size: PixelSize,
    pub spacing: Spacing,
    pub invert: bool,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Hash, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Charset {
    Minimal,
    #[default]
    Standard,
    Detailed,
    Blocks,
}

#[derive(Clone, Debug, Default, Deserialize, Hash, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Coloring {
    pub mode: ColorMode,
    pub tint: Tint,
    pub background: Background,
    pub brightness: Option<Brightness>,
    pub contrast: Contrast,
    pub dark_cutoff: DarkCutoff,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Hash, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ColorMode {
    #[default]
    Original,
    Grayscale,
    Mono,
}

#[derive(Clone, Debug, Default, Deserialize, Hash, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Layout {
    pub fit: Fit,
    pub padding: Padding,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Hash, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    #[default]
    Cover,
    Contain,
}

#[derive(Clone, Debug, Default, Deserialize, Hash, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Animation {
    pub speed: Speed,
}

#[derive(Clone, Debug, Deserialize, Hash, PartialEq, Eq)]
#[serde(try_from = "String")]
pub struct Characters(String);

impl Characters {
    pub fn iter(&self) -> impl Iterator<Item = char> {
        self.0.chars()
    }
}

impl TryFrom<String> for Characters {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        if !text.is_empty() && text.chars().all(|character| matches!(character, ' '..='~')) {
            Ok(Self(text))
        } else {
            Err("custom_chars needs one or more printable ASCII characters")
        }
    }
}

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

    fn parse(text: &str) -> Result<Theme, String> {
        toml_edit::de::from_str(text).map_err(|error| error.to_string())
    }

    #[test]
    fn everything_may_be_left_out() {
        assert_eq!(parse("").unwrap(), Theme::default());
        let theme = parse("[ascii]\nspacing = 2\n[layout]\n").unwrap();
        assert_eq!(theme.ascii.spacing.get(), 2);
        assert_eq!(theme.ascii.pixel_size, PixelSize::default());
        assert_eq!(theme.color, Coloring::default());
    }

    #[test]
    fn every_field_is_read() {
        let theme = parse(
            "[ascii]\ncharset = \"blocks\"\ncustom_chars = \" .@\"\npixel_size = 3\n\
             spacing = 4\ninvert = true\n\
             [color]\nmode = \"mono\"\ntint = \"#0a0B0c\"\nbackground = \"terminal\"\n\
             brightness = 60\ncontrast = 2\ndark_cutoff = 7\n\
             [layout]\nfit = \"contain\"\npadding = 5\n[animation]\nspeed = 0.5\n",
        )
        .unwrap();
        assert_eq!(theme.ascii.charset, Charset::Blocks);
        let characters: String = theme.ascii.custom_chars.unwrap().iter().collect();
        assert_eq!(characters, " .@");
        assert_eq!(theme.ascii.pixel_size.get(), 3);
        assert_eq!(theme.ascii.spacing.get(), 4);
        assert!(theme.ascii.invert);
        assert_eq!(theme.color.mode, ColorMode::Mono);
        assert_eq!(theme.color.tint.color(), [10, 11, 12]);
        assert_eq!(theme.color.background, Background::Terminal);
        assert_eq!(theme.color.brightness.unwrap().percent(), 60);
        assert_eq!(theme.color.contrast, Contrast::try_from(2.0).unwrap());
        assert_eq!(theme.color.dark_cutoff, DarkCutoff(7));
        assert_eq!(theme.layout.fit, Fit::Contain);
        assert_eq!(theme.layout.padding.get(), 5);
        assert_eq!(theme.animation.speed.factor(), 0.5);
    }

    #[test]
    fn limits_are_accepted() {
        for text in [
            "[ascii]\npixel_size = 4294967295\nspacing = 4294967295",
            "[color]\ndark_cutoff = 0",
            "[color]\ndark_cutoff = 100\ncontrast = 0.001",
            "[layout]\npadding = 4294967295",
            "[animation]\nspeed = 0.1",
            "[animation]\nspeed = 10",
        ] {
            assert!(parse(text).is_ok(), "{text}");
        }
    }

    #[test]
    fn mistakes_name_the_field_and_what_is_allowed() {
        for (text, field, hint) in [
            ("[ascii]\npixelsize = 2", "pixelsize", "pixel_size"),
            ("[asci]\nspacing = 2", "asci", "ascii"),
            ("[wallpaper]\nfps = 2", "wallpaper", "ascii"),
            ("[ascii]\ncharset = \"tiny\"", "charset", "minimal"),
            ("[ascii]\npixel_size = 0", "pixel_size", "from 1"),
            ("[ascii]\npixel_size = 1.5", "pixel_size", "1.5"),
            ("[ascii]\npixel_size = 4294967296", "pixel_size", "from 1"),
            ("[ascii]\nspacing = -1", "spacing", "from 0"),
            ("[ascii]\ncustom_chars = \"\"", "custom_chars", "ASCII"),
            ("[ascii]\ncustom_chars = \" ░█\"", "custom_chars", "ASCII"),
            ("[ascii]\ncustom_chars = \"a\\tb\"", "custom_chars", "ASCII"),
            ("[color]\nmode = \"sepia\"", "mode", "grayscale"),
            ("[color]\ntint = \"#12345\"", "tint", "#33FF99"),
            ("[color]\ntint = \"#+12345\"", "tint", "#33FF99"),
            ("[color]\nbackground = \"black\"", "background", "terminal"),
            ("[color]\nbrightness = 101", "brightness", "0 to 100"),
            ("[color]\ncontrast = 0", "contrast", "above 0.0"),
            ("[color]\ncontrast = nan", "contrast", "above 0.0"),
            ("[color]\ncontrast = inf", "contrast", "above 0.0"),
            ("[color]\ndark_cutoff = 101", "dark_cutoff", "0 to 100"),
            ("[layout]\nfit = \"fill\"", "fit", "contain"),
            ("[layout]\npadding = -1", "padding", "from 0"),
            ("[animation]\nspeed = 0", "speed", "0.1 to 10.0"),
            ("[animation]\nspeed = 11", "speed", "0.1 to 10.0"),
        ] {
            let message = parse(text).unwrap_err();
            assert!(message.contains(field), "{text}: {message}");
            assert!(message.contains(hint), "{text}: {message}");
        }
    }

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

    #[test]
    fn speed_shortens_delays() {
        let delay = Duration::from_millis(100);
        assert_eq!(Speed::default().shorten(delay), delay);
        let double = Speed::try_from(2.0).unwrap();
        assert_eq!(double.shorten(delay), Duration::from_millis(50));
    }
}
