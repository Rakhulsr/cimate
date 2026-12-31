use std::{
    fs::{self, File},
    ops::Deref,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use rustix::fs::{FlockOperation, flock};

use super::{ghostty::Ghostty, sandbox::Sandbox};

pub const STILL: &str = "tests/fixtures/sample.png";
pub const ANIMATED: &str = "tests/fixtures/sample.gif";

pub fn main_file(sandbox: &Sandbox) -> PathBuf {
    sandbox.path("config/ghostty/config")
}

pub fn own_file(sandbox: &Sandbox) -> PathBuf {
    sandbox.path("data/cimate/ghostty.conf")
}

pub fn include(sandbox: &Sandbox) -> String {
    format!("config-file = ?{}\n", own_file(sandbox).display())
}

pub fn picture(sandbox: &Sandbox) -> Option<PathBuf> {
    let text = fs::read_to_string(own_file(sandbox)).unwrap();
    text.lines()
        .find_map(|line| line.strip_prefix("background-image = ?"))
        .map(PathBuf::from)
}

pub fn pictures(sandbox: &Sandbox) -> usize {
    let entries = fs::read_dir(sandbox.path("data/cimate")).unwrap();
    entries
        .filter(|entry| {
            let name = entry.as_ref().unwrap().file_name();
            name.to_str().unwrap().starts_with("ghostty-")
        })
        .count()
}

pub fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

pub fn set_up() -> Sandbox {
    let sandbox = Sandbox::new();
    write(&main_file(&sandbox), "font-size = 12\n");
    sandbox.cimate(&["init", "ghostty"]).assert().success();
    sandbox
}

pub struct Opened<'a> {
    ghostty: Ghostty,
    sandbox: &'a Sandbox,
}

impl Deref for Opened<'_> {
    type Target = Ghostty;

    fn deref(&self) -> &Ghostty {
        &self.ghostty
    }
}

impl Drop for Opened<'_> {
    fn drop(&mut self) {
        self.ghostty.close();
        let Ok(lock) = File::open(self.sandbox.path("data/cimate/player.pid")) else {
            return;
        };
        while flock(&lock, FlockOperation::NonBlockingLockExclusive).is_err() {
            thread::sleep(Duration::from_millis(5));
        }
    }
}

pub fn open(sandbox: &Sandbox) -> Opened<'_> {
    start(sandbox, "0")
}

pub fn start<'a>(sandbox: &'a Sandbox, starts_in: &str) -> Opened<'a> {
    let (directory, config) = (sandbox.path("open"), sandbox.path("config"));
    let ghostty = match starts_in {
        "0" => Ghostty::open(&directory, &config),
        _ => Ghostty::start(&directory, &config, starts_in, &[]),
    };
    Opened { ghostty, sandbox }
}
