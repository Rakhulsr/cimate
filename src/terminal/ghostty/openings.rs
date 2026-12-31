use std::{io, mem::MaybeUninit, os::fd::OwnedFd};

use rustix::{
    event::{PollFd, PollFlags, poll},
    fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags},
    io::{Errno, retry_on_intr},
};

use super::OWN_FILE;
use crate::{Error, Result, wallpaper::data_directory};

pub struct Openings(OwnedFd);

impl Openings {
    pub fn watch() -> Result<Self> {
        let directory = data_directory()?;
        inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC)
            .and_then(|events| {
                let flags = WatchFlags::OPEN | WatchFlags::ONLYDIR;
                inotify::add_watch(&events, &directory, flags)?;
                Ok(Self(events))
            })
            .map_err(|error| Error::access(&directory, error.into()))
    }

    pub fn wait_for_next(&self) -> io::Result<()> {
        loop {
            let mut events = [PollFd::new(&self.0, PollFlags::IN)];
            retry_on_intr(|| poll(&mut events, None))?;
            if self.read_news()? {
                return Ok(());
            }
        }
    }

    fn read_news(&self) -> io::Result<bool> {
        let mut buffer = [MaybeUninit::uninit(); 4096];
        let mut news = inotify::Reader::new(&self.0, &mut buffer);
        let mut is_opened = false;
        loop {
            match news.next() {
                Ok(event) => {
                    let is_about_folder = ReadFlags::QUEUE_OVERFLOW | ReadFlags::IGNORED;
                    is_opened |= event.events().intersects(is_about_folder)
                        || event
                            .file_name()
                            .is_some_and(|name| name.to_bytes() == OWN_FILE.as_bytes());
                }
                Err(Errno::AGAIN) => return Ok(is_opened),
                Err(Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
        }
    }
}
