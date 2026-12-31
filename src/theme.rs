pub mod builtin;
mod color;
mod number;

use serde::Deserialize;

use crate::config::Brightness;
pub use color::{Background, Contrast, Tint};
pub use number::{DarkCutoff, Padding, PixelSize, Spacing, Speed};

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
        assert_eq!(theme.color.dark_cutoff, DarkCutoff::try_from(7).unwrap());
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
}
