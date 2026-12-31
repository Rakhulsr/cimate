use std::{
    collections::VecDeque,
    env, fs,
    io::ErrorKind,
    os::fd::BorrowedFd,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use super::{
    config_directory, is_set_up,
    process::{self, Ghostty},
};
use crate::{Error, Result, file, file::digest};

const INTERVAL: Duration = Duration::from_millis(200);
const LOOKING_INTERVAL: Duration = Duration::from_secs(1);
// A busy Ghostty may load a frame only after the next ones were written.
const KEPT_FRAMES: usize = 5;

#[derive(Default)]
pub struct Motion {
    viewers: Vec<Ghostty>,
    looked: Option<Instant>,
    shown: Option<Instant>,
    pending: Option<Vec<u8>>,
    has_failed: bool,
    frames: VecDeque<PathBuf>,
}

impl Motion {
    pub fn has_viewers(&self) -> bool {
        !self.viewers.is_empty()
    }

    pub fn viewers(&self) -> impl Iterator<Item = BorrowedFd<'_>> {
        self.viewers.iter().map(Ghostty::handle)
    }

    pub fn look_around(&mut self) -> Result<()> {
        self.looked = Some(Instant::now());
        self.viewers = if !self.has_failed && is_set_up()? && directory().is_some() {
            process::all(&config_directory()?).map_err(Error::Ghostty)?
        } else {
            Vec::new()
        };
        Ok(())
    }

    pub fn show(&mut self, png: &[u8]) -> Result<()> {
        if self
            .looked
            .is_none_or(|looked| looked.elapsed() >= LOOKING_INTERVAL)
        {
            self.look_around()?;
        }
        self.pending = self.has_viewers().then(|| png.to_vec());
        self.catch_up()
    }

    pub fn due(&self) -> Option<Instant> {
        let due = self
            .shown
            .map_or_else(Instant::now, |shown| shown + INTERVAL);
        self.pending.as_ref().map(|_| due)
    }

    pub fn forget_pending(&mut self) {
        self.pending = None;
    }

    pub fn give_up(&mut self) {
        self.has_failed = true;
        self.pending = None;
        self.viewers.clear();
    }

    pub fn catch_up(&mut self) -> Result<()> {
        if self.due().is_none_or(|due| due > Instant::now()) {
            return Ok(());
        }
        let (Some(png), Some(directory)) = (self.pending.take(), directory()) else {
            return Ok(());
        };
        self.shown = Some(Instant::now());
        fs::create_dir_all(&directory).map_err(|source| Error::access(&directory, source))?;
        let frame = directory.join(format!("{:016x}.png", digest(&png)));
        for (path, content) in [
            (&frame, png.as_slice()),
            (&settings_file(&directory), settings(&frame).as_bytes()),
        ] {
            file::write(path, content).map_err(|source| Error::access(path, source))?;
        }
        self.frames.push_back(frame);
        if self.frames.len() > KEPT_FRAMES
            && let Some(oldest) = self.frames.pop_front()
            && !self.frames.contains(&oldest)
        {
            let _ = fs::remove_file(oldest);
        }
        for ghostty in &self.viewers {
            if ghostty.catches_reload() {
                ghostty.reload().map_err(Error::Ghostty)?;
            }
        }
        Ok(())
    }
}

pub fn end() -> Result<bool> {
    let Some(directory) = directory() else {
        return Ok(false);
    };
    match fs::remove_dir_all(&directory) {
        Ok(()) => Ok(true),
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            Ok(false)
        }
        Err(source) => Err(Error::access(&directory, source)),
    }
}

pub fn include() -> Option<String> {
    let settings = settings_file(&directory()?);
    Some(format!("config-file = ?{}\n", settings.display()))
}

fn directory() -> Option<PathBuf> {
    let runtime = PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?);
    (runtime.is_absolute() && runtime.is_dir()).then(|| runtime.join("cimate"))
}

fn settings_file(directory: &Path) -> PathBuf {
    directory.join("ghostty.conf")
}

fn settings(frame: &Path) -> String {
    format!(
        "background-image = {}\napp-notifications = no-config-reload\n",
        frame.display()
    )
}
