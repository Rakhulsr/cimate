pub mod program;

use std::{
    fs,
    path::{Path, PathBuf},
};

use assert_cmd::{Command, cargo::cargo_bin_cmd};

pub struct Sandbox {
    directory: tempfile::TempDir,
}

impl Sandbox {
    pub fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        fs::create_dir(directory.path().join("run")).unwrap();
        Self { directory }
    }

    pub fn with_kitten(exit_code: u8) -> Self {
        let sandbox = Self::new();
        let script =
            format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$KITTEN_LOG\"\nexit {exit_code}\n");
        program::install(&sandbox.path("kitten"), &script);
        sandbox
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.directory.path().join(name)
    }

    pub fn settings(&self) -> PathBuf {
        self.path("config/cimate/config.toml")
    }

    pub fn state(&self) -> PathBuf {
        self.path("data/cimate/state")
    }

    pub fn cimate(&self, arguments: &[&str]) -> Command {
        let mut command = cargo_bin_cmd!("cimate");
        self.isolate(command.args(arguments));
        command
    }

    pub fn isolate<'a>(&self, command: &'a mut Command) -> &'a mut Command {
        command
            .env("XDG_DATA_HOME", self.path("data"))
            .env("XDG_CONFIG_HOME", self.path("config"))
            .env("XDG_CACHE_HOME", self.path("cache"))
            .env("HOME", self.path("home"))
            .env_remove("KITTY_CONFIG_DIRECTORY")
            .env_remove("KITTY_LISTEN_ON")
            .env_remove("KITTY_WINDOW_ID")
            .env_remove("TERM_PROGRAM")
            .env_remove("GHOSTTY_RESOURCES_DIR")
            .env("TERM", "xterm")
            .env("TMPDIR", self.directory.path())
            .env("XDG_RUNTIME_DIR", self.path("run"))
            .env("PATH", self.directory.path())
            .env("KITTEN_LOG", self.path("kitten.log"))
    }

    pub fn convert(&self, image: impl AsRef<Path>) -> Command {
        let mut command = self.cimate(&["convert"]);
        command.arg(image.as_ref());
        command
    }

    pub fn wallpaper(&self) -> PathBuf {
        self.path("data/cimate/wallpaper.png")
    }

    pub fn picture(&self) -> image::RgbImage {
        image::open(self.wallpaper()).unwrap().into_rgb8()
    }

    pub fn kitten_arguments(&self) -> Vec<String> {
        fs::read_to_string(self.path("kitten.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}
