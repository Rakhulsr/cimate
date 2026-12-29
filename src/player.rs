mod film;

use std::{
    env, fs,
    fs::File,
    io::{self, Read, Seek, Write},
    path::Path,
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
    Error, Result,
    config::Config,
    decoder::{self, Frame, Moving, Source},
    terminal::kitty::kitties::Kitties,
    wallpaper::{self, Encoding, Size, data_directory},
};
use film::{Film, Found, Identity, Recorder, Shelf};

const BACKGROUND_PROCESS: &str = "CIMATE_PLAYER";

pub fn is_background_process() -> bool {
    env::var_os(BACKGROUND_PROCESS).is_some()
}

pub fn launch(image_path: &Path) -> Result<()> {
    let log_path = data_directory()?.join("player.log");
    let log_error = |source| Error::access(&log_path, source);
    let log = File::create(&log_path).map_err(log_error)?;
    let mut player = env::current_exe()
        .and_then(|program| {
            Command::new(program)
                .arg("convert")
                .arg(image_path)
                .env(BACKGROUND_PROCESS, "1")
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

pub fn play(path: &Path, config: &Config) -> Result<()> {
    let _ = setsid();
    let _turn = Turn::take()?;
    Player {
        path,
        config,
        size: config.size.while_moving(),
        kitties: Kitties::meet()?,
        due: Instant::now(),
        is_announced: false,
    }
    .run()
}

struct Player<'a> {
    path: &'a Path,
    config: &'a Config,
    size: Size,
    kitties: Kitties,
    due: Instant,
    is_announced: bool,
}

impl Player<'_> {
    fn run(&mut self) -> Result<()> {
        let shelf = Shelf::open()?;
        let mut found = self.find(&shelf);
        loop {
            self.wait_for_company()?;
            let recorder = match found {
                Found::TooLarge => None,
                Found::Nothing => self.record(&shelf),
                Found::Film(film) => {
                    self.replay(film)?;
                    self.record(&shelf)
                }
            };
            let source = decoder::open(
                self.path,
                self.size.visible_detail(),
                self.config.frame_rate,
            )?;
            let Source::Moving(source) = source else {
                return Ok(());
            };
            found = match self.stream(source, recorder)? {
                Some(film) => Found::Film(film),
                None => self.find(&shelf),
            };
        }
    }

    fn find(&self, shelf: &Shelf) -> Found {
        self.identity()
            .map_or(Found::Nothing, |identity| shelf.find(identity))
    }

    fn record(&self, shelf: &Shelf) -> Option<Recorder> {
        shelf.record(self.identity()?).ok()
    }

    fn identity(&self) -> Option<Identity> {
        let look = (self.size, self.config.brightness, self.config.frame_rate);
        Identity::of(self.path, look).ok()
    }

    fn stream(&mut self, source: Moving, mut recorder: Option<Recorder>) -> Result<Option<Film>> {
        let mut frames = Paced {
            source,
            interval: self.config.frame_rate.interval(),
        };
        let mut shown = None;
        loop {
            while let Some(Frame { image, delay }) = frames.next()? {
                let grid = wallpaper::arrange(&image, self.size);
                drop(image);
                if shown.as_ref() != Some(&grid) {
                    let canvas = wallpaper::draw(&grid, self.size, self.config.brightness);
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
                self.wait(delay)?;
                if self.kitties.is_empty() {
                    return Ok(None);
                }
            }
            if let Some(recorder) = recorder.take()
                && self.identity() == Some(recorder.identity())
                && let Ok(film) = recorder.finish()
            {
                return Ok(Some(film));
            }
            frames.source.restart()?;
        }
    }

    fn replay(&mut self, mut film: Film) -> Result<()> {
        let mut png = Vec::new();
        let mut is_shown = false;
        loop {
            match film.next(&mut png) {
                Ok(Some(delay)) => {
                    if !is_shown || film.frames() > 1 {
                        self.show(&png)?;
                        is_shown = true;
                    }
                    self.wait(delay)?;
                    self.wait_for_company()?;
                }
                Ok(None) if film.rewind().is_ok() => {}
                _ => return Ok(()),
            }
        }
    }

    fn show(&mut self, png: &[u8]) -> Result<()> {
        self.kitties.show(png)?;
        if !self.is_announced {
            self.kitties.wait_for_own_answer()?;
            let _ = io::stdout().write_all(b"\n");
            self.is_announced = true;
        }
        Ok(())
    }

    fn wait(&mut self, delay: Duration) -> Result<()> {
        self.due = next_due(self.due, delay, Instant::now());
        self.kitties.serve_until(self.due)
    }

    fn wait_for_company(&mut self) -> Result<()> {
        if self.kitties.is_empty() {
            self.kitties.wait_for_company()?;
            self.due = Instant::now();
        }
        Ok(())
    }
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

    fn take() -> Result<Self> {
        let directory = data_directory()?;
        let path = directory.join("player.pid");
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
    use std::{iter, vec::IntoIter};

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
