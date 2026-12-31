use super::{
    Player,
    film::{Film, Found, Identity, Recorder, Shelf},
    pace::Paced,
};
use crate::{
    Result,
    config::Config,
    decoder::{self, Frame, Moving, Source},
    wallpaper::{self, Encoding},
};

enum Streamed {
    Interrupted,
    Recorded(Film),
}

impl Player<'_> {
    pub(super) fn animate(&mut self, shelf: &Shelf, config: &Config) -> Result<bool> {
        let mut found = self.find(shelf, config);
        loop {
            let recorder = match found {
                Found::TooLarge => None,
                Found::Nothing => self.record(shelf, config),
                Found::Film(film) => {
                    if self.replay(film)? {
                        return Ok(true);
                    }
                    self.record(shelf, config)
                }
            };
            let Source::Moving(source) = decoder::open(self.path, config)? else {
                return Ok(false);
            };
            found = match self.stream(source, config, recorder)? {
                Streamed::Interrupted => return Ok(true),
                Streamed::Recorded(film) => Found::Film(film),
            };
        }
    }

    fn find(&self, shelf: &Shelf, config: &Config) -> Found {
        self.identity(config)
            .map_or(Found::Nothing, |identity| shelf.find(identity))
    }

    fn record(&self, shelf: &Shelf, config: &Config) -> Option<Recorder> {
        shelf.record(self.identity(config)?).ok()
    }

    fn identity(&self, config: &Config) -> Option<Identity> {
        Identity::of(self.path, config).ok()
    }

    fn stream(
        &mut self,
        source: Moving,
        config: &Config,
        mut recorder: Option<Recorder>,
    ) -> Result<Streamed> {
        let mut frames = Paced {
            source,
            interval: config.frame_rate.interval(),
        };
        let mut shown = None;
        loop {
            while let Some(Frame { image, delay }) = frames.next()? {
                let grid = wallpaper::arrange(&image, config);
                drop(image);
                if shown.as_ref() != Some(&grid) {
                    let canvas = wallpaper::draw(&grid, config);
                    let encoding = match recorder {
                        Some(_) => Encoding::Small,
                        None => Encoding::Quick,
                    };
                    let png = wallpaper::encode(&canvas, encoding)?;
                    self.show(&png)?;
                    recorder = recorder.and_then(|recorder| recorder.add(png, delay));
                    shown = Some(grid);
                } else if let Some(recorder) = &mut recorder {
                    recorder.prolong(delay);
                }
                if self.wait(delay)? || !self.has_viewers() {
                    return Ok(Streamed::Interrupted);
                }
            }
            if let Some(recorder) = recorder.take()
                && self.identity(config) == Some(recorder.identity())
                && let Ok(film) = recorder.finish()
            {
                return Ok(Streamed::Recorded(film));
            }
            frames.source.restart()?;
        }
    }

    fn replay(&mut self, mut film: Film) -> Result<bool> {
        let mut png = Vec::new();
        let mut is_shown = false;
        loop {
            match film.next(&mut png) {
                Ok(Some(delay)) => {
                    if !is_shown || film.frames() > 1 {
                        self.show(&png)?;
                        is_shown = true;
                    }
                    if self.wait(delay)? || !self.has_viewers() {
                        return Ok(true);
                    }
                }
                Ok(None) if film.rewind().is_ok() => {}
                _ => return Ok(false),
            }
        }
    }
}
