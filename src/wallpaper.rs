use std::{
    fmt::{self, Display},
    fs,
    num::NonZeroU16,
    path::{Path, PathBuf},
    process,
    str::FromStr,
};

use image::{
    ExtendedColorType, GenericImageView, ImageEncoder, ImageFormat, Rgb, RgbImage, Rgba,
    codecs::png::{CompressionType, FilterType, PngEncoder},
};

use crate::{
    Error, Result,
    ascii::{
        AsciiGrid, SAMPLE_COLUMNS, SAMPLE_ROWS,
        font::{self, CELL_HEIGHT, CELL_WIDTH},
    },
    config::{Brightness, base_directory},
};

const SMALLEST: (u32, u32) = (640, 360);
const LARGEST: (u32, u32) = (7680, 4320);
const LARGEST_MOVING: (u32, u32) = (1280, 720);

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Size {
    width: u32,
    height: u32,
}

impl Size {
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

    pub fn visible_detail(self) -> (u32, u32) {
        let (columns, rows) = self.cells();
        (
            u32::from(columns.get()) * SAMPLE_COLUMNS,
            u32::from(rows.get()) * SAMPLE_ROWS,
        )
    }

    fn cells(self) -> (NonZeroU16, NonZeroU16) {
        let cells = |pixels: u32, cell: u32| {
            u16::try_from(pixels / cell)
                .ok()
                .and_then(NonZeroU16::new)
                .unwrap_or(NonZeroU16::MIN)
        };
        (
            cells(self.width, CELL_WIDTH),
            cells(self.height, CELL_HEIGHT),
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

pub fn render<I>(image: I, size: Size, brightness: Brightness) -> RgbImage
where
    I: GenericImageView<Pixel = Rgba<u8>>,
{
    let grid = arrange(&image, size);
    drop(image);
    draw(&grid, size, brightness)
}

pub fn draw(grid: &AsciiGrid, size: Size, brightness: Brightness) -> RgbImage {
    let left = (size.width - u32::from(grid.columns()) * CELL_WIDTH) / 2;
    let top = (size.height - u32::from(grid.rows()) * CELL_HEIGHT) / 2;

    let mut canvas = RgbImage::new(size.width, size.height);
    for (row, line) in (0u32..).zip(grid.lines()) {
        for (column, cell) in (0u32..).zip(line) {
            let color = dim(cell.color(), brightness);
            for (offset, &alpha) in (0u32..).zip(font::bitmap(cell.glyph())) {
                let shade = |channel: u8| (u16::from(channel) * u16::from(alpha) / 255) as u8;
                canvas.put_pixel(
                    left + column * CELL_WIDTH + offset % CELL_WIDTH,
                    top + row * CELL_HEIGHT + offset / CELL_WIDTH,
                    Rgb(color.map(shade)),
                );
            }
        }
    }
    canvas
}

pub fn arrange<I>(image: &I, size: Size) -> AsciiGrid
where
    I: GenericImageView<Pixel = Rgba<u8>>,
{
    let (columns, rows) = size.cells();
    AsciiGrid::fill(image, columns, rows)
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

pub fn encode(wallpaper: &RgbImage, encoding: Encoding) -> Result<Vec<u8>> {
    let (compression, filter) = match encoding {
        Encoding::Quick => (CompressionType::Fast, FilterType::Adaptive),
        Encoding::Small => (CompressionType::Level(6), FilterType::NoFilter),
    };
    let mut png = Vec::new();
    PngEncoder::new_with_quality(&mut png, compression, filter)
        .write_image(
            wallpaper,
            wallpaper.width(),
            wallpaper.height(),
            ExtendedColorType::Rgb8,
        )
        .map_err(Error::Encode)?;
    Ok(png)
}

// The terminal may read the file at any moment, so it is replaced in one step.
pub fn save(wallpaper: &RgbImage, path: &Path) -> Result<()> {
    let write_error = |source| Error::Write {
        path: path.to_owned(),
        source,
    };
    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory).map_err(|source| write_error(source.into()))?;
    }
    let partial = path.with_extension(format!("{}.part", process::id()));
    let saved = wallpaper
        .save_with_format(&partial, ImageFormat::Png)
        .and_then(|()| Ok(fs::rename(&partial, path)?));
    if saved.is_err() {
        let _ = fs::remove_file(&partial);
    }
    saved.map_err(write_error)
}

#[cfg(test)]
mod tests {
    use image::RgbaImage;

    use super::*;

    fn gradient(width: u32, height: u32) -> RgbaImage {
        RgbaImage::from_fn(width, height, |x, y| {
            Rgba([(x * 255 / width) as u8, (y * 255 / height) as u8, 90, 255])
        })
    }

    fn full() -> Brightness {
        "100".parse().unwrap()
    }

    fn drawn(image: &RgbaImage) -> RgbImage {
        render(image.clone(), standard(), full())
    }

    fn standard() -> Size {
        "1920x1080".parse().unwrap()
    }

    #[test]
    fn every_cell_is_one_glyph_in_one_color_on_black() {
        let image = gradient(320, 180);
        let wallpaper = drawn(&image);
        let grid = arrange(&image, standard());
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
            let size = Size {
                width: width.parse().unwrap(),
                height: height.parse().unwrap(),
            };
            let (width, height) = size.visible_detail();
            let image = RgbaImage::from_fn(width, height, |x, y| {
                let edge = x < 2 || y < 4 || x >= width - 2 || y >= height - 4;
                if edge {
                    Rgba([255; 4])
                } else {
                    Rgba([0, 0, 0, 255])
                }
            });
            let grid = arrange(&image, size);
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
        let wallpaper = drawn(&gradient(8, 8));
        let sizes = [Encoding::Quick, Encoding::Small].map(|encoding| {
            let png = encode(&wallpaper, encoding).unwrap();
            let decoded = image::load_from_memory(&png).unwrap();
            assert_eq!(decoded.into_rgb8(), wallpaper);
            png.len()
        });
        assert!(sizes[1] < sizes[0], "{sizes:?}");
    }

    #[test]
    fn brightness_scales_every_color_and_size_sets_the_canvas() {
        let white = RgbaImage::from_pixel(16, 9, Rgba([255; 4]));
        let size: Size = "641x363".parse().unwrap();
        for (percent, brightest) in [("0", 0), ("40", 102), ("100", 255)] {
            let wallpaper = render(white.clone(), size, percent.parse().unwrap());
            assert_eq!(wallpaper.dimensions(), (641, 363));
            let found = wallpaper.into_raw().into_iter().max().unwrap();
            assert!(found <= brightest && found >= brightest / 2, "{found}");
        }
    }

    #[test]
    fn saving_creates_the_directory_and_leaves_no_partial_file() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("nested/wallpaper.png");
        let wallpaper = drawn(&gradient(8, 8));
        save(&wallpaper, &path).unwrap();
        save(&wallpaper, &path).unwrap();
        assert_eq!(image::open(&path).unwrap().into_rgb8(), wallpaper);
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn an_unwritable_destination_is_a_write_error() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("file");
        fs::write(&file, b"").unwrap();
        let result = save(&drawn(&gradient(8, 8)), &file.join("wallpaper.png"));
        assert!(matches!(result, Err(Error::Write { .. })));
    }
}
