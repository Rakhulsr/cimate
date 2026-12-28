mod cli;

use std::{
    fs,
    io::{self, ErrorKind, IsTerminal, Write},
    path::Path,
    time::Duration,
};

use anyhow::{Context, Result, bail};
use cimate::{
    animator::{Animation, EFFECT_GLYPHS, Effect, EffectOptions, TimedGrid},
    ascii::{AsciiGrid, ColorMode, Converter, TERMINAL_CELL_ASPECT, output},
    decoder::Source,
    export::{self, AnimationOptions, OutputFormat, Palette},
    renderer::{GlyphAtlas, Renderer, load_font},
    wallpaper,
};
use clap::Parser;
use image::RgbImage;

use cli::{AnimateArgs, Cli, Command, ConvertArgs, FontArgs, MotionArgs, StyleArgs, WallpaperArgs};

const DEFAULT_COLUMNS: u32 = 120;
const DEFAULT_DURATION: Duration = Duration::from_secs(4);

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Convert(args) => convert(&args),
        Command::Animate(args) => animate(&args),
        Command::Wallpaper(args) => make_wallpaper(&args),
    }
}

fn convert(args: &ConvertArgs) -> Result<()> {
    let format = args
        .output
        .as_deref()
        .map(OutputFormat::from_path)
        .transpose()?;
    let converter = args.style.converter()?;
    let image = Source::open(&args.input, args.style.bg)?.into_first_image(&args.input)?;

    match (format, args.output.as_deref()) {
        (None, _) => {
            let columns = args.width.unwrap_or_else(terminal_columns);
            let grid = converter.convert_to_width(&image, columns, TERMINAL_CELL_ASPECT);
            let color_terminal =
                io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
            print(&to_text(&grid, args.style.use_ansi(color_terminal)))
        }
        (Some(OutputFormat::Text), Some(path)) => {
            let columns = args.width.unwrap_or(DEFAULT_COLUMNS);
            let grid = converter.convert_to_width(&image, columns, TERMINAL_CELL_ASPECT);
            fs::write(path, to_text(&grid, args.style.use_ansi(false)))
                .with_context(|| format!("cannot write {}", path.display()))
        }
        (Some(OutputFormat::Png), Some(path)) => {
            let atlas = build_atlas(&args.font, &converter, false)?;
            let columns = args.width.unwrap_or(DEFAULT_COLUMNS);
            let grid = converter.convert_to_width(&image, columns, atlas.cell().aspect());
            let renderer = Renderer::fitting(atlas, &grid, args.style.bg)?;
            Ok(export::write_png(&renderer.render(&grid), path)?)
        }
        _ => bail!("convert writes .txt or .png, use animate for .gif and .mp4"),
    }
}

fn animate(args: &AnimateArgs) -> Result<()> {
    let format = OutputFormat::from_path(&args.output)?;
    if !matches!(format, OutputFormat::Gif | OutputFormat::Mp4) {
        bail!("animate writes .gif or .mp4, use convert for .txt and .png");
    }
    let converter = args.style.converter()?;
    let atlas = build_atlas(&args.font, &converter, true)?;
    let aspect = atlas.cell().aspect();
    let source = Source::open(&args.input, args.style.bg)?;
    let animation = build_animation(source, &args.style, &args.motion, format, |image| {
        Ok(converter.convert_to_width(image, args.width, aspect))
    })?;
    let first = animation.first_grid().context("the input has no frames")?;
    let renderer = Renderer::fitting(atlas, first, args.style.bg)?;
    export_animation(
        &animation,
        &renderer,
        &args.output,
        format,
        converter.color,
        &args.motion,
    )
}

fn make_wallpaper(args: &WallpaperArgs) -> Result<()> {
    let format = OutputFormat::from_path(&args.output)?;
    let converter = args.style.converter()?;
    let is_animated = match format {
        OutputFormat::Gif | OutputFormat::Mp4 => true,
        OutputFormat::Png if args.motion.effect.is_some() => {
            bail!("a .png wallpaper is still, use .mp4 or .gif with --effect")
        }
        OutputFormat::Png => false,
        OutputFormat::Text => bail!("wallpaper writes .png, .gif or .mp4"),
    };
    let atlas = build_atlas(&args.font, &converter, is_animated)?;
    let (canvas, cell) = (args.size.0, atlas.cell());
    let renderer = Renderer::new(atlas, canvas, args.style.bg)?;
    let to_grid =
        |image: &RgbImage| wallpaper::compose(image, &converter, canvas, cell, args.fit.into());

    let source = Source::open(&args.input, args.style.bg)?;
    if !is_animated {
        let grid = to_grid(&source.into_first_image(&args.input)?)?;
        return Ok(export::write_png(&renderer.render(&grid), &args.output)?);
    }
    let animation = build_animation(source, &args.style, &args.motion, format, to_grid)?;
    export_animation(
        &animation,
        &renderer,
        &args.output,
        format,
        converter.color,
        &args.motion,
    )
}

fn build_animation(
    source: Source,
    style: &StyleArgs,
    motion: &MotionArgs,
    format: OutputFormat,
    to_grid: impl Fn(&RgbImage) -> cimate::Result<AsciiGrid>,
) -> Result<Animation> {
    let options = |effect| EffectOptions {
        effect,
        seed: motion.seed,
        accent: style.accent(),
        background: style.bg,
    };
    let effect = motion.effect.map(Effect::from);
    match source {
        Source::Still(image) => Ok(Animation::from_still(
            to_grid(&image)?,
            frame_rate(motion, format),
            motion.duration.unwrap_or(DEFAULT_DURATION),
            options(effect.unwrap_or(Effect::Matrix)),
        )),
        Source::Animated(frames) => {
            if motion.duration.is_some() {
                eprintln!("warning: --duration is ignored, animated input keeps its own timing");
            }
            if motion.fps.is_some() && format == OutputFormat::Gif {
                eprintln!("warning: --fps is ignored, animated input keeps its own timing");
            }
            let frames = frames
                .map(|frame| -> cimate::Result<TimedGrid> {
                    let frame = frame?;
                    Ok(TimedGrid {
                        grid: to_grid(&frame.image)?,
                        delay: frame.delay,
                    })
                })
                .collect::<cimate::Result<Vec<_>>>()?;
            Ok(Animation::from_frames(frames, effect.map(options)))
        }
    }
}

fn export_animation(
    animation: &Animation,
    renderer: &Renderer,
    path: &Path,
    format: OutputFormat,
    color: ColorMode,
    motion: &MotionArgs,
) -> Result<()> {
    let options = AnimationOptions {
        fps: frame_rate(motion, format),
        crf: motion.crf,
        palette: match color {
            ColorMode::Source => Palette::Cube,
            ColorMode::Monochrome(foreground) => Palette::Ramp { foreground },
        },
    };
    let show_progress = io::stderr().is_terminal();
    export::write_animation(animation, renderer, path, options, |done, total| {
        if show_progress {
            eprint!("\r{done}/{total} frames");
        }
    })?;
    if show_progress {
        eprintln!();
    }
    Ok(())
}

fn build_atlas(font: &FontArgs, converter: &Converter, with_effects: bool) -> Result<GlyphAtlas> {
    let effect_glyphs = if with_effects { EFFECT_GLYPHS } else { "" };
    let glyphs = converter
        .charset
        .glyphs()
        .iter()
        .copied()
        .chain(effect_glyphs.chars());
    let loaded = load_font(font.font.as_deref())?;
    Ok(GlyphAtlas::new(&loaded, font.font_size, glyphs)?)
}

fn frame_rate(motion: &MotionArgs, format: OutputFormat) -> u32 {
    motion.fps.unwrap_or(match format {
        OutputFormat::Mp4 => 30,
        _ => 20,
    })
}

fn terminal_columns() -> u32 {
    terminal_size::terminal_size().map_or(80, |(width, _)| u32::from(width.0).max(1))
}

fn to_text(grid: &AsciiGrid, ansi: bool) -> String {
    if ansi {
        output::to_ansi(grid)
    } else {
        output::to_plain(grid)
    }
}

fn print(text: &str) -> Result<()> {
    match io::stdout().write_all(text.as_bytes()) {
        Err(error) if error.kind() != ErrorKind::BrokenPipe => {
            Err(error).context("cannot write to the terminal")
        }
        _ => Ok(()),
    }
}
