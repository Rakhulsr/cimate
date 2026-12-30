use std::{
    fmt::{self, Display},
    fs,
    io::{BufWriter, Write},
    num::NonZeroU16,
    path::{Path, PathBuf},
    str::FromStr,
};

use image::{
    DynamicImage, GenericImageView, ImageBuffer, ImageEncoder, ImageFormat, ImageResult, Pixel,
    Rgb, RgbImage, Rgba, RgbaImage,
    codecs::png::{CompressionType, FilterType, PngEncoder},
};
use serde::Deserialize;

use crate::{
    Error, Result,
    ascii::{
        AsciiGrid, Pitch, SAMPLE_COLUMNS, SAMPLE_ROWS,
        font::{self, CELL_WIDTH},
    },
    config::{Brightness, Config, base_directory},
    decoder::Source,
    file,
    theme::{Background, Fit, Theme},
};

const SMALLEST: (u32, u32) = (640, 360);
const LARGEST: (u32, u32) = (7680, 4320);
const LARGEST_MOVING: (u32, u32) = (1280, 720);

#[derive(Clone, Copy, Debug, Deserialize, Hash, PartialEq, Eq)]
#[serde(try_from = "String")]
pub struct Size {
    width: u32,
    height: u32,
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

    fn cells(self, image: (u32, u32), theme: &Theme) -> (NonZeroU16, NonZeroU16) {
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

pub fn visible_detail(image: (u32, u32), config: &Config) -> (u32, u32) {
    let (columns, rows) = config.size.cells(image, &config.theme);
    let height = u32::from(rows.get()) * SAMPLE_ROWS;
    let most_wide = u32::from(columns.get()) * SAMPLE_COLUMNS * 2;
    let aspect = match config.theme.layout.fit {
        Fit::Cover => {
            f64::from(columns.get()) / f64::from(rows.get()) * Pitch::of(&config.theme).aspect()
        }
        Fit::Contain => f64::from(image.0.max(1)) / f64::from(image.1.max(1)),
    };
    let width = (f64::from(height) * aspect).round() as u32;
    (width.clamp(1, most_wide), height)
}

pub fn render<I>(image: I, config: &Config) -> DynamicImage
where
    I: GenericImageView<Pixel = Rgba<u8>>,
{
    let grid = arrange(&image, config);
    drop(image);
    draw(&grid, config)
}

pub fn compose(source: Source, path: &Path, config: &Config) -> Result<(DynamicImage, bool)> {
    Ok(match source {
        Source::Still(picture) => (render(picture, config), false),
        Source::Moving(mut frames) => {
            let first = frames.next()?.ok_or_else(|| Error::NoFrames {
                path: path.to_owned(),
            })?;
            (render(first.image, &config.while_moving()), true)
        }
    })
}

pub fn draw(grid: &AsciiGrid, config: &Config) -> DynamicImage {
    let Size { width, height } = config.size;
    match config.theme.color.background {
        Background::Solid(background) => {
            let canvas = RgbImage::from_pixel(width, height, Rgb(background));
            paint(canvas, grid, config, |color, alpha| {
                Rgb(std::array::from_fn(|channel| {
                    let ink = u16::from(color[channel]) * u16::from(alpha);
                    let rest = u16::from(background[channel]) * u16::from(255 - alpha);
                    ((ink + rest) / 255) as u8
                }))
            })
            .into()
        }
        Background::Terminal => {
            let canvas = RgbaImage::new(width, height);
            paint(canvas, grid, config, |[red, green, blue], alpha| {
                Rgba([red, green, blue, alpha])
            })
            .into()
        }
    }
}

fn paint<P>(
    mut canvas: ImageBuffer<P, Vec<u8>>,
    grid: &AsciiGrid,
    config: &Config,
    shade: impl Fn([u8; 3], u8) -> P,
) -> ImageBuffer<P, Vec<u8>>
where
    P: Pixel<Subpixel = u8>,
{
    let (width, height) = canvas.dimensions();
    let pitch = Pitch::of(&config.theme);
    let pixel = config.theme.ascii.pixel_size.get();
    let spacing = config.theme.ascii.spacing.get();
    let start = |cells: u16, pitch: u32, side: u32| {
        let used = u32::from(cells)
            .saturating_mul(pitch)
            .saturating_sub(spacing);
        side.saturating_sub(used) / 2
    };
    let left = start(grid.columns(), pitch.width, width);
    let top = start(grid.rows(), pitch.height, height);
    let block = |origin: u32, offset: u32, side: u32| {
        let first = origin.saturating_add(offset.saturating_mul(pixel));
        first.min(side)..first.saturating_add(pixel).min(side)
    };

    for (row, line) in (0u32..).zip(grid.lines()) {
        let cell_top = top.saturating_add(row.saturating_mul(pitch.height));
        for (column, cell) in (0u32..).zip(line) {
            let cell_left = left.saturating_add(column.saturating_mul(pitch.width));
            let color = dim(cell.color(), config.theme.brightness());
            for (offset, &alpha) in (0u32..).zip(font::bitmap(cell.glyph())) {
                let ink = shade(color, alpha);
                for y in block(cell_top, offset / CELL_WIDTH, height) {
                    for x in block(cell_left, offset % CELL_WIDTH, width) {
                        canvas.put_pixel(x, y, ink);
                    }
                }
            }
        }
    }
    canvas
}

pub fn arrange<I>(image: &I, config: &Config) -> AsciiGrid
where
    I: GenericImageView<Pixel = Rgba<u8>>,
{
    let (columns, rows) = config.size.cells(image.dimensions(), &config.theme);
    AsciiGrid::fill(image, columns, rows, &config.theme)
}

fn dim(color: [u8; 3], brightness: Brightness) -> [u8; 3] {
    color.map(|channel| (u16::from(channel) * u16::from(brightness.percent()) / 100) as u8)
}

pub fn data_directory() -> Result<PathBuf> {
    Ok(base_directory("XDG_DATA_HOME", ".local/share")?.join("cimate"))
}

pub fn default_path() -> Result<PathBuf> {
    Ok(data_directory()?.join("wallpaper.png"))
}

#[derive(Clone, Copy, Debug)]
pub enum Encoding {
    Quick,
    Small,
}

pub fn encode(wallpaper: &DynamicImage, encoding: Encoding) -> Result<Vec<u8>> {
    let (compression, filter) = match encoding {
        Encoding::Quick => (CompressionType::Fast, FilterType::Adaptive),
        Encoding::Small => (CompressionType::Level(6), FilterType::NoFilter),
    };
    let mut png = Vec::new();
    PngEncoder::new_with_quality(&mut png, compression, filter)
        .write_image(
            wallpaper.as_bytes(),
            wallpaper.width(),
            wallpaper.height(),
            wallpaper.color().into(),
        )
        .map_err(Error::Encode)?;
    Ok(png)
}

pub fn save(wallpaper: &DynamicImage, path: &Path) -> Result<()> {
    let write_error = |source| Error::Write {
        path: path.to_owned(),
        source,
    };
    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory).map_err(|source| write_error(source.into()))?;
    }
    file::replace(path, |file| -> ImageResult<()> {
        let mut writer = BufWriter::new(file);
        wallpaper.write_to(&mut writer, ImageFormat::Png)?;
        Ok(writer.flush()?)
    })
    .map_err(write_error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ascii::font::CELL_HEIGHT;

    fn gradient(width: u32, height: u32) -> RgbaImage {
        RgbaImage::from_fn(width, height, |x, y| {
            Rgba([(x * 255 / width) as u8, (y * 255 / height) as u8, 90, 255])
        })
    }

    fn look(size: &str, theme: &str) -> Config {
        let mut theme: Theme = toml_edit::de::from_str(theme).unwrap();
        let full = "100".parse().unwrap();
        theme.color.brightness.get_or_insert(full);
        Config {
            size: size.parse().unwrap(),
            theme,
            ..Config::default()
        }
    }

    fn drawn(image: &RgbaImage) -> RgbImage {
        render(image.clone(), &look("1920x1080", "")).into_rgb8()
    }

    fn standard() -> Size {
        "1920x1080".parse().unwrap()
    }

    #[test]
    fn every_cell_is_one_glyph_in_one_color_on_black() {
        let image = gradient(320, 180);
        let wallpaper = drawn(&image);
        let grid = arrange(&image, &look("1920x1080", ""));
        assert_eq!((grid.columns(), grid.rows()), (480, 135));

        for (row, line) in (0u32..).zip(grid.lines()) {
            for (column, cell) in (0u32..).zip(line) {
                for (offset, &alpha) in (0u32..).zip(font::bitmap(cell.glyph())) {
                    let pixel = wallpaper.get_pixel(
                        column * CELL_WIDTH + offset % CELL_WIDTH,
                        row * CELL_HEIGHT + offset / CELL_WIDTH,
                    );
                    let expected = cell
                        .color()
                        .map(|channel| (u16::from(channel) * u16::from(alpha) / 255) as u8);
                    assert_eq!(pixel.0, expected);
                }
            }
        }
    }

    #[test]
    fn a_tall_image_covers_the_whole_canvas() {
        let wallpaper = drawn(&RgbaImage::from_pixel(10, 20, Rgba([255; 4])));
        assert_eq!(
            wallpaper.dimensions(),
            (standard().width, standard().height)
        );
        for (x, y) in [(0, 0), (1916, 0), (0, 1072), (1916, 1072)] {
            let lit = (0..CELL_WIDTH).any(|across| {
                (0..CELL_HEIGHT).any(|down| wallpaper.get_pixel(x + across, y + down).0 != [0; 3])
            });
            assert!(lit, "{x}x{y}");
        }
    }

    #[test]
    fn size_is_accepted_only_inside_its_range() {
        for text in ["640x360", "1366x768", "7680x4320"] {
            assert_eq!(text.parse::<Size>().unwrap().to_string(), text);
        }
        for text in ["639x360", "640x4321", "x", "640", "640x360x1"] {
            assert!(text.parse::<Size>().is_err(), "{text:?}");
        }
    }

    #[test]
    fn a_moving_wallpaper_is_limited_in_size_and_keeps_its_shape() {
        for (still, moving) in [
            ("640x360", "640x360"),
            ("1280x720", "1280x720"),
            ("1920x1080", "1280x720"),
            ("2560x1600", "1152x720"),
            ("3440x1440", "1280x535"),
            ("640x4320", "106x720"),
            ("7680x360", "1280x60"),
        ] {
            let size: Size = still.parse().unwrap();
            assert_eq!(size.while_moving().to_string(), moving, "{still}");
        }
    }

    #[test]
    fn a_picture_with_only_the_visible_detail_is_not_cropped() {
        for size in ["1280x720", "1280x535", "106x720"] {
            let (width, height) = size.split_once('x').unwrap();
            let mut config = look("640x360", "");
            config.size = Size {
                width: width.parse().unwrap(),
                height: height.parse().unwrap(),
            };
            let (width, height) = visible_detail((1, 1), &config);
            let image = RgbaImage::from_fn(width, height, |x, y| {
                let edge = x < 2 || y < 4 || x >= width - 2 || y >= height - 4;
                if edge {
                    Rgba([255; 4])
                } else {
                    Rgba([0, 0, 0, 255])
                }
            });
            let grid = arrange(&image, &config);
            let lines: Vec<_> = grid.lines().collect();
            let last = lines.len() - 1;
            for line in [lines[0], lines[last]] {
                assert!(line.iter().all(|cell| cell.color() == [255; 3]));
            }
            for line in &lines[1..last] {
                assert!(
                    line[1..line.len() - 1]
                        .iter()
                        .all(|cell| cell.color() == [0; 3])
                );
            }
        }
    }

    #[test]
    fn an_encoded_frame_is_the_same_picture() {
        let wallpaper = DynamicImage::from(drawn(&gradient(8, 8)));
        let sizes = [Encoding::Quick, Encoding::Small].map(|encoding| {
            let png = encode(&wallpaper, encoding).unwrap();
            let decoded = image::load_from_memory(&png).unwrap();
            assert_eq!(decoded, wallpaper);
            png.len()
        });
        assert!(sizes[1] < sizes[0], "{sizes:?}");
    }

    #[test]
    fn brightness_scales_every_color_and_size_sets_the_canvas() {
        let white = RgbaImage::from_pixel(16, 9, Rgba([255; 4]));
        for (percent, brightest) in [("0", 0), ("40", 102), ("100", 255)] {
            let config = look("641x363", &format!("[color]\nbrightness = {percent}"));
            let wallpaper = render(white.clone(), &config).into_rgb8();
            assert_eq!(wallpaper.dimensions(), (641, 363));
            let found = wallpaper.into_raw().into_iter().max().unwrap();
            assert!(found <= brightest && found >= brightest / 2, "{found}");
        }
    }

    #[test]
    fn saving_creates_the_directory_and_leaves_no_partial_file() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("nested/wallpaper.png");
        let wallpaper = DynamicImage::from(drawn(&gradient(8, 8)));
        save(&wallpaper, &path).unwrap();
        save(&wallpaper, &path).unwrap();
        assert_eq!(image::open(&path).unwrap(), wallpaper);
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn an_unwritable_destination_is_a_write_error() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("file");
        fs::write(&file, b"").unwrap();
        let result = save(&drawn(&gradient(8, 8)).into(), &file.join("wallpaper.png"));
        assert!(matches!(result, Err(Error::Write { .. })));
    }

    fn lit(wallpaper: &DynamicImage) -> (u32, u32, u32, u32) {
        let pixels = wallpaper.to_rgb8();
        let inked = || pixels.enumerate_pixels().filter(|(_, _, p)| p.0 != [0; 3]);
        (
            inked().map(|(x, _, _)| x).min().unwrap(),
            inked().map(|(_, y, _)| y).min().unwrap(),
            inked().map(|(x, _, _)| x).max().unwrap(),
            inked().map(|(_, y, _)| y).max().unwrap(),
        )
    }

    fn white(width: u32, height: u32) -> RgbaImage {
        RgbaImage::from_pixel(width, height, Rgba([255; 4]))
    }

    #[test]
    fn larger_pixels_are_the_same_glyphs_enlarged() {
        let image = gradient(64, 36);
        let small = render(image.clone(), &look("640x360", "")).into_rgb8();
        let large = render(image, &look("1920x1080", "[ascii]\npixel_size = 3")).into_rgb8();
        for (x, y, pixel) in large.enumerate_pixels() {
            assert_eq!(pixel, small.get_pixel(x / 3, y / 3));
        }
    }

    #[test]
    fn spacing_leaves_empty_lines_between_the_glyphs() {
        let config = look("640x360", "[ascii]\nspacing = 4");
        let grid = arrange(&white(16, 9), &config);
        assert_eq!((grid.columns(), grid.rows()), (80, 30));
        let wallpaper = draw(&grid, &config).into_rgb8();
        for (x, y, pixel) in wallpaper.enumerate_pixels() {
            let is_gap = (x + 8 - 2) % 8 >= 4 || (y + 12 - 2) % 12 >= 8;
            assert!(!is_gap || pixel.0 == [0; 3], "{x}x{y}");
        }
    }

    #[test]
    fn contain_shows_the_whole_image_in_the_middle() {
        for (width, height, columns, rows) in
            [(100, 100, 90, 45), (400, 100, 160, 20), (100, 400, 23, 45)]
        {
            let config = look("640x360", "[layout]\nfit = \"contain\"");
            let grid = arrange(&white(width, height), &config);
            assert_eq!((grid.columns(), grid.rows()), (columns, rows));
            let (left, top, right, bottom) = lit(&draw(&grid, &config));
            assert!(left.abs_diff(639 - right) <= 4, "{left} {right}");
            assert!(top.abs_diff(359 - bottom) <= 8, "{top} {bottom}");
        }
    }

    #[test]
    fn padding_keeps_the_edges_empty() {
        let config = look("640x360", "[layout]\npadding = 3");
        let (left, top, right, bottom) = lit(&render(white(16, 9), &config));
        assert!(left >= 12 && right < 640 - 12, "{left} {right}");
        assert!(top >= 24 && bottom < 360 - 24, "{top} {bottom}");
    }

    #[test]
    fn a_solid_background_shows_between_the_ink() {
        let config = look("640x360", "[color]\nbackground = \"#102030\"");
        let blank = RgbaImage::from_pixel(4, 4, Rgba([0, 0, 0, 255]));
        let wallpaper = render(blank, &config).into_rgb8();
        assert!(wallpaper.pixels().all(|pixel| pixel.0 == [16, 32, 48]));
    }

    #[test]
    fn a_terminal_background_is_transparent_between_the_ink() {
        let config = look("640x360", "[color]\nbackground = \"terminal\"");
        let wallpaper = render(white(16, 9), &config);
        assert_eq!(wallpaper.color(), image::ColorType::Rgba8);
        let solid = render(white(16, 9), &look("640x360", "")).into_rgb8();
        for (clear, solid) in wallpaper.to_rgba8().pixels().zip(solid.pixels()) {
            assert_eq!(clear.0, [255, 255, 255, solid.0[0]]);
        }
    }

    #[test]
    fn extreme_values_never_fail() {
        let most = u32::MAX;
        for (pixel, spacing, padding) in [
            (most, 0, 0),
            (1, most, 0),
            (1, 0, most),
            (most, most, most),
            (200, 1, 0),
            (100, 300, 40),
        ] {
            for fit in ["cover", "contain"] {
                for (width, height) in [(1, 1), (3000, 2), (2, 3000)] {
                    let theme = format!(
                        "[ascii]\npixel_size = {pixel}\nspacing = {spacing}\n\
                         [layout]\npadding = {padding}\nfit = \"{fit}\""
                    );
                    let mut config = look("640x360", &theme);
                    let image = white(width, height);
                    assert_eq!(render(image.clone(), &config).width(), 640);
                    config.size = Size {
                        width: 106,
                        height: 1,
                    };
                    assert_eq!(render(image, &config).height(), 1);
                    let (wide, tall) = visible_detail((width, height), &config);
                    assert!(wide > 0 && tall > 0);
                }
            }
        }
    }
}
