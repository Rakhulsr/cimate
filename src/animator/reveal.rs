use super::Scene;
use crate::ascii::{AsciiGrid, Cell};

const TYPING_SHARE: f32 = 0.7;
const CURSOR: char = '_';

pub(super) fn apply(base: &AsciiGrid, scene: &Scene) -> AsciiGrid {
    let progress = scene.phase() / TYPING_SHARE;
    if progress >= 1.0 {
        return base.clone();
    }
    let total = u64::from(base.columns()) * u64::from(base.rows());
    let cursor = (total as f32 * progress) as u64;

    AsciiGrid::from_fn(base.columns(), base.rows(), |column, row| {
        let index = u64::from(row) * u64::from(base.columns()) + u64::from(column);
        match index.cmp(&cursor) {
            std::cmp::Ordering::Less => base.get(column, row).unwrap_or(Cell::BLANK),
            std::cmp::Ordering::Equal => Cell {
                glyph: CURSOR,
                color: scene.options.accent,
            },
            std::cmp::Ordering::Greater => Cell::BLANK,
        }
    })
}
