use super::AsciiGrid;

const RESET: &str = "\x1b[0m";

pub fn to_plain(grid: &AsciiGrid) -> String {
    let mut text = String::new();
    for line in grid.lines() {
        let row: String = line.iter().map(|cell| cell.glyph).collect();
        text.push_str(row.trim_end_matches(' '));
        text.push('\n');
    }
    text
}

pub fn to_ansi(grid: &AsciiGrid) -> String {
    let mut text = String::new();
    for line in grid.lines() {
        let mut active = None;
        for cell in line {
            if cell.glyph != ' ' && active != Some(cell.color) {
                let [red, green, blue] = cell.color;
                text.push_str(&format!("\x1b[38;2;{red};{green};{blue}m"));
                active = Some(cell.color);
            }
            text.push(cell.glyph);
        }
        text.push_str(RESET);
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ascii::Cell;

    fn grid(glyphs: &str) -> AsciiGrid {
        let glyphs: Vec<char> = glyphs.chars().collect();
        AsciiGrid::from_fn(glyphs.len() as u32, 1, |column, _| Cell {
            glyph: glyphs[column as usize],
            color: [1, 2, 3],
        })
    }

    #[test]
    fn plain_text_drops_trailing_spaces() {
        assert_eq!(to_plain(&grid(" a  ")), " a\n");
    }

    #[test]
    fn ansi_emits_each_color_run_once() {
        assert_eq!(to_ansi(&grid("ab c")), "\x1b[38;2;1;2;3mab c\x1b[0m\n");
    }
}
