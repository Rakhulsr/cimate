mod film;
mod launch;
mod pace;
mod playback;
mod turn;

use std::{
    env, error, fs,
    fs::File,
    io::{self, Write},
    iter, mem,
    os::fd::AsFd,
    path::Path,
    time::{Duration, Instant},
};

use rustix::process::setsid;

use crate::{
    Error, Result, commands,
    config::{Config, source::Directories, watch::Watch},
    decoder,
    file::digest,
    terminal::{
        ghostty::{self, motion::Motion},
        kitty::kitties::Kitties,
    },
    wallpaper,
};
use film::Shelf;
pub use film::cache_directory;
use launch::{BACKGROUND_PROCESS, DRAWN_WITH, MOVING};
pub use launch::{is_background_process, launch};
use pace::next_due;
use turn::Turn;
pub use turn::{is_running, running};

pub fn stop() -> Result<()> {
    let _turn = Turn::take()?;
    Shelf::open()?.discard_unfinished();
    Ok(())
}

pub fn play(path: &Path, directories: &Directories) -> Result<()> {
    let _ = setsid();
    let turn = Turn::take()?;
    let watch = Watch::new(directories.config_paths())
        .map_err(|source| Error::access(&directories.user_config(), source))?;
    let mut shown = env::var(DRAWN_WITH).ok().and_then(|text| text.parse().ok());
    let mut moving = None;
    if env::var_os(BACKGROUND_PROCESS).is_some_and(|kind| kind == *MOVING) {
        match Config::load(directories) {
            Ok(config) => moving = Some(config.while_moving()),
            Err(_) => shown = None,
        }
    }
    let mut player = Player {
        path,
        directories,
        watch,
        kitties: match Kitties::own_address() {
            Err(_) if ghostty::is_set_up()? => Kitties::expect()?,
            _ => Kitties::meet()?,
        },
        motion: Motion::default(),
        moving,
        shown,
        is_checked: false,
        has_failed: false,
        due: Instant::now(),
        is_announced: false,
    };
    let ended = player.run();
    let _ = ghostty::end_motion();
    let command = ended?;
    drop(turn);
    drop(command);
    Ok(())
}

struct Player<'a> {
    path: &'a Path,
    directories: &'a Directories,
    watch: Watch,
    kitties: Kitties,
    motion: Motion,
    moving: Option<Config>,
    shown: Option<u64>,
    is_checked: bool,
    has_failed: bool,
    due: Instant,
    is_announced: bool,
}

impl Player<'_> {
    fn run(&mut self) -> Result<Option<File>> {
        self.motion.look_around()?;
        if self.moving.is_none() || !self.has_viewers() {
            self.announce();
            self.is_checked = true;
            self.apply();
        }
        let shelf = Shelf::open()?;
        loop {
            if let Some(command) = self.leave()? {
                return Ok(Some(command));
            }
            let config = match &self.moving {
                Some(config) if self.has_viewers() => config.clone(),
                _ => {
                    self.rest()?;
                    continue;
                }
            };
            match self.animate(&shelf, &config) {
                Ok(true) => {}
                Ok(false) if !self.is_announced => return Ok(None),
                Ok(false) => self.stop_moving(),
                Err(error) if self.has_failed => {
                    report(&error);
                    self.stop_moving();
                }
                Err(error) => return Err(error),
            }
        }
    }

    fn stop_moving(&mut self) {
        self.moving = None;
        self.shown = None;
        self.motion.forget_pending();
        if let Err(error) = ghostty::end_motion() {
            report(&error);
        }
    }

    fn leave(&mut self) -> Result<Option<File>> {
        self.motion.look_around()?;
        if self.has_company()? {
            return Ok(None);
        }
        if !self.is_announced {
            self.announce();
        }
        let command = commands::wait_for_other_commands()?;
        self.kitties.look_for_company();
        self.motion.look_around()?;
        self.due = Instant::now();
        Ok((!self.has_company()?).then_some(command))
    }

    fn has_viewers(&self) -> bool {
        !self.kitties.is_empty() || self.motion.has_viewers()
    }

    fn has_company(&self) -> Result<bool> {
        Ok(!self.kitties.is_empty() || ghostty::running()?.is_some())
    }

    fn rest(&mut self) -> Result<()> {
        if !self.kitties.is_empty() {
            self.kitties.serve_until_news(self.watch.as_fd())?;
        } else if let Some(ghostty) = ghostty::running()? {
            self.kitties
                .serve_until_company(&[self.watch.as_fd(), ghostty.as_fd()])?;
            self.due = Instant::now();
        }
        self.reload()?;
        Ok(())
    }

    fn show(&mut self, png: &[u8]) -> Result<()> {
        self.kitties.show(png)?;
        let is_shown = self.motion.show(png);
        self.accept_from_ghostty(is_shown);
        if !self.is_announced {
            self.kitties.wait_for_own_answer()?;
            self.announce();
        }
        Ok(())
    }

    fn accept_from_ghostty(&mut self, result: Result<()>) {
        if let Err(error) = result {
            report(&error);
            self.motion.give_up();
            let _ = ghostty::end_motion();
        }
    }

    fn announce(&mut self) {
        let _ = io::stdout().write_all(b"\n");
        self.is_announced = true;
    }

    fn wait(&mut self, delay: Duration) -> Result<bool> {
        self.due = next_due(self.due, delay, Instant::now());
        if !mem::replace(&mut self.is_checked, true) && self.apply() {
            return Ok(true);
        }
        loop {
            let watched: Vec<_> = iter::once(self.watch.as_fd())
                .chain(self.motion.viewers())
                .collect();
            let until = self.motion.due().map_or(self.due, |due| due.min(self.due));
            if !self.kitties.serve_until(until, &watched)? {
                let is_caught_up = self.motion.catch_up();
                self.accept_from_ghostty(is_caught_up);
                if until == self.due || !self.has_viewers() {
                    return Ok(false);
                }
                continue;
            }
            self.motion.look_around()?;
            if self.reload()? || !self.has_viewers() {
                return Ok(true);
            }
        }
    }

    fn reload(&mut self) -> Result<bool> {
        let is_saved = self
            .watch
            .has_save()
            .map_err(|source| Error::access(&self.directories.user_config(), source))?;
        Ok(is_saved && self.apply())
    }

    fn apply(&mut self) -> bool {
        let redrawn = self.redraw();
        self.has_failed = redrawn.is_err();
        redrawn.unwrap_or_else(|error| {
            report(&error);
            false
        })
    }

    fn redraw(&mut self) -> Result<bool> {
        let _turn = commands::wait_for_other_commands()?;
        let config = Config::load(self.directories)?;
        let look = digest(&config);
        if self.shown == Some(look) {
            return Ok(false);
        }
        let wallpaper = wallpaper::default_path()?;
        let source = decoder::open(self.path, &config.while_moving())?;
        let (picture, moves) = wallpaper::compose(source, self.path, &config)?;
        wallpaper::save(&picture, &wallpaper)?;
        let png = fs::read(&wallpaper).map_err(|source| Error::access(&wallpaper, source))?;
        self.kitties.keep(&png)?;
        self.motion.forget_pending();
        ghostty::show(&wallpaper)?;
        self.shown = Some(look);
        self.moving = moves.then(|| config.while_moving());
        Ok(true)
    }
}

pub(crate) fn report(error: &Error) {
    let reasons: Vec<String> =
        iter::successors(Some(error as &dyn error::Error), |reason| reason.source())
            .map(ToString::to_string)
            .collect();
    let _ = writeln!(io::stderr(), "{}", reasons.join(": "));
}
