use std::{
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use super::program;

const PATIENCE: Duration = Duration::from_secs(30);
const GHOSTTY: &str = r#"#!/bin/sh
/usr/bin/sleep "$STARTS_IN"
read_config() {
    own="$XDG_CONFIG_HOME/../data/cimate/ghostty.conf"
    if [ -e "$own" ]; then /usr/bin/cat "$own" >/dev/null; fi
}
note() {
    read_config
    if [ -e "$XDG_CONFIG_HOME/../run/cimate/ghostty.conf" ]; then echo moving; else echo still; fi
}
trap 'note >>"$0.log"' USR2
read_config
: >"$0.ready"
while [ -e "$0.ready" ]; do /usr/bin/sleep 0.02; done
"#;

pub struct Ghostty {
    program: PathBuf,
    process: Child,
}

impl Ghostty {
    pub fn open(directory: &Path, config: &Path) -> Self {
        let ghostty = Self::start(directory, config, "0", &[]);
        ghostty.wait_until_ready();
        ghostty
    }

    pub fn start(directory: &Path, config: &Path, starts_in: &str, arguments: &[&str]) -> Self {
        fs::create_dir_all(directory).unwrap();
        let program = directory.join("ghostty");
        program::install(&program, GHOSTTY);
        let process = Command::new(&program)
            .args(arguments)
            .env_clear()
            .env("XDG_CONFIG_HOME", config)
            .env("STARTS_IN", starts_in)
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        Self { program, process }
    }

    fn wait_until_ready(&self) {
        let start = Instant::now();
        while !self.program.with_extension("ready").exists() {
            assert!(start.elapsed() < PATIENCE, "the fake Ghostty never started");
            thread::sleep(Duration::from_millis(5));
        }
    }

    pub fn reloads(&self) -> usize {
        fs::read_to_string(self.program.with_extension("log"))
            .unwrap_or_default()
            .lines()
            .count()
    }

    pub fn wait_for_reload_after(&self, before: usize) {
        let start = Instant::now();
        while self.reloads() <= before {
            assert!(start.elapsed() < PATIENCE, "Ghostty was not told to reload");
            thread::sleep(Duration::from_millis(5));
        }
    }

    pub fn wait_until_still(&self) {
        let start = Instant::now();
        let log = self.program.with_extension("log");
        while !fs::read_to_string(&log).is_ok_and(|log| log.ends_with("still\n")) {
            assert!(start.elapsed() < PATIENCE, "Ghostty still shows a frame");
            thread::sleep(Duration::from_millis(5));
        }
    }

    pub fn close(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

impl Drop for Ghostty {
    fn drop(&mut self) {
        self.close();
    }
}
