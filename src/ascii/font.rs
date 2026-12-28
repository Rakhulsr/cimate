pub const CELL_WIDTH: u32 = 4;
pub const CELL_HEIGHT: u32 = 8;

const GLYPH_BYTES: usize = (CELL_WIDTH * CELL_HEIGHT) as usize;

// JetBrains Mono Bold, thickened to fill the cell; license in OFL.txt.
static BITMAPS: &[u8; 95 * GLYPH_BYTES] = include_bytes!("font.bin");

pub fn bitmap(glyph: char) -> &'static [u8] {
    let index = match glyph {
        ' '..='~' => glyph as usize - ' ' as usize,
        _ => 0,
    };
    &BITMAPS[index * GLYPH_BYTES..][..GLYPH_BYTES]
}
