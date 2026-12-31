use image::{RgbImage, RgbaImage};

use super::*;
use crate::{
    ascii::font::{self, CELL_HEIGHT, CELL_WIDTH},
    theme::Theme,
};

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
