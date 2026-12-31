use std::{
    ffi::OsStr,
    fs, io,
    mem::MaybeUninit,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};

use rustix::{
    fs::inotify::{self, ReadFlags},
    io::Errno,
};

use super::{
    Kitties, Socket,
    address::{is_own_socket, without_process_id},
};

const KNOCKING_TIME: Duration = Duration::from_secs(1);

pub(super) struct Arrival {
    pub(super) path: PathBuf,
    until: Instant,
}

impl Kitties {
    pub(super) fn is_news_about_kitty(&self) -> io::Result<bool> {
        let mut buffer = [MaybeUninit::uninit(); 4096];
        let mut news = inotify::Reader::new(&self.arrivals, &mut buffer);
        let mut is_about_kitty = false;
        loop {
            match news.next() {
                Ok(event) => {
                    is_about_kitty |= event.events().contains(ReadFlags::QUEUE_OVERFLOW)
                        || event
                            .file_name()
                            .is_some_and(|name| self.is_kitty(OsStr::from_bytes(name.to_bytes())));
                }
                Err(Errno::AGAIN) => return Ok(is_about_kitty),
                Err(Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
        }
    }

    fn is_kitty(&self, name: &OsStr) -> bool {
        self.own
            .file_name()
            .is_some_and(|own| without_process_id(own) == without_process_id(name))
    }

    pub(super) fn look_around(&mut self) {
        let directory = self.own.parent().unwrap_or(Path::new("/"));
        let Ok(entries) = fs::read_dir(directory) else {
            return;
        };
        let until = Instant::now() + KNOCKING_TIME;
        for entry in entries.flatten() {
            let path = entry.path();
            let is_known = self.present.iter().any(|kitty| kitty.path() == path)
                || self.arriving.iter().any(|arrival| arrival.path == path);
            if !is_known && self.is_kitty(&entry.file_name()) && is_own_socket(&path) {
                self.arriving.push(Arrival { path, until });
            }
        }
    }

    pub(super) fn greet_arriving(&mut self) {
        let now = Instant::now();
        self.arriving
            .retain(|arrival| match Socket::connect(&arrival.path) {
                Ok(mut kitty) => {
                    if let Some(request) = &self.current {
                        kitty.offer(Rc::clone(request));
                    }
                    self.present.push(kitty);
                    false
                }
                Err(_) => now < arrival.until,
            });
    }
}
