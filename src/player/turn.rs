use std::{
    fs::{self, File},
    io::{self, Read, Seek, Write},
    os::fd::OwnedFd,
    path::{Path, PathBuf},
    process, thread,
    time::{Duration, Instant},
};

use rustix::{
    event::{PollFd, PollFlags, poll},
    fs::{FlockOperation, flock},
    io::{Errno, retry_on_intr},
    process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal},
};

use crate::{Error, Result, wallpaper::data_directory};

pub fn is_running() -> Result<bool> {
    let path = Turn::path()?;
    let is_held = match File::open(&path) {
        Ok(lock) => is_free(&lock).map(|is_free| !is_free),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    };
    is_held.map_err(|source| Error::access(&path, source))
}

pub struct Running(OwnedFd);

impl Running {
    pub fn wait_for_end(&self) -> Result<()> {
        let mut end = [PollFd::new(&self.0, PollFlags::IN)];
        retry_on_intr(|| poll(&mut end, None))
            .map(drop)
            .map_err(|error| Error::Launch(error.into()))
    }
}

pub fn running() -> Result<Option<Running>> {
    if !is_running()? {
        return Ok(None);
    }
    let path = Turn::path()?;
    let holder = File::open(&path).and_then(|mut lock| read_holder(&mut lock));
    let holder = holder.map_err(|source| Error::access(&path, source))?;
    match holder.map(|holder| pidfd_open(holder, PidfdFlags::empty())) {
        None | Some(Err(Errno::SRCH)) => Ok(None),
        Some(process) => process
            .map(|process| Some(Running(process)))
            .map_err(|error| Error::Launch(error.into())),
    }
}

pub(super) struct Turn {
    _lock: File,
}

impl Turn {
    const PATIENCE: Duration = Duration::from_secs(5);

    fn path() -> Result<PathBuf> {
        Ok(data_directory()?.join("player.pid"))
    }

    pub(super) fn take() -> Result<Self> {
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
    use super::*;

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
