use std::{path::PathBuf, time::Duration};

use cimate::{
    Result,
    animator::Effect,
    ascii::{ColorMode, Converter, charset::Charset},
    color::{Rgb, parse_hex},
    wallpaper::{Fit, Resolution},
};
use clap::{Args, Parser, Subcommand, ValueEnum, value_parser};

const DEFAULT_FOREGROUND: Rgb = [230, 230, 230];
const MATRIX_GREEN: Rgb = [0, 255, 70];

#[derive(Parser)]
#[command(version, about)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    #[command(about = "Convert an image to ASCII in the terminal, a .txt or a .png file")]
    Convert(ConvertArgs),
    #[command(about = "Create an ASCII animation as .gif or .mp4")]
    Animate(AnimateArgs),
    #[command(about = "Create a screen-sized ASCII wallpaper as .png, .gif or .mp4")]
    Wallpaper(WallpaperArgs),
}

#[derive(Args)]
pub struct ConvertArgs {
    pub input: PathBuf,
    #[arg(short, long, help = "Output .txt or .png file [default: terminal]")]
    pub output: Option<PathBuf>,
    #[arg(short, long, value_parser = value_parser!(u32).range(1..=2000), help = "Width in characters")]
    pub width: Option<u32>,
    #[command(flatten)]
    pub style: StyleArgs,
    #[command(flatten)]
    pub font: FontArgs,
}

#[derive(Args)]
pub struct AnimateArgs {
    pub input: PathBuf,
    #[arg(short, long, help = "Output .gif or .mp4 file")]
    pub output: PathBuf,
    #[arg(short, long, default_value_t = 120, value_parser = value_parser!(u32).range(1..=2000), help = "Width in characters")]
    pub width: u32,
    #[command(flatten)]
    pub style: StyleArgs,
    #[command(flatten)]
    pub font: FontArgs,
    #[command(flatten)]
    pub motion: MotionArgs,
}

#[derive(Args)]
pub struct WallpaperArgs {
    pub input: PathBuf,
    #[arg(short, long, help = "Output .png, .gif or .mp4 file")]
    pub output: PathBuf,
    #[arg(
        short,
        long,
        default_value = "1080p",
        help = "1080p, 1440p, 4k or WIDTHxHEIGHT"
    )]
    pub size: Resolution,
    #[arg(long, value_enum, default_value_t = FitArg::Cover, help = "Crop to fill the screen or show the whole image")]
    pub fit: FitArg,
    #[command(flatten)]
    pub style: StyleArgs,
    #[command(flatten)]
    pub font: FontArgs,
    #[command(flatten)]
    pub motion: MotionArgs,
}

#[derive(Args)]
pub struct StyleArgs {
    #[arg(long, value_enum, default_value_t = CharsetArg::Standard)]
    pub charset: CharsetArg,
    #[arg(
        long,
        value_name = "CHARS",
        conflicts_with = "charset",
        help = "Custom characters, darkest to brightest"
    )]
    pub custom_chars: Option<String>,
    #[arg(long, help = "Reverse the character set, for light backgrounds")]
    pub invert: bool,
    #[arg(long, value_enum, default_value_t = ColorArg::Auto, help = "Use the image colors")]
    pub color: ColorArg,
    #[arg(long, value_name = "HEX", value_parser = parse_hex, help = "Single text color, also the effect color")]
    pub fg: Option<Rgb>,
    #[arg(long, value_name = "HEX", value_parser = parse_hex, default_value = "#000000", help = "Background color")]
    pub bg: Rgb,
}

impl StyleArgs {
    pub fn converter(&self) -> Result<Converter> {
        let charset = match (&self.custom_chars, self.charset) {
            (Some(ramp), _) => Charset::custom(ramp)?,
            (None, CharsetArg::Standard) => Charset::standard(),
            (None, CharsetArg::Dense) => Charset::dense(),
            (None, CharsetArg::Blocks) => Charset::blocks(),
        };
        let charset = if self.invert {
            charset.inverted()
        } else {
            charset
        };
        let color = match (self.color, self.fg) {
            (ColorArg::Always, _) | (ColorArg::Auto, None) => ColorMode::Source,
            (ColorArg::Never, fg) => ColorMode::Monochrome(fg.unwrap_or(DEFAULT_FOREGROUND)),
            (ColorArg::Auto, Some(fg)) => ColorMode::Monochrome(fg),
        };
        Ok(Converter { charset, color })
    }

    pub fn accent(&self) -> Rgb {
        match (self.fg, self.color) {
            (Some(fg), _) => fg,
            (None, ColorArg::Never) => DEFAULT_FOREGROUND,
            (None, _) => MATRIX_GREEN,
        }
    }

    pub fn use_ansi(&self, is_color_terminal: bool) -> bool {
        match self.color {
            ColorArg::Always => true,
            ColorArg::Never => false,
            ColorArg::Auto => is_color_terminal,
        }
    }
}

#[derive(Args)]
pub struct FontArgs {
    #[arg(
        long,
        value_name = "FILE",
        help = "TTF or OTF monospace font [default: bundled JetBrains Mono]"
    )]
    pub font: Option<PathBuf>,
    #[arg(
        long,
        default_value_t = 16,
        help = "Character height in pixels, smaller shows more detail"
    )]
    pub font_size: u32,
}

#[derive(Args)]
pub struct MotionArgs {
    #[arg(
        long,
        value_enum,
        help = "Animation effect [default: matrix for still images, none for animated GIFs]"
    )]
    pub effect: Option<EffectArg>,
    #[arg(long, value_parser = value_parser!(u32).range(1..=60), help = "Frames per second [default: 20 for GIF, 30 for MP4]")]
    pub fps: Option<u32>,
    #[arg(long, value_name = "SECONDS", value_parser = parse_duration, help = "Length for still images [default: 4]")]
    pub duration: Option<Duration>,
    #[arg(long, default_value_t = 0, help = "Seed for random effects")]
    pub seed: u64,
    #[arg(long, default_value_t = 18, value_parser = value_parser!(u8).range(0..=51), help = "MP4 quality, lower is better")]
    pub crf: u8,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum CharsetArg {
    Standard,
    Dense,
    Blocks,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum ColorArg {
    Auto,
    Always,
    Never,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum FitArg {
    Contain,
    Cover,
}

impl From<FitArg> for Fit {
    fn from(fit: FitArg) -> Self {
        match fit {
            FitArg::Contain => Self::Contain,
            FitArg::Cover => Self::Cover,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
pub enum EffectArg {
    Matrix,
    Wave,
    Glitch,
    Reveal,
}

impl From<EffectArg> for Effect {
    fn from(effect: EffectArg) -> Self {
        match effect {
            EffectArg::Matrix => Self::Matrix,
            EffectArg::Wave => Self::Wave,
            EffectArg::Glitch => Self::Glitch,
            EffectArg::Reveal => Self::Reveal,
        }
    }
}

fn parse_duration(text: &str) -> Result<Duration, String> {
    text.parse::<f64>()
        .ok()
        .filter(|seconds| (0.1..=60.0).contains(seconds))
        .map(Duration::from_secs_f64)
        .ok_or_else(|| "expected 0.1 to 60 seconds".to_owned())
}
