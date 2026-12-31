use image::RgbaImage;

use super::{palette::coverage, *};

fn fill(image: &RgbaImage, columns: u16, rows: u16) -> AsciiGrid {
    AsciiGrid::fill(
        image,
        NonZeroU16::new(columns).unwrap(),
        NonZeroU16::new(rows).unwrap(),
        &Theme::default(),
    )
}

fn themed(image: &RgbaImage, theme: &str) -> AsciiGrid {
    AsciiGrid::fill(
        image,
        NonZeroU16::new(20).unwrap(),
        NonZeroU16::new(10).unwrap(),
        &toml_edit::de::from_str(theme).unwrap(),
    )
}

fn colorful() -> RgbaImage {
    RgbaImage::from_fn(80, 80, |x, y| Rgba([x as u8 * 3, y as u8 * 3, 90, 255]))
}

fn glyphs(grid: &AsciiGrid) -> String {
    grid.lines().flatten().map(|cell| cell.glyph()).collect()
}

fn gray(value: u8) -> Rgba<u8> {
    Rgba([value, value, value, 255])
}

fn only_cell(image: &RgbaImage) -> Cell {
    fill(image, 1, 1).lines().next().unwrap()[0]
}

fn ink(glyph: char, samples: [usize; 4]) -> u32 {
    let coverage = coverage(glyph);
    samples.map(|index| u32::from(coverage[index])).iter().sum()
}

#[test]
fn filling_uses_every_cell_whatever_the_shape_of_the_image() {
    let (columns, rows) = (NonZeroU16::new(160).unwrap(), NonZeroU16::new(125).unwrap());
    for (width, height) in [(1, 1), (160, 90), (90, 160), (4000, 10), (10, 4000)] {
        let image = RgbaImage::from_pixel(width, height, Rgba([255; 4]));
        let grid = AsciiGrid::fill(&image, columns, rows, &Theme::default());
        assert_eq!((grid.columns(), grid.rows()), (160, 125));
        assert!(grid.lines().flatten().all(|cell| cell.glyph() == '@'));
    }
}

#[test]
fn grid_holds_one_printable_ascii_glyph_per_cell() {
    let image = RgbaImage::from_fn(64, 48, |x, y| {
        Rgba([x as u8 * 4, y as u8 * 5, 90, (x * y) as u8])
    });
    let grid = fill(&image, 80, 24);
    assert_eq!((grid.columns(), grid.rows()), (80, 24));
    assert_eq!(grid.lines().count(), 24);
    assert!(grid.lines().all(|line| line.len() == 80));
    assert!(
        grid.lines()
            .flatten()
            .all(|cell| matches!(cell.glyph(), ' '..='~'))
    );
}

#[test]
fn cropping_keeps_the_center_of_the_image() {
    let image = RgbaImage::from_fn(90, 10, |x, _| match x {
        0..30 => Rgba([255, 0, 0, 255]),
        60.. => Rgba([0, 0, 255, 255]),
        _ => Rgba([0, 255, 0, 255]),
    });
    let grid = fill(&image, 2, 1);
    assert!(
        grid.lines()
            .flatten()
            .all(|cell| cell.color() == [0, 255, 0])
    );
}

#[test]
fn black_and_white_map_to_the_ramp_ends() {
    let image = RgbaImage::from_fn(4, 4, |x, _| gray(if x < 2 { 0 } else { 255 }));
    let grid = fill(&image, 2, 1);
    let line = grid.lines().next().unwrap();
    assert_eq!((line[0].glyph(), line[0].color()), (' ', [0; 3]));
    assert_eq!((line[1].glyph(), line[1].color()), ('@', [255; 3]));
}

#[test]
fn flat_black_is_blank_and_flat_white_is_full() {
    for (value, glyph) in [(0, ' '), (255, '@')] {
        let image = RgbaImage::from_pixel(8, 8, Rgba([value, value, value, 255]));
        let grid = fill(&image, 8, 4);
        assert!(grid.lines().flatten().all(|cell| cell.glyph() == glyph));
    }
}

#[test]
fn hidden_colors_of_transparent_pixels_never_leak() {
    let image = RgbaImage::from_fn(40, 40, |x, _| {
        if x < 20 {
            Rgba([255, 0, 0, 0])
        } else {
            Rgba([0, 0, 255, 255])
        }
    });
    let grid = fill(&image, 7, 7);
    assert!(grid.lines().flatten().all(|cell| cell.color()[0] == 0));
    assert!(grid.lines().flatten().any(|cell| cell.color()[2] > 0));
}

#[test]
fn glyph_shape_follows_the_bright_side_of_a_cell() {
    let (top, bottom) = ([0, 1, 2, 3], [4, 5, 6, 7]);
    let (left, right) = ([0, 2, 4, 6], [1, 3, 5, 7]);
    for (bright, dark) in [(top, bottom), (bottom, top), (left, right), (right, left)] {
        let image = RgbaImage::from_fn(2, 4, |x, y| {
            gray(if bright.contains(&((y * 2 + x) as usize)) {
                255
            } else {
                0
            })
        });
        let glyph = only_cell(&image).glyph();
        assert!(
            2 * ink(glyph, bright) > 3 * ink(glyph, dark),
            "{glyph:?} for {bright:?}"
        );
    }
}

#[test]
fn flat_areas_stay_uniform() {
    let image = RgbaImage::from_pixel(80, 40, gray(128));
    let grid = fill(&image, 40, 20);
    let first = grid.lines().next().unwrap()[0];
    assert!(grid.lines().flatten().all(|&cell| cell == first));
}

#[test]
fn cells_keep_the_color_of_the_image() {
    for color in [[170, 0, 70], [40, 60, 50], [245, 225, 215]] {
        let [red, green, blue] = color;
        let image = RgbaImage::from_pixel(8, 8, Rgba([red, green, blue, 255]));
        let grid = fill(&image, 8, 4);
        assert!(grid.lines().flatten().all(|cell| cell.color() == color));
    }
}

#[test]
fn the_densest_glyph_fills_most_of_its_cell() {
    let ink: u32 = font::bitmap('@')
        .iter()
        .map(|&alpha| u32::from(alpha))
        .sum();
    let full = 255 * font::CELL_WIDTH * font::CELL_HEIGHT;
    assert!(ink * 5 >= full * 3, "{ink} of {full}");
}

#[test]
fn a_charset_limits_the_glyphs_to_printable_ascii() {
    for (charset, allowed) in [
        ("minimal", " .:*@"),
        ("blocks", " #%@"),
        ("standard", ""),
        ("detailed", ""),
    ] {
        let grid = themed(&colorful(), &format!("[ascii]\ncharset = \"{charset}\""));
        let used = glyphs(&grid);
        assert!(used.chars().all(|glyph| matches!(glyph, ' '..='~')));
        assert!(
            allowed.is_empty() || used.chars().all(|glyph| allowed.contains(glyph)),
            "{charset}: {used}"
        );
    }
}

#[test]
fn own_characters_are_used_from_dark_to_bright() {
    let theme = "[ascii]\ncustom_chars = \"abc\"";
    for (value, glyph) in [(0, 'a'), (80, 'b'), (255, 'c')] {
        let grid = themed(&RgbaImage::from_pixel(8, 8, gray(value)), theme);
        assert!(glyphs(&grid).chars().all(|used| used == glyph), "{value}");
    }
    let grid = themed(&colorful(), "[ascii]\ncustom_chars = \"x\"");
    assert!(glyphs(&grid).chars().all(|used| used == 'x'));
}

#[test]
fn inverting_swaps_blank_and_dense() {
    for (value, glyph) in [(0, '@'), (255, ' ')] {
        let image = RgbaImage::from_pixel(8, 8, gray(value));
        let grid = themed(&image, "[ascii]\ninvert = true");
        assert!(glyphs(&grid).chars().all(|used| used == glyph));
    }
}

#[test]
fn areas_darker_than_the_cutoff_are_blank() {
    let image = RgbaImage::from_pixel(8, 8, gray(100));
    for (cutoff, is_blank) in [(0, false), (39, false), (40, true), (100, true)] {
        for invert in [false, true] {
            let theme = format!("[ascii]\ninvert = {invert}\n[color]\ndark_cutoff = {cutoff}");
            let used = glyphs(&themed(&image, &theme));
            assert_eq!(used.trim().is_empty(), is_blank, "{theme}");
        }
    }
}

#[test]
fn the_color_mode_decides_the_color_of_every_cell() {
    let gray = themed(&colorful(), "[color]\nmode = \"grayscale\"");
    assert!(gray.lines().flatten().all(|cell| {
        let [red, green, blue] = cell.color();
        red == green && green == blue
    }));
    let mono = themed(&colorful(), "[color]\nmode = \"mono\"\ntint = \"#102030\"");
    assert!(
        mono.lines()
            .flatten()
            .all(|cell| cell.color() == [16, 32, 48])
    );
    assert_eq!(glyphs(&gray), glyphs(&mono));
}
