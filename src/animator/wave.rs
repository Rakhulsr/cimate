use std::f32::consts::TAU;

use super::Scene;
use crate::{
    ascii::{AsciiGrid, Cell},
    color::mix,
};

pub(super) fn apply(base: &AsciiGrid, scene: &Scene) -> AsciiGrid {
    let amplitude = (base.columns() as f32 / 50.0).max(1.0);
    let wavelength = (base.rows() as f32 / 2.0).max(4.0);
    let travel = scene.phase() * scene.whole_cycles(0.5);

    AsciiGrid::from_fn(base.columns(), base.rows(), |column, row| {
        let swing = (TAU * (row as f32 / wavelength + travel)).sin();
        let shift = (swing * amplitude).round() as i64;
        let cell = u32::try_from(i64::from(column) - shift)
            .ok()
            .and_then(|column| base.get(column, row))
            .unwrap_or(Cell::BLANK);
        Cell {
            color: mix(scene.options.background, cell.color, 0.8 + 0.2 * swing),
            ..cell
        }
    })
}
