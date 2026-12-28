use super::{Scene, random_glyph};
use crate::{
    ascii::{AsciiGrid, Cell},
    color::mix,
};

const FLICKER_RATE: f32 = 8.0;

struct Rain {
    head: f32,
    spacing: f32,
    trail: f32,
}

impl Rain {
    fn new(scene: &Scene, column: u32) -> Self {
        let mut rng = scene.rng(&[u64::from(column)]);
        let trail = 8.0 + rng.f32() * 18.0;
        let spacing = trail + 6.0 + rng.f32() * 34.0;
        let rows_per_second = 10.0 + rng.f32() * 14.0;
        let cycles = scene.whole_cycles(rows_per_second / spacing);
        Self {
            head: (rng.f32() + scene.phase() * cycles) * spacing,
            spacing,
            trail,
        }
    }

    fn distance(&self, row: u32) -> f32 {
        (self.head - row as f32).rem_euclid(self.spacing)
    }
}

pub(super) fn apply(base: &AsciiGrid, scene: &Scene) -> AsciiGrid {
    let columns: Vec<Rain> = (0..base.columns())
        .map(|column| Rain::new(scene, column))
        .collect();
    let step = scene.step(FLICKER_RATE);
    let background = scene.options.background;
    let accent = scene.options.accent;

    AsciiGrid::from_fn(base.columns(), base.rows(), |column, row| {
        let cell = base.get(column, row).unwrap_or(Cell::BLANK);
        let rain = &columns[column as usize];
        let distance = rain.distance(row);
        if distance >= rain.trail {
            return Cell {
                color: mix(background, cell.color, 0.45),
                ..cell
            };
        }

        let mut rng = scene.rng(&[u64::from(column), u64::from(row), step]);
        if distance < 1.0 {
            return Cell {
                glyph: random_glyph(&mut rng),
                color: mix(accent, [255; 3], 0.6),
            };
        }
        let strength = 1.0 - distance / rain.trail;
        if cell.glyph == ' ' {
            return Cell {
                glyph: random_glyph(&mut rng),
                color: mix(background, accent, strength * 0.45),
            };
        }
        let glyph = if rng.f32() < 0.2 {
            random_glyph(&mut rng)
        } else {
            cell.glyph
        };
        let tinted = mix(cell.color, accent, strength * 0.5);
        Cell {
            glyph,
            color: mix(background, tinted, 0.45 + strength * 0.55),
        }
    })
}
