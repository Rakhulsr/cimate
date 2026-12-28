mod glitch;
mod matrix;
mod reveal;
mod wave;

use std::time::Duration;

use fastrand::Rng;

use crate::{ascii::AsciiGrid, color::Rgb};

pub const EFFECT_GLYPHS: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ<>*+=:_";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Matrix,
    Wave,
    Glitch,
    Reveal,
}

#[derive(Clone, Copy, Debug)]
pub struct EffectOptions {
    pub effect: Effect,
    pub seed: u64,
    pub accent: Rgb,
    pub background: Rgb,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimedGrid {
    pub grid: AsciiGrid,
    pub delay: Duration,
}

struct Moment {
    base: usize,
    start: Duration,
    delay: Duration,
}

pub struct Animation {
    bases: Vec<AsciiGrid>,
    moments: Vec<Moment>,
    total: Duration,
    options: Option<EffectOptions>,
}

impl Animation {
    pub fn from_still(
        grid: AsciiGrid,
        fps: u32,
        duration: Duration,
        options: EffectOptions,
    ) -> Self {
        let fps = f64::from(fps.max(1));
        let count = (duration.as_secs_f64() * fps).round().max(1.0) as u32;
        let at = |index: u32| Duration::from_secs_f64(f64::from(index) / fps);
        let moments = (0..count)
            .map(|index| Moment {
                base: 0,
                start: at(index),
                delay: at(index + 1) - at(index),
            })
            .collect();
        Self {
            bases: vec![grid],
            moments,
            total: at(count),
            options: Some(options),
        }
    }

    pub fn from_frames(frames: Vec<TimedGrid>, options: Option<EffectOptions>) -> Self {
        let mut total = Duration::ZERO;
        let mut bases = Vec::with_capacity(frames.len());
        let mut moments = Vec::with_capacity(frames.len());
        for (base, frame) in frames.into_iter().enumerate() {
            moments.push(Moment {
                base,
                start: total,
                delay: frame.delay,
            });
            total += frame.delay;
            bases.push(frame.grid);
        }
        Self {
            bases,
            moments,
            total,
            options,
        }
    }

    pub fn len(&self) -> usize {
        self.moments.len()
    }

    pub fn is_empty(&self) -> bool {
        self.moments.is_empty()
    }

    pub fn first_grid(&self) -> Option<&AsciiGrid> {
        self.bases.first()
    }

    pub fn frame(&self, index: usize) -> Option<TimedGrid> {
        let moment = self.moments.get(index)?;
        let base = self.bases.get(moment.base)?;
        let grid = match self.options {
            None => base.clone(),
            Some(options) => {
                let scene = Scene {
                    options,
                    seconds: moment.start.as_secs_f32(),
                    total: self.total.as_secs_f32().max(f32::EPSILON),
                };
                match options.effect {
                    Effect::Matrix => matrix::apply(base, &scene),
                    Effect::Wave => wave::apply(base, &scene),
                    Effect::Glitch => glitch::apply(base, &scene),
                    Effect::Reveal => reveal::apply(base, &scene),
                }
            }
        };
        Some(TimedGrid {
            grid,
            delay: moment.delay,
        })
    }
}

struct Scene {
    options: EffectOptions,
    seconds: f32,
    total: f32,
}

impl Scene {
    fn phase(&self) -> f32 {
        self.seconds / self.total
    }

    fn whole_cycles(&self, per_second: f32) -> f32 {
        (per_second * self.total).round().max(1.0)
    }

    fn step(&self, per_second: f32) -> u64 {
        (self.seconds * per_second) as u64
    }

    fn rng(&self, salts: &[u64]) -> Rng {
        let seed = salts.iter().fold(self.options.seed, |state, salt| {
            (state ^ salt)
                .wrapping_add(0x9E37_79B9_7F4A_7C15)
                .wrapping_mul(0xBF58_476D_1CE4_E5B9)
                .rotate_left(29)
        });
        Rng::with_seed(seed)
    }
}

fn random_glyph(rng: &mut Rng) -> char {
    let glyphs = EFFECT_GLYPHS.as_bytes();
    char::from(glyphs[rng.usize(..glyphs.len())])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ascii::Cell;

    const EFFECTS: [Effect; 4] = [Effect::Matrix, Effect::Wave, Effect::Glitch, Effect::Reveal];

    fn grid() -> AsciiGrid {
        AsciiGrid::from_fn(40, 20, |column, row| Cell {
            glyph: if (column + row) % 3 == 0 { ' ' } else { '#' },
            color: [column as u8 * 5, row as u8 * 10, 128],
        })
    }

    fn options(effect: Effect) -> EffectOptions {
        EffectOptions {
            effect,
            seed: 7,
            accent: [0, 255, 70],
            background: [0; 3],
        }
    }

    fn still(effect: Effect) -> Animation {
        Animation::from_still(grid(), 10, Duration::from_secs(2), options(effect))
    }

    #[test]
    fn still_frames_cover_the_exact_duration() {
        for fps in [10, 24, 30, 60] {
            let animation =
                Animation::from_still(grid(), fps, Duration::from_secs(2), options(Effect::Wave));
            assert_eq!(animation.len(), fps as usize * 2);
            let total: Duration = (0..animation.len())
                .map(|index| animation.frame(index).unwrap().delay)
                .sum();
            assert_eq!(total, Duration::from_secs(2));
        }
    }

    #[test]
    fn effects_are_deterministic_animated_and_keep_dimensions() {
        for effect in EFFECTS {
            let (first, second) = (still(effect), still(effect));
            let frames: Vec<_> = (0..first.len()).filter_map(|i| first.frame(i)).collect();
            assert_eq!(frames.len(), 20);
            assert!(frames.windows(2).any(|pair| pair[0].grid != pair[1].grid));
            for (index, frame) in frames.iter().enumerate() {
                assert_eq!(Some(frame), second.frame(index).as_ref(), "{effect:?}");
                assert_eq!((frame.grid.columns(), frame.grid.rows()), (40, 20));
            }
        }
    }

    #[test]
    fn effects_only_use_known_glyphs() {
        for effect in EFFECTS {
            let animation = still(effect);
            for index in 0..animation.len() {
                let frame = animation.frame(index).unwrap();
                assert!(
                    frame.grid.lines().flatten().all(|cell| " #".contains(cell.glyph)
                        || EFFECT_GLYPHS.contains(cell.glyph)),
                    "{effect:?}"
                );
            }
        }
    }

    #[test]
    fn reveal_starts_hidden_and_ends_complete() {
        let animation = still(Effect::Reveal);
        let visible = |index| {
            let frame = animation.frame(index).unwrap();
            frame
                .grid
                .lines()
                .flatten()
                .filter(|c| c.glyph == '#')
                .count()
        };
        assert_eq!(visible(0), 0);
        assert_eq!(animation.frame(19).unwrap().grid, grid());
    }

    #[test]
    fn frames_without_effect_pass_through() {
        let source = vec![
            TimedGrid {
                grid: grid(),
                delay: Duration::from_millis(50),
            },
            TimedGrid {
                grid: grid(),
                delay: Duration::from_millis(120),
            },
        ];
        let animation = Animation::from_frames(source.clone(), None);
        let frames: Vec<_> = (0..animation.len())
            .filter_map(|index| animation.frame(index))
            .collect();
        assert_eq!(frames, source);
        assert!(animation.frame(2).is_none());
    }
}
