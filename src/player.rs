mod film;

use std::{
    env, error,
    ffi::OsString,
    fs,
    fs::File,
    io::{self, Read, Seek, Write},
    iter, mem,
    os::fd::AsFd,
    path::{Path, PathBuf},
    process::{self, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use rustix::{
    fs::{FlockOperation, flock},
    io::Errno,
    process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal, setsid},
};

use crate::{
    Error, Result, commands,
    config::{Config, source::Directories, watch::Watch},
    decoder::{self, Frame, Moving, Source},
    file::digest,
    terminal::{
        ghostty::{self, motion::Motion},
        kitty::kitties::Kitties,
    },
    wallpaper::{self, Encoding, data_directory},
};
use film::{Film, Found, Identity, Recorder, Shelf};

const BACKGROUND_PROCESS: &str = "CIMATE_PLAYER";
const MOVING: &str = "moving";
const STILL: &str = "still";
const DRAWN_WITH: &str = "CIMATE_DRAWN_WITH";

pub fn is_background_process() -> bool {
    env::var_os(BACKGROUND_PROCESS).is_some()
}

pub fn launch(
    image_path: &Path,
    drawn_with: Option<&Config>,
    moves: bool,
    kitty: Option<&Path>,
) -> Result<()> {
    let address = kitty.map(|kitty| {
        let mut address = OsString::from("unix:");
        address.push(kitty);
        address
    });
    let log_path = data_directory()?.join("player.log");
    let log_error = |source| Error::access(&log_path, source);
    let log = File::create(&log_path).map_err(log_error)?;
    let mut player = env::current_exe()
        .and_then(|program| {
            Command::new(program)
                .arg("convert")
                .arg(image_path)
                .env(BACKGROUND_PROCESS, if moves { MOVING } else { STILL })
                .env(
                    DRAWN_WITH,
                    drawn_with.map_or_else(String::new, |config| digest(config).to_string()),
                )
                .env("KITTY_LISTEN_ON", address.unwrap_or_default())
                .current_dir("/")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(log)
                .spawn()
        })
        .map_err(Error::Launch)?;
    let mut announcement = Vec::new();
    if let Some(output) = player.stdout.take() {
        output
            .take(1)
            .read_to_end(&mut announcement)
            .map_err(Error::Launch)?;
    }
    if announcement.is_empty() {
        player.wait().map_err(Error::Launch)?;
        let reason = fs::read_to_string(&log_path).map_err(log_error)?;
        return Err(Error::Player {
            reason: reason.trim().to_owned(),
        });
    }
    Ok(())
}

pub fn stop() -> Result<()> {
    let _turn = Turn::take()?;
    Shelf::open()?.discard_unfinished();
    Ok(())
}

pub fn is_running() -> Result<bool> {
    let path = Turn::path()?;
    let is_held = match File::open(&path) {
        Ok(lock) => is_free(&lock).map(|is_free| !is_free),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    };
    is_held.map_err(|source| Error::access(&path, source))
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
    // A command that finds this process running relies on it, so this lock goes before the other.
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

enum Streamed {
    Interrupted,
    Recorded(Film),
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
        // The command that started this process holds the lock until it hears from it.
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

    fn animate(&mut self, shelf: &Shelf, config: &Config) -> Result<bool> {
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

fn report(error: &Error) {
    let reasons: Vec<String> =
        iter::successors(Some(error as &dyn error::Error), |reason| reason.source())
            .map(ToString::to_string)
            .collect();
    let _ = writeln!(io::stderr(), "{}", reasons.join(": "));
}

fn next_due(due: Instant, delay: Duration, now: Instant) -> Instant {
    (due + delay).max(now)
}

struct Paced {
    source: Moving,
    interval: Duration,
}

impl Paced {
    fn next(&mut self) -> Result<Option<Frame>> {
        let Some(mut frame) = self.source.next()? else {
            return Ok(None);
        };
        while frame.delay < self.interval {
            match self.source.next()? {
                Some(skipped) => frame.delay += skipped.delay,
                None => frame.delay = self.interval,
            }
        }
        Ok(Some(frame))
    }
}

struct Turn {
    _lock: File,
}

impl Turn {
    const PATIENCE: Duration = Duration::from_secs(5);

    fn path() -> Result<PathBuf> {
        Ok(data_directory()?.join("player.pid"))
    }

    fn take() -> Result<Self> {
        let path = Self::path()?;
        Self::take_at(&path).map_err(|source| Error::access(&path, source))
    }

    fn take_at(path: &Path) -> io::Result<Self> {
        path.parent().map_or(Ok(()), fs::create_dir_all)?;
        let mut lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        let start = Instant::now();
        while !is_free(&lock)? {
            if start.elapsed() > Self::PATIENCE {
                return Err(io::ErrorKind::TimedOut.into());
            }
            if let Some(holder) = read_holder(&mut lock)? {
                end_holder(&mut lock, holder)?;
            }
            thread::sleep(Duration::from_millis(5));
        }
        lock.set_len(0)?;
        lock.rewind()?;
        write!(lock, "{}", process::id())?;
        Ok(Self { _lock: lock })
    }
}

fn is_free(lock: &File) -> io::Result<bool> {
    match flock(lock, FlockOperation::NonBlockingLockExclusive) {
        Ok(()) => Ok(true),
        Err(Errno::WOULDBLOCK | Errno::INTR) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

fn read_holder(lock: &mut File) -> io::Result<Option<Pid>> {
    let mut text = String::new();
    lock.rewind()?;
    lock.read_to_string(&mut text)?;
    Ok(text.parse().ok().and_then(Pid::from_raw))
}

fn end_holder(lock: &mut File, holder: Pid) -> io::Result<()> {
    let process = match pidfd_open(holder, PidfdFlags::empty()) {
        Ok(process) => process,
        Err(Errno::SRCH) => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    let still_holds = !is_free(lock)? && read_holder(lock)? == Some(holder);
    if still_holds {
        match pidfd_send_signal(process, Signal::KILL) {
            Ok(()) | Err(Errno::SRCH) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::vec::IntoIter;

    use image::RgbaImage;

    use super::*;
    use crate::decoder::Round;

    fn frame(red: u8, milliseconds: u64) -> Result<Frame> {
        Ok(Frame {
            image: RgbaImage::from_pixel(1, 1, image::Rgba([red, 0, 0, 255])),
            delay: Duration::from_millis(milliseconds),
        })
    }

    #[test]
    fn drawing_time_does_not_slow_the_animation_and_late_frames_are_not_chased() {
        let start = Instant::now();
        let after = |milliseconds| start + Duration::from_millis(milliseconds);
        let delay = Duration::from_millis(50);
        assert_eq!(next_due(start, delay, after(20)), after(50));
        assert_eq!(next_due(start, delay, after(3_600_000)), after(3_600_000));
    }

    struct Script(IntoIter<Result<Frame>>);

    impl Round for Script {
        fn next(&mut self) -> Result<Option<Frame>> {
            self.0.next().transpose()
        }

        fn restart(&mut self) -> Result<()> {
            Ok(())
        }
    }

    fn paced(frames: Vec<Result<Frame>>) -> Paced {
        Paced {
            source: Box::new(Script(frames.into_iter())),
            interval: Duration::from_millis(66),
        }
    }

    fn shown(frames: Vec<Result<Frame>>) -> Vec<(u8, u128)> {
        let mut frames = paced(frames);
        iter::from_fn(|| frames.next().unwrap())
            .map(|frame| (frame.image.get_pixel(0, 0)[0], frame.delay.as_millis()))
            .collect()
    }

    #[test]
    fn frames_too_fast_to_show_are_skipped_without_changing_the_speed() {
        let fast = (0..8).map(|index| frame(index, 20)).collect();
        assert_eq!(shown(fast), [(0, 80), (4, 80)]);
        let slow = vec![frame(1, 100), frame(2, 700)];
        assert_eq!(shown(slow), [(1, 100), (2, 700)]);
    }

    #[test]
    fn the_last_frame_of_a_round_is_not_shown_shorter_than_the_others() {
        let frames = (0..5).map(|index| frame(index, 20)).collect();
        assert_eq!(shown(frames), [(0, 80), (4, 66)]);
    }

    #[test]
    fn damage_in_a_skipped_frame_is_not_hidden() {
        let frames = vec![frame(1, 20), Err(Error::NoKittySocket), frame(2, 100)];
        assert!(matches!(paced(frames).next(), Err(Error::NoKittySocket)));
    }

    #[test]
    fn a_leftover_file_without_a_player_blocks_nobody() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("nested/player.pid");
        for leftover in ["", "1", "-5", "not a number", "99999999999999"] {
            drop(Turn::take_at(&path).unwrap());
            fs::write(&path, leftover).unwrap();
            let turn = Turn::take_at(&path).unwrap();
            assert_eq!(
                fs::read_to_string(&path).unwrap(),
                process::id().to_string()
            );
            drop(turn);
        }
    }
}
