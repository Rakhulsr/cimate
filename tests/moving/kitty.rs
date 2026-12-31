use std::{
    fs,
    io::{Read, Write},
    iter,
    net::Shutdown,
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

pub const PATIENCE: Duration = Duration::from_secs(30);

pub struct Kitty {
    pub path: PathBuf,
    pub frames: Receiver<Vec<u8>>,
    connections: Arc<Mutex<Vec<UnixStream>>>,
}

impl Kitty {
    pub fn listen(path: &Path, accepts: bool) -> Self {
        let _ = fs::remove_file(path);
        let listener = UnixListener::bind(path).unwrap();
        let (sender, frames) = channel();
        let connections = Arc::new(Mutex::new(Vec::new()));
        let known = Arc::clone(&connections);
        thread::spawn(move || {
            for stream in listener.incoming() {
                let stream = stream.unwrap();
                known.lock().unwrap().push(stream.try_clone().unwrap());
                let sender = sender.clone();
                thread::spawn(move || answer(stream, &sender, accepts));
            }
        });
        Self {
            path: path.to_owned(),
            frames,
            connections,
        }
    }

    pub fn next_brightest(&self) -> u8 {
        let png = self.frames.recv_timeout(PATIENCE).unwrap();
        let frame = image::load_from_memory(&png).unwrap().into_rgb8();
        assert_eq!(frame.dimensions(), (1280, 720));
        frame.into_raw().into_iter().max().unwrap()
    }

    pub fn shows(&self, still: &[u8]) -> bool {
        self.frames
            .try_iter()
            .last()
            .is_some_and(|png| png == still)
    }

    pub fn receives(&self, size: (u32, u32)) -> bool {
        iter::from_fn(|| self.frames.recv_timeout(PATIENCE).ok()).any(|png| {
            let picture = image::load_from_memory(&png).unwrap();
            (picture.width(), picture.height()) == size
        })
    }

    pub fn assert_moves(&self) {
        self.forget_frames();
        let start = Instant::now();
        let mut shown = Vec::new();
        while !repeats_three_rising_shades(&shown) {
            assert!(start.elapsed() < PATIENCE, "{shown:?}");
            shown.push(self.next_brightest());
        }
    }

    pub fn wait_until_dim(&self, limit: u8) {
        let start = Instant::now();
        while (0..3).map(|_| self.next_brightest()).max() > Some(limit) {
            assert!(start.elapsed() < PATIENCE, "never dimmed to {limit}");
        }
    }

    pub fn assert_was_cleared(&self) {
        let png = self.frames.try_iter().last().unwrap();
        let picture = image::load_from_memory(&png).unwrap().into_rgba8();
        assert!(picture.pixels().all(|pixel| pixel[3] == 0));
    }

    pub fn forget_frames(&self) {
        while self.frames.try_recv().is_ok() {}
    }

    pub fn close(&self) {
        let _ = fs::remove_file(&self.path);
        for connection in self.connections.lock().unwrap().iter() {
            let _ = connection.shutdown(Shutdown::Both);
        }
    }
}

fn repeats_three_rising_shades(shown: &[u8]) -> bool {
    let Some(&[a, b, c, d, e, f]) = shown.last_chunk() else {
        return false;
    };
    let rises = [a < b, b < c, c < a];
    [a, b, c] == [d, e, f] && rises.into_iter().filter(|&rises| rises).count() == 2
}

fn answer(mut stream: UnixStream, frames: &Sender<Vec<u8>>, accepts: bool) {
    let mut received = Vec::new();
    let mut chunk = vec![0; 1 << 16];
    let mut png = Vec::new();
    while let Ok(count @ 1..) = stream.read(&mut chunk) {
        received.extend_from_slice(&chunk[..count]);
        while let Some(end) = received.windows(2).position(|pair| pair == b"\x1b\\") {
            let message: Vec<u8> = received.drain(..end + 2).collect();
            assert!(message.len() <= 64 * 1024);
            let text = String::from_utf8(message).unwrap();
            assert!(text.starts_with("\x1bP@kitty-cmd{\"cmd\":\"set-background-image\""));
            let data = text.split_once("\"data\":\"").unwrap().1;
            let data = data.split_once('"').unwrap().0;
            let reply = if !accepts {
                "{\"ok\": false, \"error\": \"not allowed\"}"
            } else if data.is_empty() {
                let _ = frames.send(std::mem::take(&mut png));
                "{\"ok\": true}"
            } else {
                png.extend(from_base64(data));
                "{\"ok\": true, \"stream\": true}"
            };
            if write!(stream, "\x1bP@kitty-cmd{reply}\x1b\\").is_err() {
                return;
            }
        }
    }
}

fn from_base64(text: &str) -> Vec<u8> {
    let (mut bytes, mut bits, mut count) = (Vec::new(), 0u32, 0);
    for digit in text.bytes().take_while(|&digit| digit != b'=') {
        let value = match digit {
            b'A'..=b'Z' => digit - b'A',
            b'a'..=b'z' => digit - b'a' + 26,
            b'0'..=b'9' => digit - b'0' + 52,
            b'+' => 62,
            _ => 63,
        };
        bits = bits << 6 | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8);
        }
    }
    bytes
}
