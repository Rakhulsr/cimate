# cimate

Convert images to ASCII art, animations and wallpapers.

- **Input:** PNG, JPEG, WebP, BMP, TIFF, GIF, ICO, TGA, PNM, QOI. Only GIF is read as an animation.
- **Output:** terminal, `.txt`, `.png`, `.gif`, `.mp4`

## Install

```
cargo install --path .
```

Requires Rust 1.88 or newer. MP4 export also needs `ffmpeg` in `PATH`.

## Usage

The output format follows the file extension. Existing files are overwritten.

```
cimate convert photo.jpg
cimate convert photo.jpg -o art.txt --width 100
cimate convert photo.jpg -o art.png --charset dense

cimate animate photo.jpg -o art.gif --effect wave
cimate animate clip.gif -o ascii.gif

cimate wallpaper photo.jpg -o wall.png --size 4k --font-size 12
cimate wallpaper photo.jpg -o wall.mp4 --size 4k --effect matrix
cimate wallpaper clip.gif -o wall.mp4 --size 1440p --fit contain
```

Run `cimate <command> --help` for every option.

| Option | Values |
| :--- | :--- |
| `--charset` | `standard`, `dense`, `blocks` |
| `--custom-chars` | darkest to brightest, such as `" .:#"` |
| `--color` | `auto`, `always`, `never` |
| `--fg`, `--bg` | `#rrggbb` |
| `--font`, `--font-size` | font file, character height in pixels |
| `--effect` | `matrix`, `wave`, `glitch`, `reveal` |
| `--fps`, `--duration`, `--seed` | animation timing and randomness |
| `--size` | `1080p`, `1440p`, `4k`, `WIDTHxHEIGHT` |
| `--fit` | `cover`, `contain` |
| `--crf` | MP4 quality, `0` to `51`, lower is better |

A smaller `--font-size` shows more detail. For animated wallpapers, prefer MP4: GIF is limited to 256 colors and 50 FPS.

## Library

```rust
use std::path::Path;

use cimate::{
    ascii::{ColorMode, Converter, TERMINAL_CELL_ASPECT, charset::Charset, output},
    decoder::Source,
};

fn main() -> cimate::Result<()> {
    let path = Path::new("photo.jpg");
    let image = Source::open(path, [0, 0, 0])?.into_first_image(path)?;
    let converter = Converter {
        charset: Charset::standard(),
        color: ColorMode::Source,
    };
    let grid = converter.convert_to_width(&image, 80, TERMINAL_CELL_ASPECT);
    println!("{}", output::to_plain(&grid));
    Ok(())
}
```

## Font license

The bundled JetBrains Mono font is licensed under the [SIL Open Font License 1.1](assets/fonts/OFL.txt).
