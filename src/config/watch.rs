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
        // A new regular file is still empty; its content is announced when it is closed.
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

    // Editors replace a file by renaming another over it, so folders are watched and not files.
    fn watch_folder_of(&self, path: &Path) -> io::Result<Option<(i32, PathBuf)>> {
        // Watching a folder again without MASK_ADD makes the kernel miss what happens at that moment.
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
mod tests {
    use std::{
        fs::File,
        os::{fd::AsRawFd, unix::fs::symlink},
        thread,
    };

    use super::*;

    fn watch(folders: &[&Path]) -> Watch {
        Watch::new(folders.iter().map(|folder| folder.join("config.toml"))).unwrap()
    }

    fn has_news(watch: &Watch) -> bool {
        let mut events = [PollFd::new(&watch.events, PollFlags::IN)];
        poll(&mut events, Some(&Timespec::default())).unwrap() > 0
    }

    fn renames_seen(watch: &Watch) -> usize {
        let mut buffer = [MaybeUninit::uninit(); 4096];
        let mut news = inotify::Reader::new(&watch.events, &mut buffer);
        let mut seen = 0;
        while let Ok(event) = news.next() {
            seen += usize::from(event.events().contains(ReadFlags::MOVED_TO));
        }
        seen
    }

    #[test]
    fn a_save_during_another_look_at_the_folders_is_not_lost() {
        const RENAMES: usize = 8000;
        let root = tempfile::tempdir().unwrap();
        let names = [root.path().join("one"), root.path().join("two")];
        fs::write(&names[0], "").unwrap();
        let mut watch = watch(&[root.path()]);
        for _ in 0..20 {
            thread::scope(|scope| {
                let saving = scope.spawn(|| {
                    for turn in 0..RENAMES {
                        fs::rename(&names[turn % 2], &names[(turn + 1) % 2]).unwrap();
                    }
                });
                while !saving.is_finished() {
                    watch.look().unwrap();
                }
            });
            assert_eq!(renames_seen(&watch), RENAMES);
        }
    }

    #[test]
    fn writing_in_place_and_renaming_over_the_file_are_saves() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("config.toml");
        let mut watch = watch(&[root.path()]);
        for content in ["first", "second"] {
            fs::write(&path, content).unwrap();
        }
        assert!(watch.has_save().unwrap());
        assert!(!watch.has_save().unwrap());

        let other = root.path().join("config.toml.new");
        fs::write(&other, "third").unwrap();
        assert!(!watch.has_save().unwrap());
        fs::rename(&other, &path).unwrap();
        assert!(watch.has_save().unwrap());
    }

    #[test]
    fn a_file_that_is_removed_or_not_yet_written_is_not_a_save() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("config.toml");
        let mut watch = watch(&[root.path()]);
        let file = File::create(&path).unwrap();
        assert!(!watch.has_save().unwrap());
        drop(file);
        assert!(watch.has_save().unwrap());
        fs::remove_file(&path).unwrap();
        fs::write(root.path().join("unrelated"), "text").unwrap();
        assert!(!watch.has_save().unwrap());
    }

    #[test]
    fn links_are_followed_into_other_folders() {
        let root = tempfile::tempdir().unwrap();
        let [settings, files] = ["settings", "files"].map(|name| root.path().join(name));
        fs::create_dir(&settings).unwrap();
        fs::create_dir(&files).unwrap();
        fs::write(files.join("first"), "one").unwrap();
        let mut watch = watch(&[&settings]);

        symlink("../files/first", settings.join("config.toml")).unwrap();
        assert!(watch.has_save().unwrap());
        fs::write(files.join("first"), "two").unwrap();
        assert!(watch.has_save().unwrap());
        fs::write(files.join("second"), "unrelated").unwrap();
        assert!(!watch.has_save().unwrap());
    }

    #[test]
    fn a_missing_folder_is_not_created_but_noticed_when_it_appears() {
        let root = tempfile::tempdir().unwrap();
        let missing = root.path().join("not/yet");
        let mut watch = watch(&[&missing]);
        assert!(!root.path().join("not").exists());
        fs::create_dir(root.path().join("not")).unwrap();
        assert!(has_news(&watch));
        assert!(!watch.has_save().unwrap());
        fs::create_dir(&missing).unwrap();
        assert!(has_news(&watch));
        assert!(!watch.has_save().unwrap());
        for content in ["first", "second"] {
            fs::write(missing.join("config.toml"), content).unwrap();
            assert!(has_news(&watch));
            assert!(watch.has_save().unwrap());
        }
    }

    #[test]
    fn a_config_written_before_its_new_folder_is_watched_is_a_save() {
        let root = tempfile::tempdir().unwrap();
        let missing = root.path().join("not/yet");
        let mut watch = watch(&[&missing]);
        fs::create_dir_all(&missing).unwrap();
        fs::write(missing.join("config.toml"), "text").unwrap();
        assert!(has_news(&watch));
        assert!(watch.has_save().unwrap());
        assert!(!watch.has_save().unwrap());
    }

    #[test]
    fn a_folder_that_is_replaced_is_watched_again() {
        let root = tempfile::tempdir().unwrap();
        let [settings, new, old] = ["settings", "new", "old"].map(|name| root.path().join(name));
        for folder in [&settings, &new] {
            fs::create_dir(folder).unwrap();
            fs::write(folder.join("config.toml"), "text").unwrap();
        }
        let mut watch = watch(&[&settings]);

        fs::rename(&settings, &old).unwrap();
        fs::rename(&new, &settings).unwrap();
        assert!(has_news(&watch));
        assert!(watch.has_save().unwrap());

        fs::remove_dir_all(&settings).unwrap();
        assert!(!watch.has_save().unwrap());
        fs::create_dir(&settings).unwrap();
        fs::write(settings.join("config.toml"), "text").unwrap();
        assert!(has_news(&watch));
        assert!(watch.has_save().unwrap());
        fs::write(settings.join("config.toml"), "more").unwrap();
        assert!(has_news(&watch));
        assert!(watch.has_save().unwrap());
    }

    #[test]
    fn a_file_in_place_of_the_folder_is_no_error() {
        let root = tempfile::tempdir().unwrap();
        let blocked = root.path().join("blocked");
        fs::write(&blocked, "").unwrap();
        assert!(!watch(&[&blocked]).has_save().unwrap());
    }

    #[test]
    fn a_folder_that_was_moved_away_is_not_watched_any_more() {
        let root = tempfile::tempdir().unwrap();
        let settings = root.path().join("settings");
        fs::create_dir(&settings).unwrap();
        let mut watch = watch(&[&settings]);
        for round in 0..5 {
            fs::rename(&settings, root.path().join(round.to_string())).unwrap();
            fs::create_dir(&settings).unwrap();
            assert!(!watch.has_save().unwrap());
        }
        let info = format!("/proc/self/fdinfo/{}", watch.events.as_raw_fd());
        let watches = fs::read_to_string(info)
            .unwrap()
            .matches("inotify wd")
            .count();
        assert_eq!(watches, 1);
        fs::write(settings.join("config.toml"), "text").unwrap();
        assert!(watch.has_save().unwrap());
    }
}
