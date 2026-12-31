use std::{
    io,
    os::fd::BorrowedFd,
    time::{Duration, Instant},
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    io::Errno,
};

use super::{KNOCKING_INTERVAL, Kitties, Parting, Socket};
use crate::{Error, Result};

const GRACE: Duration = Duration::from_millis(100);

impl Kitties {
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

    pub(super) fn serve(
        &mut self,
        patience: Option<Duration>,
        watched: &[BorrowedFd<'_>],
    ) -> Result<bool> {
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
}
