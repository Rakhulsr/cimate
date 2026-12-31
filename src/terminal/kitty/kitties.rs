mod address;
mod arrivals;
mod service;

use std::{
    env, io,
    os::fd::OwnedFd,
    path::{Path, PathBuf},
    rc::Rc,
    thread,
    time::{Duration, Instant},
};

use rustix::fs::inotify::{self, CreateFlags, WatchFlags};

use super::socket::{Parting, Request, Scope, Socket};
use crate::{Error, Result};
use address::{any_address, parse_address};
use arrivals::Arrival;

const SILENCE: Duration = Duration::from_secs(1);
const OPENING_TIME: Duration = Duration::from_secs(10);
const KNOCKING_INTERVAL: Duration = Duration::from_millis(20);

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
}
