use std::{
    io::{self, ErrorKind, Read, Write},
    os::{
        fd::{AsFd, BorrowedFd},
        unix::net::UnixStream,
    },
    path::{Path, PathBuf},
    process,
    rc::Rc,
};

const LARGEST_CHUNK: usize = 45_000;
const START: &str = "\x1bP@kitty-cmd";
const END: &str = "\x1b\\";

#[derive(Clone, Copy)]
pub enum Scope {
    OpenWindows,
    OpenAndNewWindows,
}

pub struct Request {
    message: Vec<u8>,
    replies: usize,
}

impl Request {
    pub fn new(png: &[u8], number: u64, scope: Scope) -> io::Result<Self> {
        let mut message = Vec::new();
        let replies = write_request(&mut message, png, number, scope)?;
        Ok(Self { message, replies })
    }
}

struct Exchange {
    request: Rc<Request>,
    written: usize,
    replies: usize,
}

impl From<Rc<Request>> for Exchange {
    fn from(request: Rc<Request>) -> Self {
        Self {
            request,
            written: 0,
            replies: 0,
        }
    }
}

pub enum Parting {
    Closed,
    Refused { reply: String },
}

pub struct Socket {
    path: PathBuf,
    stream: UnixStream,
    exchange: Option<Exchange>,
    next: Option<Rc<Request>>,
    received: Vec<u8>,
    has_answered: bool,
    is_late: bool,
}

impl Socket {
    pub fn connect(path: &Path) -> io::Result<Self> {
        let stream = UnixStream::connect(path)?;
        stream.set_nonblocking(true)?;
        Ok(Self {
            path: path.to_owned(),
            stream,
            exchange: None,
            next: None,
            received: Vec::new(),
            has_answered: false,
            is_late: false,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn has_answered(&self) -> bool {
        self.has_answered
    }

    pub fn is_awaited(&self) -> bool {
        self.exchange.is_some() && !self.is_late
    }

    pub fn has_more_to_send(&self) -> bool {
        self.exchange
            .as_ref()
            .is_some_and(|exchange| exchange.written < exchange.request.message.len())
    }

    pub fn stop_awaiting(&mut self) {
        self.is_late = self.exchange.is_some();
    }

    pub fn offer(&mut self, request: Rc<Request>) {
        if self.exchange.is_some() {
            self.next = Some(request);
        } else {
            self.exchange = Some(request.into());
        }
    }

    pub fn serve(&mut self) -> Result<(), Parting> {
        self.receive()?;
        self.send()
    }

    fn receive(&mut self) -> Result<(), Parting> {
        let mut chunk = [0; 4096];
        loop {
            match self.stream.read(&mut chunk) {
                Ok(0) => return Err(Parting::Closed),
                Ok(count) => {
                    self.received.extend_from_slice(&chunk[..count]);
                    self.take_replies()?;
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) if error.kind() == ErrorKind::WouldBlock => return Ok(()),
                Err(_) => return Err(Parting::Closed),
            }
        }
    }

    fn take_replies(&mut self) -> Result<(), Parting> {
        let end = END.as_bytes();
        while let Some(position) = self
            .received
            .windows(end.len())
            .position(|part| part == end)
        {
            let reply: Vec<u8> = self.received.drain(..position + end.len()).collect();
            let reply = String::from_utf8_lossy(&reply[..position]);
            if !is_accepted(&reply) {
                return Err(Parting::Refused {
                    reply: reply.replace('\x1b', ""),
                });
            }
            if let Some(exchange) = &mut self.exchange {
                exchange.replies += 1;
                if exchange.replies >= exchange.request.replies {
                    self.has_answered = true;
                    self.exchange = self.next.take().map(Exchange::from);
                }
            }
        }
        Ok(())
    }

    fn send(&mut self) -> Result<(), Parting> {
        let Some(exchange) = &mut self.exchange else {
            return Ok(());
        };
        while exchange.written < exchange.request.message.len() {
            match self
                .stream
                .write(&exchange.request.message[exchange.written..])
            {
                Ok(count) => exchange.written += count,
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) if error.kind() == ErrorKind::WouldBlock => return Ok(()),
                Err(_) => return Err(Parting::Closed),
            }
        }
        Ok(())
    }
}

impl AsFd for Socket {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.stream.as_fd()
    }
}

fn is_accepted(reply: &str) -> bool {
    reply.replace(' ', "").contains("\"ok\":true")
}

fn write_request(
    message: &mut Vec<u8>,
    png: &[u8],
    number: u64,
    scope: Scope,
) -> io::Result<usize> {
    let configured = matches!(scope, Scope::OpenAndNewWindows);
    let mut chunks = 0;
    for chunk in png.chunks(LARGEST_CHUNK).chain([&[][..]]) {
        write!(
            message,
            "{START}{{\"cmd\":\"set-background-image\",\"version\":[0,27,0],\"stream\":true,\
             \"stream_id\":\"cimate-{}-{number}\",\"payload\":{{\"match\":null,\
             \"configured\":{configured},\"layout\":\"cscaled\",\"all\":true,\"data\":\"",
            process::id()
        )?;
        write_base64(message, chunk);
        write!(message, "\"}}}}{END}")?;
        chunks += 1;
    }
    Ok(chunks)
}

fn write_base64(text: &mut Vec<u8>, bytes: &[u8]) {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    for group in bytes.chunks(3) {
        let byte = |index: usize| u32::from(group.get(index).copied().unwrap_or(0));
        let bits = byte(0) << 16 | byte(1) << 8 | byte(2);
        for position in 0..4 {
            text.push(if position <= group.len() {
                DIGITS[(bits >> (18 - 6 * position) & 63) as usize]
            } else {
                b'='
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_published_examples() {
        for (bytes, expected) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            let mut text = Vec::new();
            write_base64(&mut text, bytes.as_bytes());
            assert_eq!(text, expected.as_bytes());
        }
        let mut text = Vec::new();
        write_base64(&mut text, &[0xfb, 0xff, 0xfe]);
        assert_eq!(text, b"+//+");
    }

    #[test]
    fn no_message_exceeds_what_kitty_accepts() {
        for size in [0, 1, LARGEST_CHUNK, LARGEST_CHUNK + 1, 1_000_000] {
            let mut message = Vec::new();
            let chunks = write_request(
                &mut message,
                &vec![7; size],
                u64::MAX,
                Scope::OpenAndNewWindows,
            )
            .unwrap();
            let text = String::from_utf8(message).unwrap();
            let parts: Vec<&str> = text.split_terminator(END).collect();
            assert_eq!(parts.len(), chunks);
            assert!(parts.iter().all(|part| part.len() < 64 * 1024));
            assert!(parts[chunks - 1].ends_with("\"data\":\"\"}}"));
        }
    }

    #[test]
    fn a_refusal_is_told_from_an_acceptance() {
        assert!(is_accepted(
            "\x1bP@kitty-cmd{\"ok\": true, \"stream\": true}"
        ));
        assert!(is_accepted("\x1bP@kitty-cmd{\"ok\":true}"));
        assert!(!is_accepted(
            "\x1bP@kitty-cmd{\"ok\": false, \"error\": \"no\"}"
        ));
    }
}
