use std::{
    ffi::OsStr,
    fs, io, iter,
    mem::MaybeUninit,
    os::{
        fd::{AsFd, BorrowedFd, OwnedFd},
        unix::ffi::OsStrExt,
    },
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags},
    io::Errno,
};

const QUIET: Duration = Duration::from_millis(50);
const LONGEST_LINK_CHAIN: usize = 40;

pub struct Watch {
    events: OwnedFd,
    configs: Vec<PathBuf>,
    watched: Vec<(i32, PathBuf)>,
}

impl Watch {
    pub fn new(configs: impl IntoIterator<Item = PathBuf>) -> io::Result<Self> {
        let mut watch = Self {
            events: inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC)?,
            configs: configs.into_iter().collect(),
            watched: Vec::new(),
        };
        watch.look()?;
        Ok(watch)
    }

    pub fn has_save(&mut self) -> io::Result<bool> {
        if !self.read_news()? {
            return Ok(false);
        }
        let mut end = Instant::now() + QUIET;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(true);
            }
            let patience = Timespec::try_from(left).map_err(io::Error::other)?;
            let mut events = [PollFd::new(&self.events, PollFlags::IN)];
            match poll(&mut events, Some(&patience)) {
                Ok(_) | Err(Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
            if self.read_news()? {
                end = Instant::now() + QUIET;
            }
        }
    }

    fn read_news(&mut self) -> io::Result<bool> {
        let mut buffer = [MaybeUninit::uninit(); 4096];
        let mut news = inotify::Reader::new(&self.events, &mut buffer);
        let mut is_about_config = false;
        loop {
            match news.next() {
                Ok(event) => is_about_config |= self.concerns(&event),
                Err(Errno::AGAIN) => break,
                Err(Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
        }
        let is_config_new = self.look()?;
        Ok(is_about_config || is_config_new)
    }

    fn concerns(&self, event: &inotify::Event<'_>) -> bool {
        if event.events().contains(ReadFlags::QUEUE_OVERFLOW) {
            return true;
        }
        let Some(name) = event.file_name() else {
            return false;
        };
        let name = OsStr::from_bytes(name.to_bytes());
        let is_created = event.events().contains(ReadFlags::CREATE);
        self.watched.iter().any(|(watch, path)| {
            *watch == event.wd()
                && path.file_name() == Some(name)
                && (!is_created || path.is_symlink())
                && !path.is_dir()
        })
    }

    fn look(&mut self) -> io::Result<bool> {
        let mut watched = Vec::new();
        for config in &self.configs {
            let chain = iter::successors(Some(config.clone()), |link| {
                let target = fs::read_link(link).ok()?;
                Some(link.parent()?.join(target))
            });
            for path in chain.take(LONGEST_LINK_CHAIN) {
                watched.extend(self.watch_folder_of(&path)?);
            }
        }
        let is_config_new = watched
            .iter()
            .any(|entry| !self.watched.contains(entry) && entry.1.is_file());
        for (watch, _) in &self.watched {
            if !watched.iter().any(|(kept, _)| kept == watch) {
                match inotify::remove_watch(&self.events, *watch) {
                    Ok(()) | Err(Errno::INVAL) => {}
                    Err(error) => return Err(error.into()),
                }
            }
        }
        self.watched = watched;
        Ok(is_config_new)
    }

    fn watch_folder_of(&self, path: &Path) -> io::Result<Option<(i32, PathBuf)>> {
        let flags = WatchFlags::MASK_ADD
            | WatchFlags::CLOSE_WRITE
            | WatchFlags::MOVED_TO
            | WatchFlags::CREATE
            | WatchFlags::MOVE_SELF;
        let mut awaited = path;
        while let Some(folder) = awaited.parent() {
            match inotify::add_watch(&self.events, folder, flags) {
                Ok(_) if awaited != path && awaited.is_dir() => awaited = path,
                Ok(watch) => return Ok(Some((watch, awaited.to_owned()))),
                Err(Errno::NOENT | Errno::NOTDIR) => awaited = folder,
                Err(Errno::ACCESS) => break,
                Err(error) => return Err(error.into()),
            }
        }
        Ok(None)
    }
}

impl AsFd for Watch {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.events.as_fd()
    }
}

#[cfg(test)]
mod tests;
