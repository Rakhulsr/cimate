use super::{Scene, random_glyph};
use crate::ascii::{AsciiGrid, Cell};

const STEPS_PER_SECOND: f32 = 10.0;
const ACTIVE_CHANCE: f32 = 0.4;
const CORRUPTION_CHANCE: f32 = 0.08;

struct Band {
    top: u32,
    bottom: u32,
    shift: i64,
}

pub(super) fn apply(base: &AsciiGrid, scene: &Scene) -> AsciiGrid {
    let step = scene.step(STEPS_PER_SECOND);
    let mut rng = scene.rng(&[step]);
    if rng.f32() >= ACTIVE_CHANCE {
        return base.clone();
    }

    let max_height = (base.rows() / 8).max(1);
    let max_shift = i64::from(base.columns() / 10).max(1);
    let bands: Vec<Band> = (0..rng.u32(2..=5))
        .map(|_| {
            let top = rng.u32(0..base.rows());
            Band {
                top,
                bottom: top + rng.u32(1..=max_height),
                shift: rng.i64(-max_shift..=max_shift),
            }
        })
        .collect();

    AsciiGrid::from_fn(base.columns(), base.rows(), |column, row| {
        let Some(band) = bands
            .iter()
            .find(|band| (band.top..band.bottom).contains(&row))
        else {
            return base.get(column, row).unwrap_or(Cell::BLANK);
        };
        let cell = u32::try_from(i64::from(column) - band.shift)
            .ok()
            .and_then(|column| base.get(column, row))
            .unwrap_or(Cell::BLANK);
        let [red, green, blue] = cell.color;
        let corrupted = cell.glyph != ' ' && rng.f32() < CORRUPTION_CHANCE;
        Cell {
            glyph: if corrupted {
                random_glyph(&mut rng)
            } else {
                cell.glyph
            },
            color: [blue, red, green],
        }
    })
}
