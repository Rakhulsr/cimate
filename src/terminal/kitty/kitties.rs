use std::{
    env,
    ffi::{OsStr, OsString},
    fs, io,
    mem::MaybeUninit,
    os::{
        fd::{BorrowedFd, OwnedFd},
        unix::{
            ffi::{OsStrExt, OsStringExt},
            fs::{FileTypeExt, MetadataExt},
        },
    },
    path::{Path, PathBuf},
    rc::Rc,
    thread,
    time::{Duration, Instant},
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags},
    io::Errno,
    process::getuid,
};

use super::socket::{Parting, Request, Scope, Socket};
use crate::{Error, Result};

const SILENCE: Duration = Duration::from_secs(1);
const GRACE: Duration = Duration::from_millis(100);
const OPENING_TIME: Duration = Duration::from_secs(10);
const KNOCKING_TIME: Duration = Duration::from_secs(1);
const KNOCKING_INTERVAL: Duration = Duration::from_millis(20);
const ANY_KITTY: &str = "cimate-0";

struct Arrival {
    path: PathBuf,
    until: Instant,
}

pub struct Kitties {
    own: PathBuf,
    arrivals: OwnedFd,
    arriving: Vec<Arrival>,
    present: Vec<Socket>,
    refusing: Vec<PathBuf>,
    current: Option<Rc<Request>>,
    requests: u64,
}

impl Kitties {
    pub fn own_address() -> Result<PathBuf> {
        env::var_os("KITTY_LISTEN_ON")
            .and_then(parse_address)
            .ok_or(Error::NoKittySocket)
    }

    pub fn can_reach_own() -> bool {
        Self::own_address().is_ok_and(|own| Socket::connect(&own).is_ok())
    }

    pub fn wait_for_own() -> Result<()> {
        let own = Self::own_address()?;
        let start = Instant::now();
        while let Err(error) = Socket::connect(&own) {
            if start.elapsed() > OPENING_TIME {
                return Err(Error::Kitty(error));
            }
            thread::sleep(KNOCKING_INTERVAL);
        }
        Ok(())
    }

    pub fn meet() -> Result<Self> {
        Self::meet_around(Self::own_address()?).map_err(Error::Kitty)
    }

    pub fn expect() -> Result<Self> {
        Self::watch_around(any_address(), Vec::new()).map_err(Error::Kitty)
    }

    fn meet_around(own: PathBuf) -> io::Result<Self> {
        let first = Socket::connect(&own)?;
        Self::watch_around(own, vec![first])
    }

    fn watch_around(own: PathBuf, present: Vec<Socket>) -> io::Result<Self> {
        let arrivals = inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC)?;
        let directory = own.parent().unwrap_or(Path::new("/"));
        inotify::add_watch(
            &arrivals,
            directory,
            WatchFlags::CREATE | WatchFlags::MOVED_TO,
        )?;
        let mut kitties = Self {
            arrivals,
            arriving: Vec::new(),
            present,
            refusing: Vec::new(),
            current: None,
            requests: 0,
            own,
        };
        kitties.look_around();
        Ok(kitties)
    }

    pub fn others() -> Result<Self> {
        Self::around(Self::own_address()?, |own, path| path != own)
    }

    pub fn all() -> Result<Self> {
        let own = Self::own_address()
            .ok()
            .filter(|own| Socket::connect(own).is_ok())
            .unwrap_or_else(any_address);
        Self::around(own, |_, _| true)
    }

    pub fn address(&self) -> Option<PathBuf> {
        let own = self.present.iter().find(|kitty| kitty.path() == self.own);
        own.or(self.present.first())
            .map(|kitty| kitty.path().to_owned())
    }

    fn around(own: PathBuf, is_wanted: impl Fn(&Path, &Path) -> bool) -> Result<Self> {
        let mut kitties = Self {
            arrivals: inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC)
                .map_err(|error| Error::Kitty(error.into()))?,
            arriving: Vec::new(),
            present: Vec::new(),
            refusing: Vec::new(),
            current: None,
            requests: 0,
            own,
        };
        kitties.look_around();
        kitties
            .arriving
            .retain(|arrival| is_wanted(&kitties.own, &arrival.path));
        kitties.greet_arriving();
        kitties.arriving.clear();
        Ok(kitties)
    }

    pub fn is_empty(&self) -> bool {
        self.present.is_empty()
    }

    pub fn show(&mut self, png: &[u8]) -> Result<()> {
        self.offer(png, Scope::OpenWindows)
    }

    pub fn show_and_keep(&mut self, png: &[u8]) -> Result<()> {
        self.offer(png, Scope::OpenAndNewWindows)?;
        self.await_answers()?;
        self.present.retain(|kitty| {
            if kitty.is_awaited() {
                self.refusing.push(kitty.path().to_owned());
            }
            !kitty.is_awaited()
        });
        Ok(())
    }

    pub fn refusals(&self) -> usize {
        self.refusing.len()
    }

    pub fn keep(&mut self, png: &[u8]) -> Result<()> {
        self.offer(png, Scope::OpenAndNewWindows)?;
        self.await_answers()?;
        self.present.iter_mut().for_each(Socket::stop_awaiting);
        Ok(())
    }

    fn await_answers(&mut self) -> Result<()> {
        while self.present.iter().any(Socket::is_awaited) {
            let start = Instant::now();
            self.serve(Some(SILENCE), &[])?;
            if start.elapsed() >= SILENCE {
                break;
            }
        }
        Ok(())
    }

    fn offer(&mut self, png: &[u8], scope: Scope) -> Result<()> {
        self.requests += 1;
        let request = Rc::new(Request::new(png, self.requests, scope).map_err(Error::Kitty)?);
        for kitty in &mut self.present {
            kitty.offer(Rc::clone(&request));
        }
        self.current = Some(request);
        Ok(())
    }

    pub fn wait_for_own_answer(&mut self) -> Result<()> {
        while self
            .present
            .iter()
            .any(|kitty| kitty.path() == self.own && !kitty.has_answered())
        {
            self.serve(None, &[])?;
        }
        Ok(())
    }

    pub fn look_for_company(&mut self) {
        self.look_around();
        self.arriving
            .retain(|arrival| !self.refusing.contains(&arrival.path));
        self.greet_arriving();
    }

    pub fn serve_until_news(&mut self, watched: BorrowedFd<'_>) -> Result<()> {
        while !self.is_empty() && !self.serve(None, &[watched])? {}
        Ok(())
    }

    pub fn serve_until_company(&mut self, watched: &[BorrowedFd<'_>]) -> Result<()> {
        while self.is_empty() && !self.serve(None, watched)? {}
        Ok(())
    }

    pub fn serve_until(&mut self, due: Instant, watched: &[BorrowedFd<'_>]) -> Result<bool> {
        let was_empty = self.is_empty();
        loop {
            let is_anyone_awaited = self.present.iter().any(Socket::is_awaited);
            let end = if is_anyone_awaited { due + GRACE } else { due };
            let left = end.saturating_duration_since(Instant::now());
            if self.serve(Some(left), watched)? {
                return Ok(true);
            }
            if left.is_zero() || (self.is_empty() && !was_empty) {
                break;
            }
        }
        self.present.iter_mut().for_each(Socket::stop_awaiting);
        Ok(false)
    }

    fn serve(&mut self, patience: Option<Duration>, watched: &[BorrowedFd<'_>]) -> Result<bool> {
        let patience = if self.arriving.is_empty() {
            patience
        } else {
            Some(patience.map_or(KNOCKING_INTERVAL, |left| left.min(KNOCKING_INTERVAL)))
        };
        let ready = self
            .wait_for_events(patience, watched)
            .map_err(Error::Kitty)?;
        let mut ready = ready.into_iter();
        if ready.next() == Some(true) && self.is_news_about_kitty().map_err(Error::Kitty)? {
            self.look_around();
        }
        let mut refusal = None;
        self.present.retain_mut(|kitty| {
            if ready.next() != Some(true) {
                return true;
            }
            match kitty.serve() {
                Ok(()) => true,
                Err(Parting::Closed) => false,
                Err(Parting::Refused { reply }) => {
                    if kitty.path() == self.own && !kitty.has_answered() {
                        refusal = Some(reply);
                    }
                    if !self.refusing.iter().any(|path| path == kitty.path()) {
                        self.refusing.push(kitty.path().to_owned());
                    }
                    false
                }
            }
        });
        let has_news = ready.any(|is_ready| is_ready);
        self.greet_arriving();
        refusal.map_or(Ok(has_news), |reply| Err(Error::FrameRefused { reply }))
    }

    fn wait_for_events(
        &self,
        patience: Option<Duration>,
        watched: &[BorrowedFd<'_>],
    ) -> io::Result<Vec<bool>> {
        let mut events = vec![PollFd::new(&self.arrivals, PollFlags::IN)];
        events.extend(self.present.iter().map(|kitty| {
            let writable = if kitty.has_more_to_send() {
                PollFlags::OUT
            } else {
                PollFlags::empty()
            };
            PollFd::new(kitty, PollFlags::IN | writable)
        }));
        events.extend(
            watched
                .iter()
                .map(|&fd| PollFd::from_borrowed_fd(fd, PollFlags::IN)),
        );
        let patience = patience
            .map(Timespec::try_from)
            .transpose()
            .map_err(io::Error::other)?;
        match poll(&mut events, patience.as_ref()) {
            Ok(_) | Err(Errno::INTR) => {}
            Err(error) => return Err(error.into()),
        }
        Ok(events
            .iter()
            .map(|event| !event.revents().is_empty())
            .collect())
    }

    fn is_news_about_kitty(&self) -> io::Result<bool> {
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

    fn look_around(&mut self) {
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

    fn greet_arriving(&mut self) {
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

fn is_own_socket(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| {
        metadata.file_type().is_socket() && metadata.uid() == getuid().as_raw()
    })
}

fn without_process_id(name: &OsStr) -> &[u8] {
    let name = name.as_bytes();
    let digits = name
        .iter()
        .rev()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    let (stem, _) = name.split_at(name.len() - digits);
    if digits > 0 && stem.ends_with(b"-") {
        stem
    } else {
        name
    }
}

fn any_address() -> PathBuf {
    env::temp_dir().join(ANY_KITTY)
}

fn parse_address(text: OsString) -> Option<PathBuf> {
    let path = text.as_bytes().strip_prefix(b"unix:")?;
    let path = PathBuf::from(OsString::from_vec(path.to_vec()));
    (path.is_absolute() && path.file_name().is_some()).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_socket_files_are_understood() {
        let parse = |text: &str| parse_address(text.into());
        assert_eq!(
            parse("unix:/tmp/cimate-1"),
            Some(PathBuf::from("/tmp/cimate-1"))
        );
        for text in [
            "",
            "tcp:localhost:1",
            "/tmp/cimate",
            "unix:@cimate-1",
            "unix:/",
        ] {
            assert!(parse(text).is_none(), "{text:?}");
        }
    }

    #[test]
    fn every_kitty_with_the_same_setting_is_recognized() {
        let stem = |name: &'static str| without_process_id(OsStr::new(name));
        assert_eq!(stem("cimate-1"), stem("cimate-250476"));
        for other in ["cimate", "cimate-x", "cimate-1.lock", "mate-1", "1"] {
            assert_ne!(stem("cimate-1"), stem(other), "{other}");
        }
        assert_eq!(stem("mykitty"), b"mykitty");
        assert_eq!(stem("kitty2"), b"kitty2");
    }
}
