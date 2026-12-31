use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    process::{Command, Output},
    thread,
    time::Duration,
};

use image::{Delay, Frame, Rgba, RgbaImage, codecs::gif::GifEncoder};
use rustix::{
    fs::{FlockOperation, flock},
    process::Signal,
};

use super::{
    kitty::{Kitty, PATIENCE},
    process::{is_running, send, wait_until},
    program,
};

const KITTEN: &str = r#"#!/bin/sh
if [ -n "$KITTEN_WAITS" ]; then
    : >"$0.waits"
    while [ ! -e "$0.may_go" ]; do /usr/bin/sleep 0.01; done
fi
[ ! -e "$0.fails" ]
"#;
pub const FFMPEG: &str = r#"#!/bin/sh
frames=$(/usr/bin/cat "$0.frames")
case "$*" in
*"-c:v ppm"*) printf 'P6\n400 100\n255\n'; exit ;;
*"-frames:v 2"*) if [ "$frames" -gt 2 ]; then frames=2; fi ;;
*) echo $$ >>"$0.log"; echo "$*" >>"$0.arguments" ;;
esac
if [ "$frames" -eq 0 ]; then
    echo "moov atom not found" >&2
    exit 1
fi
shade=0
while [ "$shade" -lt "$frames" ]; do
    shade=$((shade + 1))
    octal=$(printf '%o' $((shade * 60)))
    /usr/bin/head -c 921600 /dev/zero | /usr/bin/tr '\0' "\\$octal" || exit 1
done
exit "$(/usr/bin/cat "$0.status")"
"#;

pub struct Desk {
    pub directory: tempfile::TempDir,
    pub kitty: Kitty,
}

impl Desk {
    pub fn new() -> Self {
        Self::with_kitty(true)
    }

    pub fn with_kitty(accepts: bool) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = |name: &str| directory.path().join(name);
        fs::create_dir_all(path("bin")).unwrap();
        fs::create_dir(path("run")).unwrap();
        fs::create_dir_all(path("config/cimate")).unwrap();
        program::install(&path("bin/kitten"), KITTEN);
        program::install(&path("bin/ffmpeg"), FFMPEG);
        fs::write(
            path("config/cimate/config.toml"),
            "[color]\nbrightness = 100\n",
        )
        .unwrap();
        fs::write(path("video.mp4"), b"\0\0\0 ftypisom").unwrap();
        let kitty = Kitty::listen(&path("cimate-1"), accepts);
        let desk = Self { directory, kitty };
        desk.ffmpeg_makes(3, 0);
        desk
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.directory.path().join(name)
    }

    pub fn ffmpeg_makes(&self, frames: u32, status: u32) {
        fs::write(self.path("bin/ffmpeg.frames"), frames.to_string()).unwrap();
        fs::write(self.path("bin/ffmpeg.status"), status.to_string()).unwrap();
    }

    pub fn prepare<'a>(&self, command: &'a mut Command) -> &'a mut Command {
        command
            .env_remove("KITTY_CONFIG_DIRECTORY")
            .env_remove("KITTY_WINDOW_ID")
            .env_remove("TERM_PROGRAM")
            .env_remove("GHOSTTY_RESOURCES_DIR")
            .env("TERM", "xterm")
            .env("TMPDIR", self.directory.path())
            .env("XDG_RUNTIME_DIR", self.path("run"))
            .env("HOME", self.path("home"))
            .env("XDG_CONFIG_HOME", self.path("config"))
            .env("XDG_DATA_HOME", self.path("data"))
            .env("XDG_CACHE_HOME", self.path("cache"))
            .env("PATH", self.path("bin"))
            .env(
                "KITTY_LISTEN_ON",
                format!("unix:{}", self.path("cimate-1").display()),
            )
    }

    pub fn cimate(&self, arguments: &[&str]) -> Output {
        let mut command = Command::new(assert_cmd::cargo::cargo_bin!("cimate"));
        self.prepare(command.args(arguments)).output().unwrap()
    }

    pub fn convert(&self, name: &str) -> Output {
        self.cimate(&["convert", self.path(name).to_str().unwrap()])
    }

    pub fn start(&self, name: &str) {
        let output = self.convert(name);
        assert!(output.status.success(), "{output:?}");
        assert!(output.stdout.is_empty() && output.stderr.is_empty());
    }

    pub fn switch(&self, power: &str) {
        let output = self.cimate(&[power]);
        assert!(output.status.success(), "{output:?}");
        assert!(output.stdout.is_empty() && output.stderr.is_empty());
    }

    pub fn config(&self) -> PathBuf {
        self.path("config/cimate/config.toml")
    }

    pub fn save(&self, text: &str) {
        self.save_by_renaming(&self.config(), text);
    }

    pub fn lock_commands(&self) -> File {
        let lock = File::create(self.path("data/cimate/command.lock")).unwrap();
        flock(&lock, FlockOperation::LockExclusive).unwrap();
        lock
    }

    pub fn is_player_waiting(&self) -> bool {
        Self::waits_for_commands(self.player().unwrap())
    }

    pub fn waits_for_commands(process: u32) -> bool {
        let process = process.to_string();
        let locks = fs::read_to_string("/proc/locks").unwrap();
        locks.lines().any(|line| {
            line.contains("-> FLOCK") && line.split_whitespace().any(|word| word == process)
        })
    }

    pub fn save_and_wait_for_the_player(&self, text: &str) {
        let lock = self.lock_commands();
        self.save(text);
        wait_until("the player waits for its turn", || self.is_player_waiting());
        drop(lock);
        wait_until("the player has its turn", || !self.is_player_waiting());
        thread::sleep(Duration::from_millis(20));
        drop(self.lock_commands());
    }

    pub fn save_by_renaming(&self, path: &Path, text: &str) {
        let new = path.with_extension("new");
        fs::write(&new, text).unwrap();
        fs::rename(new, path).unwrap();
    }

    pub fn still(&self) {
        fs::copy("tests/fixtures/sample.png", self.path("still.png")).unwrap();
        self.start("still.png");
    }

    pub fn end_player(&self) {
        send(self.player().unwrap(), Signal::KILL);
        self.assert_everything_ended();
        self.kitty.forget_frames();
    }

    pub fn resume(&self) {
        self.resume_in(1);
    }

    pub fn resume_in(&self, kitty: u32) {
        let mut command = Command::new(assert_cmd::cargo::cargo_bin!("cimate"));
        let address = format!("unix:{}", self.path(&format!("cimate-{kitty}")).display());
        let output = self
            .prepare(command.arg("resume"))
            .env("KITTY_LISTEN_ON", address)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert!(output.stdout.is_empty() && output.stderr.is_empty());
    }

    pub fn wallpaper(&self) -> PathBuf {
        self.path("data/cimate/wallpaper.png")
    }

    pub fn brightest_of_wallpaper(&self) -> u8 {
        let wallpaper = image::open(self.wallpaper()).unwrap().into_rgb8();
        wallpaper.into_raw().into_iter().max().unwrap()
    }

    pub fn assert_receives_wallpaper(&self, kitty: &Kitty, size: (u32, u32)) {
        let png = kitty.frames.recv_timeout(PATIENCE).unwrap();
        assert!(png == fs::read(self.wallpaper()).unwrap());
        let picture = image::load_from_memory(&png).unwrap();
        assert_eq!((picture.width(), picture.height()), size);
    }

    pub fn wait_for_message(&self, text: &str) {
        wait_until(text, || self.message().contains(text));
    }

    pub fn player(&self) -> Option<u32> {
        let lock = File::open(self.path("data/cimate/player.pid")).ok()?;
        if flock(&lock, FlockOperation::NonBlockingLockExclusive).is_ok() {
            return None;
        }
        fs::read_to_string(self.path("data/cimate/player.pid"))
            .unwrap()
            .parse()
            .ok()
    }

    pub fn message(&self) -> String {
        fs::read_to_string(self.path("data/cimate/player.log")).unwrap()
    }

    pub fn film(&self) -> PathBuf {
        self.path("cache/cimate/film")
    }

    pub fn ffmpeg_starts(&self) -> usize {
        self.ffmpeg_log().lines().count()
    }

    fn ffmpeg_log(&self) -> String {
        fs::read_to_string(self.path("bin/ffmpeg.log")).unwrap_or_default()
    }

    pub fn wait_for_ffmpeg_to_end(&self) {
        for process in self.ffmpeg_log().lines() {
            wait_until("ffmpeg ended", || !is_running(process));
        }
    }

    pub fn open_kitty(&self, process: u32) -> Kitty {
        Kitty::listen(&self.path(&format!("cimate-{process}")), true)
    }

    pub fn assert_everything_ended(&self) {
        wait_until("the player ended", || self.player().is_none());
        self.wait_for_ffmpeg_to_end();
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        self.kitty.close();
        if let Some(player) = self.player() {
            send(player, Signal::KILL);
        }
    }
}

pub fn gif(path: &Path, frames: u32, side: u32, delay: u32) {
    let images = (0..frames).map(|index| {
        let shade = (index % 60) as u8 * 4 + 10;
        let image = RgbaImage::from_pixel(side, side, Rgba([shade, shade, shade, 255]));
        Frame::from_parts(image, 0, 0, Delay::from_numer_denom_ms(delay, 1))
    });
    GifEncoder::new_with_speed(File::create(path).unwrap(), 30)
        .encode_frames(images)
        .unwrap();
}
