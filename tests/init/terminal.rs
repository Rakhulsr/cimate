use std::{
    ffi::OsStr,
    fs::File,
    io::{Read, Write},
    os::unix::{ffi::OsStrExt, fs::OpenOptionsExt},
    process::{self, Child, ExitStatus, Stdio},
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use assert_cmd::Command;
use rustix::{
    fs::OFlags,
    pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt},
    termios::{LocalModes, Termios, Winsize, tcgetattr, tcsetwinsize},
};

use super::sandbox::Sandbox;

const PATIENCE: Duration = Duration::from_secs(30);
pub const ENTER: &str = "\r";
const DOWN: &str = "\x1b[B";
pub const ESCAPE: &str = "\x1b";
pub const CONTROL_C: &str = "\x03";
pub const BACKSPACE: &str = "\x7f";
pub const SHOW_CURSOR: &str = "\x1b[?25h";
pub const HIDE_CURSOR: &str = "\x1b[?25l";
pub const THEME: &str = "Theme";
pub const SIZE: &str = "Wallpaper size";
pub const FPS: &str = "FPS of moving wallpapers";
pub const BRIGHTNESS: &str = "Brightness";

fn until<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(found) = check() {
            return found;
        }
        assert!(start.elapsed() < PATIENCE, "never happened: {what}");
        thread::yield_now();
    }
}

pub struct Terminal {
    master: File,
    slave: Option<File>,
    before: Termios,
    output: Arc<Mutex<Vec<u8>>>,
    reader: Option<JoinHandle<()>>,
    child: Child,
    seen: usize,
}

impl Terminal {
    pub fn init(sandbox: &Sandbox) -> Self {
        Self::run(sandbox, &["init"])
    }

    pub fn run(sandbox: &Sandbox, arguments: &[&str]) -> Self {
        Self::open(&sandbox.cimate(arguments))
    }

    pub fn open(isolated: &Command) -> Self {
        let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
        grantpt(&master).unwrap();
        unlockpt(&master).unwrap();
        let name = ptsname(&master, Vec::new()).unwrap();
        let slave = File::options()
            .read(true)
            .write(true)
            .custom_flags(OFlags::NOCTTY.bits() as i32)
            .open(OsStr::from_bytes(name.to_bytes()))
            .unwrap();
        let size = Winsize {
            ws_row: 40,
            ws_col: 100,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        tcsetwinsize(&slave, size).unwrap();
        let before = tcgetattr(&slave).unwrap();

        let master = File::from(master);
        let output = Arc::new(Mutex::new(Vec::new()));
        let mut source = master.try_clone().unwrap();
        let sink = Arc::clone(&output);
        let reader = thread::spawn(move || {
            let mut chunk = [0; 4096];
            while let Ok(length @ 1..) = source.read(&mut chunk) {
                sink.lock().unwrap().extend_from_slice(&chunk[..length]);
            }
        });

        let child = {
            let mut command = process::Command::new(isolated.get_program());
            command.args(isolated.get_args());
            for (name, value) in isolated.get_envs() {
                match value {
                    Some(value) => command.env(name, value),
                    None => command.env_remove(name),
                };
            }
            command
                .env("TERM", "xterm")
                .stdin(Stdio::from(slave.try_clone().unwrap()))
                .stdout(Stdio::from(slave.try_clone().unwrap()))
                .stderr(Stdio::from(slave.try_clone().unwrap()))
                .spawn()
                .unwrap()
        };

        Self {
            master,
            slave: Some(slave),
            before,
            output,
            reader: Some(reader),
            child,
            seen: 0,
        }
    }

    fn modes(&self) -> Termios {
        tcgetattr(self.slave.as_ref().unwrap()).unwrap()
    }

    pub fn wait_for(&mut self, text: &str) {
        until(text, || {
            let output = self.output.lock().unwrap();
            let new = String::from_utf8_lossy(&output[self.seen..]);
            (!new.is_empty() && new.contains(text)).then_some(())
        });
        until("raw mode", || {
            (!self.modes().local_modes.contains(LocalModes::ICANON)).then_some(())
        });
    }

    pub fn press(&mut self, key: &str) {
        self.seen = self.output.lock().unwrap().len();
        self.master.write_all(key.as_bytes()).unwrap();
    }

    pub fn answer(&mut self, question: &str, downs: usize) {
        self.wait_for(question);
        for _ in 0..downs {
            self.press(DOWN);
            self.wait_for("");
        }
        self.press(ENTER);
    }

    pub fn type_text(&mut self, text: &str) {
        for character in text.chars() {
            self.press(&character.to_string());
            self.wait_for("");
        }
    }

    pub fn finish(&mut self) -> (ExitStatus, String) {
        let status = until("the end of cimate", || self.child.try_wait().unwrap());
        let after = self.modes();
        assert_eq!(after.input_modes, self.before.input_modes);
        assert_eq!(after.output_modes, self.before.output_modes);
        assert_eq!(after.control_modes, self.before.control_modes);
        assert_eq!(after.local_modes, self.before.local_modes);
        self.slave = None;
        let reader = self.reader.take().unwrap();
        until("the end of the output", || {
            reader.is_finished().then_some(())
        });
        reader.join().unwrap();
        let output = self.output.lock().unwrap();
        (status, String::from_utf8_lossy(&output).into_owned())
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
