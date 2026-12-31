#![cfg(target_os = "linux")]

#[path = "sandbox/ghostty.rs"]
mod ghostty;
#[path = "sandbox/program.rs"]
mod program;

use std::{
    fs::{self, File},
    io::{Read, Write},
    iter,
    net::Shutdown,
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    process::{self, Command, Output, Stdio},
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use ghostty::Ghostty;
use image::{Delay, Frame, Rgba, RgbaImage, codecs::gif::GifEncoder};
use rustix::{
    fs::{FlockOperation, flock},
    process::{Pid, Signal, kill_process},
};

const PATIENCE: Duration = Duration::from_secs(30);
const KITTEN: &str = r#"#!/bin/sh
if [ -n "$KITTEN_WAITS" ]; then
    : >"$0.waits"
    while [ ! -e "$0.may_go" ]; do /usr/bin/sleep 0.01; done
fi
[ ! -e "$0.fails" ]
"#;
const FFMPEG: &str = r#"#!/bin/sh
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

struct Kitty {
    path: PathBuf,
    frames: Receiver<Vec<u8>>,
    connections: Arc<Mutex<Vec<UnixStream>>>,
}

impl Kitty {
    fn listen(path: &Path, accepts: bool) -> Self {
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

    fn next_brightest(&self) -> u8 {
        let png = self.frames.recv_timeout(PATIENCE).unwrap();
        let frame = image::load_from_memory(&png).unwrap().into_rgb8();
        assert_eq!(frame.dimensions(), (1280, 720));
        frame.into_raw().into_iter().max().unwrap()
    }

    fn shows(&self, still: &[u8]) -> bool {
        self.frames
            .try_iter()
            .last()
            .is_some_and(|png| png == still)
    }

    fn receives(&self, size: (u32, u32)) -> bool {
        iter::from_fn(|| self.frames.recv_timeout(PATIENCE).ok()).any(|png| {
            let picture = image::load_from_memory(&png).unwrap();
            (picture.width(), picture.height()) == size
        })
    }

    fn assert_moves(&self) {
        self.forget_frames();
        let start = Instant::now();
        let mut shown = Vec::new();
        while !repeats_three_rising_shades(&shown) {
            assert!(start.elapsed() < PATIENCE, "{shown:?}");
            shown.push(self.next_brightest());
        }
    }

    fn wait_until_dim(&self, limit: u8) {
        let start = Instant::now();
        while (0..3).map(|_| self.next_brightest()).max() > Some(limit) {
            assert!(start.elapsed() < PATIENCE, "never dimmed to {limit}");
        }
    }

    fn assert_was_cleared(&self) {
        let png = self.frames.try_iter().last().unwrap();
        let picture = image::load_from_memory(&png).unwrap().into_rgba8();
        assert!(picture.pixels().all(|pixel| pixel[3] == 0));
    }

    fn forget_frames(&self) {
        while self.frames.try_recv().is_ok() {}
    }

    fn close(&self) {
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

struct Desk {
    directory: tempfile::TempDir,
    kitty: Kitty,
}

impl Desk {
    fn new() -> Self {
        Self::with_kitty(true)
    }

    fn with_kitty(accepts: bool) -> Self {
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

    fn path(&self, name: &str) -> PathBuf {
        self.directory.path().join(name)
    }

    fn ffmpeg_makes(&self, frames: u32, status: u32) {
        fs::write(self.path("bin/ffmpeg.frames"), frames.to_string()).unwrap();
        fs::write(self.path("bin/ffmpeg.status"), status.to_string()).unwrap();
    }

    fn prepare<'a>(&self, command: &'a mut Command) -> &'a mut Command {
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

    fn cimate(&self, arguments: &[&str]) -> Output {
        let mut command = Command::new(assert_cmd::cargo::cargo_bin!("cimate"));
        self.prepare(command.args(arguments)).output().unwrap()
    }

    fn convert(&self, name: &str) -> Output {
        self.cimate(&["convert", self.path(name).to_str().unwrap()])
    }

    fn start(&self, name: &str) {
        let output = self.convert(name);
        assert!(output.status.success(), "{output:?}");
        assert!(output.stdout.is_empty() && output.stderr.is_empty());
    }

    fn switch(&self, power: &str) {
        let output = self.cimate(&[power]);
        assert!(output.status.success(), "{output:?}");
        assert!(output.stdout.is_empty() && output.stderr.is_empty());
    }

    fn config(&self) -> PathBuf {
        self.path("config/cimate/config.toml")
    }

    fn save(&self, text: &str) {
        self.save_by_renaming(&self.config(), text);
    }

    fn lock_commands(&self) -> File {
        let lock = File::create(self.path("data/cimate/command.lock")).unwrap();
        flock(&lock, FlockOperation::LockExclusive).unwrap();
        lock
    }

    fn is_player_waiting(&self) -> bool {
        let player = self.player().unwrap().to_string();
        let locks = fs::read_to_string("/proc/locks").unwrap();
        locks.lines().any(|line| {
            line.contains("-> FLOCK") && line.split_whitespace().any(|word| word == player)
        })
    }

    fn save_and_wait_for_the_player(&self, text: &str) {
        let lock = self.lock_commands();
        self.save(text);
        wait_until("the player waits for its turn", || self.is_player_waiting());
        drop(lock);
        wait_until("the player has its turn", || !self.is_player_waiting());
        thread::sleep(Duration::from_millis(20));
        drop(self.lock_commands());
    }

    fn save_by_renaming(&self, path: &Path, text: &str) {
        let new = path.with_extension("new");
        fs::write(&new, text).unwrap();
        fs::rename(new, path).unwrap();
    }

    fn still(&self) {
        fs::copy("tests/fixtures/sample.png", self.path("still.png")).unwrap();
        self.start("still.png");
    }

    fn end_player(&self) {
        send(self.player().unwrap(), Signal::KILL);
        self.assert_everything_ended();
        self.kitty.forget_frames();
    }

    fn resume(&self) {
        self.resume_in(1);
    }

    fn resume_in(&self, kitty: u32) {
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

    fn wallpaper(&self) -> PathBuf {
        self.path("data/cimate/wallpaper.png")
    }

    fn brightest_of_wallpaper(&self) -> u8 {
        let wallpaper = image::open(self.wallpaper()).unwrap().into_rgb8();
        wallpaper.into_raw().into_iter().max().unwrap()
    }

    fn assert_receives_wallpaper(&self, kitty: &Kitty, size: (u32, u32)) {
        let png = kitty.frames.recv_timeout(PATIENCE).unwrap();
        assert!(png == fs::read(self.wallpaper()).unwrap());
        let picture = image::load_from_memory(&png).unwrap();
        assert_eq!((picture.width(), picture.height()), size);
    }

    fn wait_for_message(&self, text: &str) {
        wait_until(text, || self.message().contains(text));
    }

    fn player(&self) -> Option<u32> {
        let lock = File::open(self.path("data/cimate/player.pid")).ok()?;
        if flock(&lock, FlockOperation::NonBlockingLockExclusive).is_ok() {
            return None;
        }
        fs::read_to_string(self.path("data/cimate/player.pid"))
            .unwrap()
            .parse()
            .ok()
    }

    fn message(&self) -> String {
        fs::read_to_string(self.path("data/cimate/player.log")).unwrap()
    }

    fn film(&self) -> PathBuf {
        self.path("cache/cimate/film")
    }

    fn ffmpeg_starts(&self) -> usize {
        self.ffmpeg_log().lines().count()
    }

    fn ffmpeg_log(&self) -> String {
        fs::read_to_string(self.path("bin/ffmpeg.log")).unwrap_or_default()
    }

    fn wait_for_ffmpeg_to_end(&self) {
        for process in self.ffmpeg_log().lines() {
            wait_until("ffmpeg ended", || !is_running(process));
        }
    }

    fn open_kitty(&self, process: u32) -> Kitty {
        Kitty::listen(&self.path(&format!("cimate-{process}")), true)
    }

    fn assert_everything_ended(&self) {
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

fn wait_until(what: &str, holds: impl Fn() -> bool) {
    let start = Instant::now();
    while !holds() {
        assert!(start.elapsed() < PATIENCE, "never happened: {what}");
        thread::sleep(Duration::from_millis(5));
    }
}

fn is_running(process: &str) -> bool {
    fs::read_to_string(format!("/proc/{process}/stat")).is_ok_and(|stat| !stat.contains(") Z "))
}

fn send(process: u32, signal: Signal) {
    let pid = Pid::from_raw(process as i32).unwrap();
    let _ = kill_process(pid, signal);
}

fn processor_ticks(process: u32) -> u64 {
    let stat = fs::read_to_string(format!("/proc/{process}/stat")).unwrap();
    let fields: Vec<&str> = stat
        .rsplit_once(')')
        .unwrap()
        .1
        .split_whitespace()
        .collect();
    fields[11].parse::<u64>().unwrap() + fields[12].parse::<u64>().unwrap()
}

fn resident_kilobytes(process: u32) -> u64 {
    fs::read_to_string(format!("/proc/{process}/status"))
        .unwrap()
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|value| value.split_whitespace().next()?.parse().ok())
        .unwrap()
}

fn gif(path: &Path, frames: u32, side: u32, delay: u32) {
    let images = (0..frames).map(|index| {
        let shade = (index % 60) as u8 * 4 + 10;
        let image = RgbaImage::from_pixel(side, side, Rgba([shade, shade, shade, 255]));
        Frame::from_parts(image, 0, 0, Delay::from_numer_denom_ms(delay, 1))
    });
    GifEncoder::new_with_speed(File::create(path).unwrap(), 30)
        .encode_frames(images)
        .unwrap();
}

#[test]
fn a_video_moves_in_a_loop_after_the_command_has_returned() {
    let desk = Desk::new();
    desk.start("video.mp4");
    assert!(desk.player().is_some());
    let first = desk.kitty.next_brightest();
    assert!((0..6).all(|_| first <= desk.kitty.next_brightest()));
    desk.kitty.assert_moves();
    let wallpaper = image::open(desk.path("data/cimate/wallpaper.png")).unwrap();
    assert_eq!((wallpaper.width(), wallpaper.height()), (1280, 720));
    assert_eq!(desk.message(), "");
}

#[test]
fn an_animated_gif_moves_too() {
    let desk = Desk::new();
    gif(&desk.path("animation.gif"), 3, 32, 120);
    desk.start("animation.gif");
    desk.kitty.assert_moves();
}

#[test]
fn nothing_runs_after_the_last_kitty_is_closed_and_the_next_one_moves_again() {
    let desk = Desk::new();
    desk.start("video.mp4");
    wait_until("the film is recorded", || desk.film().exists());
    desk.kitty.close();
    desk.assert_everything_ended();
    assert_eq!(desk.message(), "");
    for process in 2..5 {
        let kitty = desk.open_kitty(process);
        desk.resume_in(process);
        kitty.assert_moves();
        assert_eq!(desk.message(), "");
        kitty.close();
        desk.assert_everything_ended();
    }
}

#[test]
fn the_process_of_a_still_image_ends_with_the_last_kitty() {
    let desk = Desk::new();
    desk.still();
    let later = desk.open_kitty(2);
    let player = desk.player().unwrap();
    desk.save(SMALL);
    desk.assert_receives_wallpaper(&later, (640, 360));
    let before = processor_ticks(player);
    thread::sleep(Duration::from_millis(500));
    assert!(processor_ticks(player) <= before + 1);
    desk.kitty.close();
    desk.save(WIDE);
    desk.assert_receives_wallpaper(&later, (800, 600));
    assert_eq!(desk.player(), Some(player));
    later.close();
    desk.assert_everything_ended();
    assert_eq!(desk.message(), "");
}

#[test]
fn a_kitty_opened_while_the_process_is_ending_keeps_it() {
    let desk = Desk::new();
    desk.start("video.mp4");
    let player = desk.player().unwrap();
    let lock = desk.lock_commands();
    desk.kitty.close();
    wait_until("the player wants to end", || desk.is_player_waiting());
    let kitty = desk.open_kitty(2);
    drop(lock);
    kitty.assert_moves();
    assert_eq!(desk.player(), Some(player));
}

#[test]
fn a_kitty_opened_right_after_the_last_one_closed_always_gets_the_wallpaper() {
    let desk = Desk::new();
    desk.still();
    let mut open = desk.open_kitty(2);
    desk.kitty.close();
    for process in 3..30 {
        let next = desk.path(&format!("cimate-{process}"));
        open.close();
        thread::sleep(Duration::from_micros(u64::from(process) * 100));
        open = Kitty::listen(&next, true);
        desk.resume_in(process);
        assert!(desk.player().is_some());
        desk.save(if process % 2 == 0 { SMALL } else { WIDE });
        let size = if process % 2 == 0 {
            (640, 360)
        } else {
            (800, 600)
        };
        assert!(open.receives(size));
    }
}

#[test]
fn a_kitty_that_is_still_starting_is_waited_for() {
    let desk = Desk::new();
    desk.start("video.mp4");
    desk.end_player();
    desk.kitty.close();
    let mut command = Command::new(assert_cmd::cargo::cargo_bin!("cimate"));
    let mut resuming = desk.prepare(command.arg("resume")).spawn().unwrap();
    thread::sleep(Duration::from_millis(300));
    assert!(resuming.try_wait().unwrap().is_none());
    let kitty = desk.open_kitty(1);
    assert!(resuming.wait().unwrap().success());
    kitty.assert_moves();
}

#[test]
fn many_saves_leave_no_files_open_and_no_memory_behind() {
    let desk = Desk::new();
    desk.still();
    let player = desk.player().unwrap();
    let files = || fs::read_dir(format!("/proc/{player}/fd")).unwrap().count();
    let round = |times: u32| {
        for step in 0..times {
            let (text, size) = if step % 2 == 0 {
                (SMALL, (640, 360))
            } else {
                (WIDE, (800, 600))
            };
            desk.save(text);
            assert!(desk.kitty.receives(size));
        }
    };
    round(10);
    let (open, memory) = (files(), resident_kilobytes(player));
    round(60);
    assert_eq!(files(), open);
    let after = resident_kilobytes(player);
    assert!(after < memory + 2048, "{memory} kB grew to {after} kB");
}

#[test]
fn nothing_is_drawn_or_kept_when_kitty_closes_during_the_first_round() {
    let desk = Desk::new();
    let script = FFMPEG.replace(
        "    shade=$((shade + 1))",
        "    shade=$((shade + 1)); [ $shade -lt 3 ] || /usr/bin/sleep 0.5",
    );
    program::install(&desk.path("bin/ffmpeg"), &script);
    desk.ffmpeg_makes(200, 0);
    desk.start("video.mp4");
    let unfinished = desk.path("cache/cimate/film.part");
    assert!(unfinished.exists());
    desk.kitty.close();
    desk.assert_everything_ended();
    assert!(!unfinished.exists());
    desk.ffmpeg_makes(3, 0);
    let kitty = desk.open_kitty(2);
    desk.resume_in(2);
    kitty.assert_moves();
    assert_eq!(desk.message(), "");
}

#[test]
fn a_long_delay_does_not_hide_that_kitty_was_closed() {
    let desk = Desk::new();
    gif(&desk.path("slow.gif"), 2, 32, 600_000);
    desk.start("slow.gif");
    desk.kitty.close();
    desk.assert_everything_ended();
    assert!(!desk.path("cache/cimate/film.part").exists());
}

#[test]
fn every_open_kitty_moves_and_closing_one_does_not_stop_the_others() {
    let desk = Desk::new();
    let earlier = desk.open_kitty(2);
    desk.start("video.mp4");
    let later = desk.open_kitty(3);
    for kitty in [&desk.kitty, &earlier, &later] {
        kitty.assert_moves();
    }
    desk.kitty.close();
    earlier.assert_moves();
    later.assert_moves();
    let refusing = Kitty::listen(&desk.path("cimate-4"), false);
    let unrelated = Kitty::listen(&desk.path("other-5"), true);
    later.assert_moves();
    for kitty in [refusing, unrelated] {
        assert!(kitty.frames.try_recv().is_err());
    }
    assert_eq!(desk.message(), "");
}

#[test]
fn a_kitty_that_does_not_answer_delays_nobody() {
    let desk = Desk::new();
    let _silent = UnixListener::bind(desk.path("cimate-2")).unwrap();
    drop(UnixListener::bind(desk.path("cimate-3")).unwrap());
    desk.start("video.mp4");
    wait_until("the film is recorded", || desk.film().exists());
    desk.kitty.forget_frames();
    desk.kitty.next_brightest();
    wait_until("ten frames arrive in time", || {
        let start = Instant::now();
        for _ in 0..10 {
            desk.kitty.next_brightest();
        }
        start.elapsed() < Duration::from_millis(1400)
    });
}

#[test]
fn a_still_image_stops_the_moving_one_before_it_is_shown() {
    let desk = Desk::new();
    desk.start("video.mp4");
    desk.kitty.next_brightest();
    fs::copy("tests/fixtures/sample.png", desk.path("still.png")).unwrap();
    let moving = desk.player().unwrap();
    desk.start("still.png");
    assert_ne!(desk.player(), Some(moving));
    desk.wait_for_ffmpeg_to_end();
    desk.kitty.forget_frames();
    let silence = desk.kitty.frames.recv_timeout(Duration::from_millis(300));
    assert_eq!(silence, Err(RecvTimeoutError::Timeout));
}

#[test]
fn a_bad_file_leaves_the_moving_wallpaper_running() {
    let desk = Desk::new();
    desk.start("video.mp4");
    let player = desk.player().unwrap();
    fs::write(desk.path("corrupt.png"), b"not an image").unwrap();
    assert_eq!(desk.convert("corrupt.png").status.code(), Some(1));
    assert_eq!(desk.convert("missing.mp4").status.code(), Some(1));
    desk.ffmpeg_makes(0, 1);
    let output = desk.convert("video.mp4");
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("moov atom not found"));
    assert_eq!(desk.player(), Some(player));
}

#[test]
fn many_conversions_at_once_leave_one_player() {
    let desk = Desk::new();
    for _ in 0..3 {
        let program = assert_cmd::cargo::cargo_bin!("cimate");
        let rivals: Vec<_> = (0..4)
            .map(|_| {
                let mut rival = Command::new(program);
                rival.arg("convert").arg(desk.path("video.mp4"));
                desk.prepare(&mut rival)
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap()
            })
            .collect();
        for mut rival in rivals {
            rival.wait().unwrap();
        }
        desk.start("video.mp4");
        let player = desk.player().unwrap();
        let log = fs::read_to_string(desk.path("bin/ffmpeg.log")).unwrap();
        wait_until("one ffmpeg is left", || {
            log.lines().filter(|process| is_running(process)).count() <= 1
        });
        assert_eq!(desk.player(), Some(player));
    }
}

#[test]
fn a_killed_player_leaves_nothing_behind_and_can_be_replaced() {
    let desk = Desk::new();
    for signal in [Signal::TERM, Signal::KILL, Signal::HUP] {
        desk.start("video.mp4");
        send(desk.player().unwrap(), signal);
        desk.assert_everything_ended();
    }
    desk.start("video.mp4");
    let frozen = desk.player().unwrap();
    // It checks the settings after the first frame and holds the lock of the commands meanwhile.
    desk.kitty.forget_frames();
    desk.kitty.next_brightest();
    send(frozen, Signal::STOP);
    desk.start("video.mp4");
    assert_ne!(desk.player(), Some(frozen));
    assert!(!is_running(&frozen.to_string()));
}

#[test]
fn a_changed_setting_applies_to_the_moving_wallpaper() {
    let desk = Desk::new();
    desk.start("video.mp4");
    let bright = (0..3).map(|_| desk.kitty.next_brightest()).max().unwrap();
    let output = desk.cimate(&["config", "brightness", "20"]);
    assert!(output.status.success(), "{output:?}");
    desk.kitty.forget_frames();
    let dim = (0..3).map(|_| desk.kitty.next_brightest()).max().unwrap();
    assert!(dim * 4 < bright, "{dim} and {bright}");
}

#[test]
fn a_failure_during_playback_is_recorded() {
    let desk = Desk::new();
    desk.ffmpeg_makes(3, 69);
    desk.start("video.mp4");
    desk.assert_everything_ended();
    wait_until("the failure is recorded", || {
        desk.message().contains("ffmpeg stopped with")
    });
}

#[test]
fn a_refusing_kitty_is_reported_by_the_command() {
    let desk = Desk::with_kitty(false);
    let output = desk.convert("video.mp4");
    assert_eq!(output.status.code(), Some(1));
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains("not allowed"), "{message}");
    desk.assert_everything_ended();
}

#[test]
fn a_video_with_one_frame_is_a_still_wallpaper() {
    let desk = Desk::new();
    desk.ffmpeg_makes(1, 0);
    desk.start("video.mp4");
    assert_eq!(desk.ffmpeg_starts(), 0);
    let wallpaper = image::open(desk.path("data/cimate/wallpaper.png")).unwrap();
    assert_eq!((wallpaper.width(), wallpaper.height()), (1920, 1080));
}

#[test]
fn memory_depends_neither_on_the_frame_count_nor_on_the_time() {
    let desk = Desk::new();
    let (side, frames) = (1000, 60);
    gif(&desk.path("long.gif"), frames, side, 20);
    let half_of_all_frames = side * side * 4 * frames / 2 / 1024;
    let mut limited = Command::new("/bin/sh");
    limited
        .args(["-c", "ulimit -v \"$1\" && exec \"$2\" convert \"$3\"", "sh"])
        .arg(half_of_all_frames.to_string())
        .arg(assert_cmd::cargo::cargo_bin!("cimate"))
        .arg(desk.path("long.gif"));
    let output = desk.prepare(&mut limited).output().unwrap();
    assert!(output.status.success(), "{output:?}");

    let player = desk.player().unwrap();
    let shown_per_round = 12;
    for _ in 0..shown_per_round {
        desk.kitty.next_brightest();
    }
    let early = resident_kilobytes(player);
    for _ in 0..3 * shown_per_round {
        desk.kitty.next_brightest();
    }
    let late = resident_kilobytes(player);
    assert!(late < early + 4096, "{early} then {late}");
}

#[test]
fn a_recorded_video_moves_without_ffmpeg() {
    let desk = Desk::new();
    desk.start("video.mp4");
    wait_until("the film is recorded", || desk.film().exists());
    desk.wait_for_ffmpeg_to_end();
    let starts = desk.ffmpeg_starts();
    desk.kitty.assert_moves();
    desk.kitty.assert_moves();
    assert!(desk.player().is_some());
    assert_eq!(desk.ffmpeg_starts(), starts);
    assert!(!desk.path("cache/cimate/film.part").exists());

    let recorded = fs::metadata(desk.film()).unwrap().modified().unwrap();
    desk.start("video.mp4");
    desk.wait_for_ffmpeg_to_end();
    desk.kitty.assert_moves();
    let kept = fs::metadata(desk.film()).unwrap().modified().unwrap();
    assert_eq!(kept, recorded);
}

#[test]
fn a_damaged_film_is_recorded_again() {
    let desk = Desk::new();
    desk.start("video.mp4");
    wait_until("the film is recorded", || desk.film().exists());
    let whole = fs::read(desk.film()).unwrap();
    let mut changed = whole.clone();
    changed[whole.len() - 100] ^= 0x55;
    for damaged in [&whole[..whole.len() - 100], &whole[..20], &changed, b""] {
        fs::write(desk.film(), damaged).unwrap();
        desk.start("video.mp4");
        wait_until("the film is whole again", || {
            fs::read(desk.film()).is_ok_and(|film| film == whole)
        });
        desk.kitty.assert_moves();
    }
    assert_eq!(desk.message(), "");
}

#[test]
fn another_video_under_the_same_name_is_not_taken_for_the_old_one() {
    let desk = Desk::new();
    desk.start("video.mp4");
    wait_until("the film is recorded", || desk.film().exists());
    let old = fs::read(desk.film()).unwrap();
    fs::write(desk.path("video.mp4"), b"\0\0\0 ftypisom another").unwrap();
    desk.ffmpeg_makes(4, 0);
    desk.start("video.mp4");
    wait_until("the new film is recorded", || {
        fs::read(desk.film()).is_ok_and(|film| film.len() > old.len())
    });
}

#[test]
fn a_cache_that_cannot_be_written_does_not_stop_the_video() {
    let desk = Desk::new();
    fs::write(desk.path("cache"), b"not a directory").unwrap();
    desk.start("video.mp4");
    desk.kitty.assert_moves();
    assert!(desk.ffmpeg_starts() > 2);

    fs::remove_file(desk.path("cache")).unwrap();
    fs::create_dir_all(desk.path("cache/cimate")).unwrap();
    std::os::unix::fs::symlink("/dev/full", desk.path("cache/cimate/film.part")).unwrap();
    let output = desk.cimate(&["config", "brightness", "90"]);
    assert!(output.status.success(), "{output:?}");
    desk.kitty.assert_moves();
    desk.kitty.assert_moves();
    assert_eq!(desk.message(), "");
}

#[test]
fn a_killed_recording_is_cleared_by_the_next_wallpaper() {
    let desk = Desk::new();
    gif(&desk.path("slow.gif"), 2, 32, 600_000);
    desk.start("slow.gif");
    let unfinished = desk.path("cache/cimate/film.part");
    assert!(unfinished.exists());
    fs::copy("tests/fixtures/sample.png", desk.path("still.png")).unwrap();
    desk.start("still.png");
    assert!(!unfinished.exists());
}

#[test]
fn a_film_of_equal_frames_is_sent_once() {
    let desk = Desk::new();
    program::install(
        &desk.path("bin/ffmpeg"),
        &FFMPEG.replace("shade * 60", "60"),
    );
    desk.start("video.mp4");
    wait_until("the film is recorded", || desk.film().exists());
    desk.kitty.next_brightest();
    let film_start = desk.kitty.frames.recv_timeout(PATIENCE);
    assert!(film_start.is_ok());
    let silence = desk.kitty.frames.recv_timeout(Duration::from_secs(1));
    assert_eq!(silence, Err(RecvTimeoutError::Timeout));
    assert!(desk.player().is_some());
}

#[test]
fn the_frame_rate_is_a_setting() {
    let desk = Desk::new();
    desk.start("video.mp4");
    let output = desk.cimate(&["config", "fps", "2"]);
    assert!(output.status.success(), "{output:?}");
    desk.kitty.forget_frames();
    desk.kitty.next_brightest();
    let start = Instant::now();
    for _ in 0..4 {
        desk.kitty.next_brightest();
    }
    assert!(start.elapsed() > Duration::from_secs(1));
    let arguments = fs::read_to_string(desk.path("bin/ffmpeg.arguments")).unwrap();
    let rates: Vec<_> = arguments
        .lines()
        .filter_map(|line| line.split_once("fps=")?.1.split(',').next())
        .collect();
    assert_eq!(rates.first(), Some(&"10"));
    assert_eq!(rates.last(), Some(&"2"));
}

#[test]
fn the_look_applies_to_the_moving_wallpaper() {
    let desk = Desk::new();
    let script = FFMPEG.replace("921600", &(640 * 160 * 4).to_string());
    program::install(&desk.path("bin/ffmpeg"), &script);
    fs::write(
        desk.path("config/cimate/config.toml"),
        "[color]\nbrightness = 100\n[layout]\nfit = \"contain\"\n[animation]\nspeed = 2\n",
    )
    .unwrap();
    desk.start("video.mp4");
    desk.kitty.assert_moves();

    let output = desk.cimate(&["config", "brightness", "90"]);
    assert!(output.status.success(), "{output:?}");
    desk.kitty.assert_moves();

    let wallpaper = image::open(desk.path("data/cimate/wallpaper.png"))
        .unwrap()
        .into_rgb8();
    let lit_rows = |rows: std::ops::Range<u32>| {
        rows.filter(|&y| (0..1280).any(|x| wallpaper.get_pixel(x, y).0 != [0; 3]))
            .count()
    };
    assert_eq!(lit_rows(0..200) + lit_rows(520..720), 0);
    assert!(lit_rows(200..520) > 0);

    let arguments = fs::read_to_string(desk.path("bin/ffmpeg.arguments")).unwrap();
    assert!(arguments.lines().count() >= 4);
    for line in arguments.lines() {
        assert!(
            line.contains("-vf setpts=PTS/2,fps=10,scale=640:160:flags=bilinear"),
            "{line}"
        );
    }
    assert_eq!(desk.message(), "");
}

#[test]
fn a_still_image_replaces_the_moving_one_in_every_open_kitty() {
    let desk = Desk::new();
    let others = [desk.open_kitty(2), desk.open_kitty(3)];
    let refusing = Kitty::listen(&desk.path("cimate-4"), false);
    let unrelated = Kitty::listen(&desk.path("other-5"), true);
    drop(UnixListener::bind(desk.path("cimate-6")).unwrap());
    desk.start("video.mp4");
    for kitty in &others {
        kitty.assert_moves();
    }

    fs::copy("tests/fixtures/sample.png", desk.path("still.png")).unwrap();
    desk.start("still.png");
    for (setting, value) in [("brightness", "50"), ("size", "640x360"), ("fps", "5")] {
        let wallpaper = fs::read(desk.path("data/cimate/wallpaper.png")).unwrap();
        for kitty in &others {
            assert!(kitty.shows(&wallpaper), "before {setting}");
        }
        let output = desk.cimate(&["config", setting, value]);
        assert!(output.status.success(), "{output:?}");
    }
    desk.wait_for_ffmpeg_to_end();
    for kitty in [refusing, unrelated] {
        assert!(kitty.frames.try_recv().is_err());
    }
}

#[test]
fn a_kitty_that_does_not_answer_holds_a_still_image_up_only_briefly() {
    let desk = Desk::new();
    let _silent = UnixListener::bind(desk.path("cimate-2")).unwrap();
    let other = desk.open_kitty(3);
    fs::copy("tests/fixtures/sample.png", desk.path("still.png")).unwrap();
    let start = Instant::now();
    desk.start("still.png");
    assert!(start.elapsed() < PATIENCE);
    let wallpaper = fs::read(desk.path("data/cimate/wallpaper.png")).unwrap();
    assert!(other.shows(&wallpaper));
}

#[test]
fn a_still_image_set_while_a_video_is_starting_is_what_stays() {
    let desk = Desk::new();
    fs::copy("tests/fixtures/sample.png", desk.path("still.png")).unwrap();
    let start = |name: &str, kitten_waits: &str| {
        let mut command = Command::new(assert_cmd::cargo::cargo_bin!("cimate"));
        command.arg("convert").arg(desk.path(name));
        desk.prepare(&mut command)
            .env("KITTEN_WAITS", kitten_waits)
            .spawn()
            .unwrap()
    };
    let mut video = start("video.mp4", "yes");
    wait_until("the video is starting", || {
        desk.path("bin/kitten.waits").exists()
    });
    let mut still = start("still.png", "");
    thread::sleep(Duration::from_secs(1));
    fs::write(desk.path("bin/kitten.may_go"), "").unwrap();
    assert!(video.wait().unwrap().success());
    assert!(still.wait().unwrap().success());
    desk.wait_for_ffmpeg_to_end();
    let state = fs::read_to_string(desk.path("data/cimate/state")).unwrap();
    assert!(state.ends_with("still.png\n"), "{state}");
}

#[test]
fn still_images_set_at_the_same_time_leave_every_kitty_with_the_last_one() {
    let desk = Desk::new();
    let other = desk.open_kitty(2);
    let shades = [60, 120, 180, 240].map(|shade| {
        let path = desk.path(&format!("{shade}.png"));
        RgbaImage::from_pixel(8, 8, Rgba([shade, shade, shade, 255]))
            .save(&path)
            .unwrap();
        path
    });
    for _ in 0..5 {
        let rivals = shades.each_ref().map(|image| {
            let mut rival = Command::new(assert_cmd::cargo::cargo_bin!("cimate"));
            rival.arg("convert").arg(image);
            desk.prepare(&mut rival)
                .stderr(Stdio::null())
                .spawn()
                .unwrap()
        });
        for mut rival in rivals {
            rival.wait().unwrap();
        }
        let wallpaper = fs::read(desk.path("data/cimate/wallpaper.png")).unwrap();
        assert!(other.shows(&wallpaper));
    }
}

const SMALL: &str = "[wallpaper]\nsize = \"640x360\"\n";
const WIDE: &str = "[wallpaper]\nsize = \"800x600\"\n";
const DIM: &str = "[color]\nbrightness = 20\n";
const DAMAGED: &str = "[color]\nbrightness = 900\n";
const UNCHANGED: &str = "# the same values\n[color]\nbrightness = 100\n";

#[test]
fn a_saved_config_redraws_a_still_image_without_another_convert() {
    let desk = Desk::new();
    desk.still();
    let player = desk.player().unwrap();
    fs::write(desk.config(), SMALL).unwrap();
    assert!(desk.kitty.receives((640, 360)));
    desk.save_by_renaming(&desk.config(), WIDE);
    desk.assert_receives_wallpaper(&desk.kitty, (800, 600));
    assert_eq!(desk.player(), Some(player));
    assert_eq!(desk.message(), "");
}

#[test]
fn a_config_saved_behind_a_link_is_applied() {
    let desk = Desk::new();
    let target = desk.path("dotfiles/cimate.toml");
    fs::create_dir_all(desk.path("dotfiles")).unwrap();
    fs::rename(desk.config(), &target).unwrap();
    std::os::unix::fs::symlink("../../dotfiles/cimate.toml", desk.config()).unwrap();
    desk.still();
    fs::write(&target, SMALL).unwrap();
    assert!(desk.kitty.receives((640, 360)));
    desk.save_by_renaming(&target, WIDE);
    desk.assert_receives_wallpaper(&desk.kitty, (800, 600));
}

#[test]
fn a_config_in_a_replaced_folder_is_applied() {
    let desk = Desk::new();
    desk.still();
    let folder = desk.path("config/cimate");
    fs::create_dir(desk.path("new")).unwrap();
    fs::write(desk.path("new/config.toml"), SMALL).unwrap();
    fs::rename(&folder, desk.path("old")).unwrap();
    fs::rename(desk.path("new"), &folder).unwrap();
    desk.assert_receives_wallpaper(&desk.kitty, (640, 360));
    desk.save(WIDE);
    desk.assert_receives_wallpaper(&desk.kitty, (800, 600));
}

#[test]
fn a_saved_config_changes_the_frames_of_a_video() {
    let desk = Desk::new();
    desk.start("video.mp4");
    let player = desk.player().unwrap();
    let bright = (0..3).map(|_| desk.kitty.next_brightest()).max().unwrap();
    desk.save(DIM);
    desk.kitty.wait_until_dim(bright / 4);
    desk.kitty.assert_moves();
    assert!(desk.brightest_of_wallpaper() <= bright / 4);
    assert_eq!(desk.player(), Some(player));
    assert_eq!(desk.message(), "");
}

#[test]
fn a_damaged_config_keeps_the_still_image_until_it_is_repaired() {
    let desk = Desk::new();
    desk.still();
    let player = desk.player().unwrap();
    desk.save(DAMAGED);
    desk.wait_for_message("from 0 to 100");
    desk.save(SMALL);
    desk.assert_receives_wallpaper(&desk.kitty, (640, 360));
    assert_eq!(desk.player(), Some(player));
}

#[test]
fn a_damaged_config_does_not_stop_a_video() {
    let desk = Desk::new();
    desk.start("video.mp4");
    let player = desk.player().unwrap();
    let bright = (0..3).map(|_| desk.kitty.next_brightest()).max().unwrap();
    desk.save(DAMAGED);
    desk.wait_for_message("from 0 to 100");
    desk.kitty.assert_moves();
    desk.save(DIM);
    desk.kitty.wait_until_dim(bright / 4);
    assert_eq!(desk.player(), Some(player));
}

#[test]
fn a_save_that_changes_nothing_draws_nothing() {
    let desk = Desk::new();
    let modified = || fs::metadata(desk.wallpaper()).unwrap().modified().unwrap();
    desk.start("video.mp4");
    let before = modified();
    desk.save_and_wait_for_the_player(UNCHANGED);
    assert_eq!(modified(), before);
    desk.kitty.assert_moves();

    desk.still();
    desk.kitty.forget_frames();
    let before = modified();
    desk.save_and_wait_for_the_player("[color]\nbrightness = 100\n");
    assert_eq!(modified(), before);
    desk.save(SMALL);
    desk.assert_receives_wallpaper(&desk.kitty, (640, 360));
}

#[test]
fn a_config_damaged_while_a_video_is_starting_is_reported_until_it_is_repaired() {
    let desk = Desk::new();
    let mut command = Command::new(assert_cmd::cargo::cargo_bin!("cimate"));
    command.arg("convert").arg(desk.path("video.mp4"));
    let mut video = desk
        .prepare(&mut command)
        .env("KITTEN_WAITS", "yes")
        .spawn()
        .unwrap();
    wait_until("the video is starting", || {
        desk.path("bin/kitten.waits").exists()
    });
    desk.save(DAMAGED);
    fs::write(desk.path("bin/kitten.may_go"), "").unwrap();
    assert!(video.wait().unwrap().success());
    desk.wait_for_message("from 0 to 100");
    let player = desk.player().unwrap();
    desk.save(UNCHANGED);
    desk.kitty.assert_moves();
    assert_eq!(desk.player(), Some(player));
}

#[test]
fn a_video_that_cannot_go_on_after_a_damaged_config_moves_again_with_the_old_values() {
    let desk = Desk::new();
    desk.start("video.mp4");
    let player = desk.player().unwrap();
    wait_until("the film is recorded", || desk.film().exists());
    desk.save(DAMAGED);
    desk.wait_for_message("from 0 to 100");
    desk.ffmpeg_makes(0, 1);
    fs::write(desk.film(), "").unwrap();
    desk.wait_for_message("moov atom not found");
    desk.ffmpeg_makes(3, 0);
    desk.save(UNCHANGED);
    desk.kitty.assert_moves();
    assert_eq!(desk.player(), Some(player));
}

#[test]
fn a_video_that_became_a_still_image_is_drawn_at_the_next_save() {
    let desk = Desk::new();
    desk.start("video.mp4");
    let player = desk.player().unwrap();
    wait_until("the film is recorded", || desk.film().exists());
    fs::copy("tests/fixtures/sample.png", desk.path("video.mp4")).unwrap();
    fs::write(desk.film(), "").unwrap();
    wait_until("the video has stopped", || {
        desk.kitty
            .frames
            .recv_timeout(Duration::from_secs(1))
            .is_err()
    });
    assert_eq!(desk.player(), Some(player));
    desk.save(UNCHANGED);
    desk.assert_receives_wallpaper(&desk.kitty, (1920, 1080));
}

#[test]
fn a_file_that_cannot_be_drawn_keeps_the_wallpaper_and_the_process() {
    let desk = Desk::new();
    desk.still();
    let player = desk.player().unwrap();
    fs::remove_file(desk.path("still.png")).unwrap();
    desk.save(SMALL);
    desk.wait_for_message("cannot read");
    fs::copy("tests/fixtures/sample.png", desk.path("still.png")).unwrap();
    desk.save(WIDE);
    desk.assert_receives_wallpaper(&desk.kitty, (800, 600));
    assert_eq!(desk.player(), Some(player));
}

#[test]
fn changing_a_setting_from_the_shell_leaves_one_process_and_draws_once() {
    let desk = Desk::new();
    let other = desk.open_kitty(2);
    desk.still();
    let old = desk.player().unwrap();
    desk.assert_receives_wallpaper(&other, (1920, 1080));
    let output = desk.cimate(&["config", "brightness", "50"]);
    assert!(output.status.success(), "{output:?}");
    desk.assert_receives_wallpaper(&other, (1920, 1080));
    wait_until("the old process ended", || !is_running(&old.to_string()));
    assert_ne!(desk.player(), Some(old));

    desk.save(SMALL);
    desk.assert_receives_wallpaper(&desk.kitty, (640, 360));
    desk.assert_receives_wallpaper(&other, (640, 360));
}

#[test]
fn a_setting_that_kitty_refuses_does_not_end_the_process() {
    let desk = Desk::new();
    desk.still();
    fs::write(desk.path("bin/kitten.fails"), "").unwrap();
    let output = desk.cimate(&["config", "brightness", "50"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(desk.player().is_some());
    desk.save(SMALL);
    desk.assert_receives_wallpaper(&desk.kitty, (640, 360));
}

#[test]
fn a_setting_changed_outside_kitty_is_applied_by_the_process() {
    let desk = Desk::new();
    desk.still();
    let player = desk.player().unwrap();
    for (address, size, pixels) in [
        (None, "640x360", (640, 360)),
        (Some("unix:/nowhere/cimate-1"), "800x600", (800, 600)),
    ] {
        let mut command = Command::new(assert_cmd::cargo::cargo_bin!("cimate"));
        command.args(["config", "size", size]);
        desk.prepare(&mut command);
        match address {
            Some(address) => command.env("KITTY_LISTEN_ON", address),
            None => command.env_remove("KITTY_LISTEN_ON"),
        };
        let output = command.output().unwrap();
        assert!(output.status.success(), "{output:?}");
        desk.assert_receives_wallpaper(&desk.kitty, pixels);
        assert_eq!(desk.player(), Some(player));
    }
}

#[test]
fn a_config_written_by_init_is_applied() {
    let desk = Desk::new();
    desk.still();
    fs::remove_file(desk.config()).unwrap();
    fs::write(desk.path("config/cimate/config"), "size=640x360\n").unwrap();
    let output = desk.cimate(&["init"]);
    assert!(output.status.success(), "{output:?}");
    assert!(desk.kitty.receives((640, 360)));
}

#[test]
fn a_second_kitty_is_served_after_the_first_is_closed() {
    let desk = Desk::new();
    desk.still();
    let player = desk.player().unwrap();
    let later = desk.open_kitty(2);
    desk.kitty.close();
    desk.save(SMALL);
    desk.assert_receives_wallpaper(&later, (640, 360));
    desk.save(WIDE);
    desk.assert_receives_wallpaper(&later, (800, 600));
    assert_eq!(desk.player(), Some(player));
}

#[test]
fn a_kitty_that_refuses_does_not_keep_the_process_running() {
    let desk = Desk::new();
    let _refusing = Kitty::listen(&desk.path("cimate-2"), false);
    desk.start("video.mp4");
    desk.kitty.assert_moves();
    desk.kitty.close();
    desk.assert_everything_ended();
}

#[test]
fn a_setting_changed_without_a_kitty_is_applied_when_one_is_opened() {
    let desk = Desk::new();
    desk.start("video.mp4");
    desk.kitty.assert_moves();
    desk.kitty.close();
    desk.assert_everything_ended();

    let mut command = Command::new(assert_cmd::cargo::cargo_bin!("cimate"));
    let output = desk
        .prepare(command.args(["config", "brightness", "20"]))
        .env_remove("KITTY_LISTEN_ON")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");

    let next = desk.open_kitty(2);
    desk.resume_in(2);
    next.wait_until_dim(60);
    next.assert_moves();
}

#[test]
fn a_save_without_a_kitty_is_applied_when_one_is_opened() {
    let desk = Desk::new();
    desk.start("video.mp4");
    let bright = (0..3).map(|_| desk.kitty.next_brightest()).max().unwrap();
    desk.kitty.close();
    desk.assert_everything_ended();
    desk.save(DIM);
    let kitty = desk.open_kitty(2);
    desk.resume_in(2);
    kitty.wait_until_dim(bright / 4);
    kitty.assert_moves();
}

#[test]
fn another_file_replaces_the_process_of_a_still_image() {
    let desk = Desk::new();
    desk.still();
    let first = desk.player().unwrap();
    desk.still();
    assert_ne!(desk.player(), Some(first));
    wait_until("the old process ended", || !is_running(&first.to_string()));
}

#[test]
fn a_still_image_needs_no_way_to_reach_kitty() {
    let desk = Desk::new();
    fs::copy("tests/fixtures/sample.png", desk.path("still.png")).unwrap();
    for address in [None, Some("unix:/nowhere/cimate-1")] {
        let mut command = Command::new(assert_cmd::cargo::cargo_bin!("cimate"));
        command.arg("convert").arg(desk.path("still.png"));
        desk.prepare(&mut command);
        match address {
            Some(address) => command.env("KITTY_LISTEN_ON", address),
            None => command.env_remove("KITTY_LISTEN_ON"),
        };
        let output = command.output().unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(desk.player(), None);
    }
}

#[test]
fn a_video_moves_again_after_a_restart() {
    let desk = Desk::new();
    desk.start("video.mp4");
    let bright = (0..3).map(|_| desk.kitty.next_brightest()).max().unwrap();
    desk.end_player();
    desk.resume();
    let png = desk.kitty.frames.recv_timeout(PATIENCE).unwrap();
    assert!(png == fs::read(desk.wallpaper()).unwrap());
    desk.kitty.assert_moves();
    desk.save(DIM);
    desk.kitty.wait_until_dim(bright / 4);
    assert_eq!(desk.message(), "");
}

#[test]
fn a_config_saved_while_nothing_was_running_is_applied_after_a_restart() {
    let desk = Desk::new();
    desk.still();
    desk.end_player();
    desk.save(SMALL);
    desk.resume();
    desk.assert_receives_wallpaper(&desk.kitty, (640, 360));
    desk.save(WIDE);
    desk.assert_receives_wallpaper(&desk.kitty, (800, 600));
}

#[test]
fn the_script_of_kitty_starts_the_video_without_the_settings_of_the_shell() {
    let desk = Desk::new();
    assert!(desk.cimate(&["init"]).status.success());
    desk.start("video.mp4");
    desk.kitty.assert_moves();
    desk.end_player();
    desk.kitty.close();

    let kitty = desk.open_kitty(process::id());
    let mut script = Command::new(desk.path("config/kitty/cimate.sh"));
    let status = desk
        .prepare(&mut script)
        .env_remove("KITTY_LISTEN_ON")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("XDG_DATA_HOME")
        .env_remove("XDG_CACHE_HOME")
        .env("TMPDIR", desk.directory.path())
        .status()
        .unwrap();
    assert!(status.success());
    kitty.assert_moves();
}

#[test]
fn a_running_process_is_not_started_again() {
    let desk = Desk::new();
    desk.still();
    let player = desk.player().unwrap();
    desk.resume();
    assert_eq!(desk.player(), Some(player));
    desk.save(SMALL);
    desk.assert_receives_wallpaper(&desk.kitty, (640, 360));
}

#[test]
fn several_kitties_opened_at_once_start_one_process() {
    let desk = Desk::new();
    desk.still();
    desk.end_player();
    let rivals: Vec<_> = (0..4)
        .map(|_| {
            let mut rival = Command::new(assert_cmd::cargo::cargo_bin!("cimate"));
            desk.prepare(rival.arg("resume")).spawn().unwrap()
        })
        .collect();
    for mut rival in rivals {
        assert!(rival.wait().unwrap().success());
    }
    desk.assert_receives_wallpaper(&desk.kitty, (1920, 1080));
    desk.save(SMALL);
    desk.assert_receives_wallpaper(&desk.kitty, (640, 360));
}

#[test]
fn a_file_that_is_missing_after_a_restart_is_reported_and_tried_again_at_the_next_save() {
    let desk = Desk::new();
    desk.still();
    let wallpaper = fs::read(desk.wallpaper()).unwrap();
    desk.end_player();
    fs::rename(desk.path("still.png"), desk.path("moved.png")).unwrap();
    desk.resume();
    desk.wait_for_message("cannot read");
    assert!(fs::read(desk.wallpaper()).unwrap() == wallpaper);
    fs::rename(desk.path("moved.png"), desk.path("still.png")).unwrap();
    desk.save(SMALL);
    desk.assert_receives_wallpaper(&desk.kitty, (640, 360));
}

#[test]
fn a_config_damaged_before_a_restart_is_applied_once_it_is_repaired() {
    let desk = Desk::new();
    desk.start("video.mp4");
    desk.end_player();
    desk.save(DAMAGED);
    desk.resume();
    desk.wait_for_message("from 0 to 100");
    desk.save(UNCHANGED);
    desk.kitty.assert_moves();
}

#[test]
fn nothing_is_started_before_the_first_wallpaper() {
    let desk = Desk::new();
    desk.resume();
    assert_eq!(desk.player(), None);
    assert!(!desk.wallpaper().exists());
}

#[test]
fn off_ends_the_video_and_clears_every_kitty() {
    let desk = Desk::new();
    let other = desk.open_kitty(2);
    desk.start("video.mp4");
    desk.kitty.assert_moves();
    other.assert_moves();
    desk.switch("off");
    desk.assert_everything_ended();
    desk.kitty.assert_was_cleared();
    other.assert_was_cleared();
}

#[test]
fn on_plays_the_recorded_video_and_changes_no_file() {
    let desk = Desk::new();
    assert!(desk.cimate(&["init"]).status.success());
    desk.start("video.mp4");
    wait_until("the film is recorded", || desk.film().exists());
    desk.wait_for_ffmpeg_to_end();
    let files = [
        desk.config(),
        desk.path("config/kitty/kitty.conf"),
        desk.path("config/kitty/cimate.conf"),
        desk.path("config/kitty/cimate.sh"),
        desk.wallpaper(),
        desk.film(),
    ];
    let contents = || files.each_ref().map(|path| fs::read(path).unwrap());
    let before = contents();
    let recorded = fs::metadata(desk.film()).unwrap().modified().unwrap();

    desk.switch("off");
    assert!(contents() == before);
    desk.kitty.assert_was_cleared();
    desk.switch("on");
    desk.kitty.assert_moves();
    desk.wait_for_ffmpeg_to_end();
    desk.kitty.assert_moves();
    assert!(contents() == before);
    let kept = fs::metadata(desk.film()).unwrap().modified().unwrap();
    assert_eq!(kept, recorded);
}

#[test]
fn a_kitty_opened_while_off_stays_empty() {
    let desk = Desk::new();
    desk.still();
    desk.switch("off");
    desk.kitty.close();
    let next = desk.open_kitty(2);
    desk.resume_in(2);
    next.assert_was_cleared();
    assert_eq!(desk.player(), None);
}

#[test]
fn a_setting_changed_while_off_is_applied_by_on() {
    let desk = Desk::new();
    desk.still();
    desk.switch("off");
    desk.kitty.forget_frames();
    let wallpaper = fs::read(desk.wallpaper()).unwrap();
    let output = desk.cimate(&["config", "size", "640x360"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(desk.player(), None);
    assert!(desk.kitty.frames.try_recv().is_err());
    assert!(fs::read(desk.wallpaper()).unwrap() == wallpaper);

    desk.switch("on");
    assert!(desk.kitty.receives((640, 360)));
}

#[test]
fn switching_twice_changes_nothing_more() {
    let desk = Desk::new();
    desk.still();
    desk.switch("off");
    desk.switch("off");
    assert_eq!(desk.player(), None);
    desk.switch("on");
    let player = desk.player();
    assert!(player.is_some());
    desk.switch("on");
    assert_eq!(desk.player(), player);
}

#[test]
fn only_a_successful_convert_turns_the_wallpaper_on() {
    let desk = Desk::new();
    desk.still();
    desk.switch("off");
    assert!(!desk.convert("missing.png").status.success());
    desk.resume();
    assert_eq!(desk.player(), None);

    desk.still();
    desk.end_player();
    desk.resume();
    assert!(desk.player().is_some());
}

#[test]
fn the_switch_works_outside_kitty() {
    let desk = Desk::new();
    desk.start("video.mp4");
    desk.kitty.assert_moves();
    let switch = |power: &str| {
        let mut command = Command::new(assert_cmd::cargo::cargo_bin!("cimate"));
        let output = desk
            .prepare(command.arg(power))
            .env_remove("KITTY_LISTEN_ON")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    };
    switch("off");
    desk.assert_everything_ended();
    desk.kitty.assert_was_cleared();
    switch("on");
    desk.kitty.assert_moves();
}

#[test]
fn on_shows_the_last_wallpaper_even_if_its_file_is_missing() {
    let desk = Desk::new();
    desk.still();
    desk.switch("off");
    desk.kitty.forget_frames();
    fs::remove_file(desk.path("still.png")).unwrap();
    desk.switch("on");
    desk.assert_receives_wallpaper(&desk.kitty, (1920, 1080));
    desk.wait_for_message("cannot read");
}

#[test]
fn a_convert_that_kitty_refuses_leaves_the_wallpaper_off() {
    let desk = Desk::new();
    desk.still();
    desk.switch("off");
    desk.kitty.forget_frames();
    fs::write(desk.path("bin/kitten.fails"), "").unwrap();
    assert_eq!(desk.convert("still.png").status.code(), Some(1));
    assert_eq!(desk.player(), None);
    desk.kitty.assert_was_cleared();
    desk.resume();
    assert_eq!(desk.player(), None);
}

#[test]
fn a_shell_that_outlived_its_kitty_switches_the_others() {
    let desk = Desk::new();
    desk.start("video.mp4");
    desk.kitty.assert_moves();
    fs::write(desk.path("bin/kitten.fails"), "").unwrap();
    let switch = |power: &str| {
        let mut command = Command::new(assert_cmd::cargo::cargo_bin!("cimate"));
        let output = desk
            .prepare(command.arg(power))
            .env("KITTY_WINDOW_ID", "1")
            .env("KITTY_LISTEN_ON", "unix:/nowhere/cimate-1")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    };
    switch("off");
    desk.assert_everything_ended();
    desk.kitty.assert_was_cleared();
    switch("on");
    desk.kitty.assert_moves();
}

#[test]
fn a_kitty_that_refuses_does_not_keep_the_others_on() {
    let desk = Desk::new();
    let _refusing = Kitty::listen(&desk.path("cimate-2"), false);
    let _silent = UnixListener::bind(desk.path("cimate-3")).unwrap();
    desk.start("video.mp4");
    desk.kitty.assert_moves();
    let output = desk.cimate(&["off"]);
    assert!(output.status.success(), "{output:?}");
    let warning = String::from_utf8(output.stderr).unwrap();
    assert!(warning.contains("in 2 other running Kitty"), "{warning}");
    desk.assert_everything_ended();
    desk.kitty.assert_was_cleared();
    desk.switch("on");
    desk.kitty.assert_moves();
}

#[test]
fn switching_at_the_same_time_leaves_the_player_as_the_last_switch_says() {
    let desk = Desk::new();
    desk.still();
    for _ in 0..5 {
        let rivals: Vec<_> = ["off", "resume", "on", "resume", "off", "on"]
            .into_iter()
            .map(|argument| {
                let mut rival = Command::new(assert_cmd::cargo::cargo_bin!("cimate"));
                desk.prepare(rival.arg(argument)).spawn().unwrap()
            })
            .collect();
        for mut rival in rivals {
            assert!(rival.wait().unwrap().success());
        }
        let state = fs::read_to_string(desk.path("data/cimate/state")).unwrap();
        assert_eq!(desk.player().is_none(), state.contains("power=off"));
    }
}

fn set_up_ghostty(desk: &Desk) -> Ghostty {
    fs::create_dir_all(desk.path("config/ghostty")).unwrap();
    let output = desk.cimate(&["init", "ghostty"]);
    assert!(output.status.success(), "{output:?}");
    Ghostty::open(&desk.path("open"), &desk.path("config"))
}

fn ghostty_frame(desk: &Desk) -> Option<Vec<u8>> {
    let text = fs::read_to_string(desk.path("run/cimate/ghostty.conf")).ok()?;
    let path = text.lines().next()?.strip_prefix("background-image = ")?;
    fs::read(path).ok()
}

fn next_ghostty_frames(desk: &Desk, count: usize) -> Vec<Vec<u8>> {
    let mut frames: Vec<Vec<u8>> = Vec::new();
    let start = Instant::now();
    while frames.len() < count {
        assert!(start.elapsed() < PATIENCE, "only {} frames", frames.len());
        if let Some(frame) = ghostty_frame(desk)
            && frames.last() != Some(&frame)
        {
            frames.push(frame);
        }
        thread::sleep(Duration::from_millis(5));
    }
    frames
}

#[test]
fn ghostty_gets_the_same_ascii_frames_as_kitty() {
    let desk = Desk::new();
    let ghostty = set_up_ghostty(&desk);
    desk.start("video.mp4");
    let frames = next_ghostty_frames(&desk, 6);
    ghostty.wait_for_reload_after(3);
    let mut unseen = frames;
    while !unseen.is_empty() {
        let of_kitty = desk.kitty.frames.recv_timeout(PATIENCE).unwrap();
        unseen.retain(|frame| *frame != of_kitty);
    }
}

#[test]
fn ghostty_is_not_reloaded_more_than_five_times_a_second() {
    let desk = Desk::new();
    let ghostty = set_up_ghostty(&desk);
    desk.save("[wallpaper]\nfps = 30\n");
    desk.start("video.mp4");
    ghostty.wait_for_reload_after(3);
    let before = ghostty.reloads();
    let start = Instant::now();
    thread::sleep(Duration::from_secs(1));
    let reloads = ghostty.reloads() - before;
    let most = start.elapsed().as_millis() / 200 + 2;
    assert!(reloads as u128 <= most, "{reloads} reloads");
}

#[test]
fn a_still_image_and_off_end_the_motion_in_ghostty() {
    let desk = Desk::new();
    let _ghostty = set_up_ghostty(&desk);
    for end in ["still", "off"] {
        desk.start("video.mp4");
        next_ghostty_frames(&desk, 2);
        if end == "still" {
            desk.still();
        } else {
            desk.switch("off");
        }
        thread::sleep(Duration::from_millis(300));
        assert!(!desk.path("run/cimate").exists(), "{end}");
    }
}

#[test]
fn only_the_latest_frames_are_kept_for_ghostty() {
    let desk = Desk::new();
    let _ghostty = set_up_ghostty(&desk);
    gif(&desk.path("many.gif"), 12, 40, 200);
    desk.start("many.gif");
    next_ghostty_frames(&desk, 9);
    let files = fs::read_dir(desk.path("run/cimate")).unwrap().count();
    assert!(files <= 9, "{files} files");
}

#[test]
fn a_frame_skipped_for_ghostty_is_shown_as_soon_as_allowed() {
    let desk = Desk::new();
    let _ghostty = set_up_ghostty(&desk);
    let mut encoder = GifEncoder::new(File::create(desk.path("uneven.gif")).unwrap());
    for (shade, delay) in [(60, 110), (250, 600_000)] {
        let picture = RgbaImage::from_pixel(40, 40, Rgba([shade, shade, shade, 255]));
        let delay = Delay::from_numer_denom_ms(delay, 1);
        encoder
            .encode_frame(Frame::from_parts(picture, 0, 0, delay))
            .unwrap();
    }
    drop(encoder);
    desk.start("uneven.gif");
    let bright = |png: Vec<u8>| {
        let frame = image::load_from_memory(&png).unwrap().into_rgb8();
        frame.into_raw().into_iter().max() > Some(200)
    };
    wait_until("Ghostty got the last frame", || {
        ghostty_frame(&desk).is_some_and(bright)
    });
}

#[test]
fn frames_that_cannot_be_written_for_ghostty_do_not_stop_kitty() {
    let desk = Desk::new();
    let _ghostty = set_up_ghostty(&desk);
    fs::write(desk.path("run/cimate"), "in the way").unwrap();
    desk.start("video.mp4");
    desk.kitty.assert_moves();
    desk.wait_for_message("run/cimate");
}

#[test]
fn a_video_that_fails_gives_ghostty_its_still_image_back() {
    let desk = Desk::new();
    let ghostty = set_up_ghostty(&desk);
    desk.ffmpeg_makes(3, 69);
    desk.start("video.mp4");
    desk.assert_everything_ended();
    ghostty.wait_until_still();
    assert!(!desk.path("run/cimate").exists());
}

#[test]
fn a_video_that_cannot_go_on_after_a_damaged_config_stands_still_in_ghostty() {
    let desk = Desk::new();
    let ghostty = set_up_ghostty(&desk);
    desk.start("video.mp4");
    wait_until("the film is recorded", || desk.film().exists());
    desk.save(DAMAGED);
    desk.wait_for_message("from 0 to 100");
    desk.ffmpeg_makes(0, 1);
    fs::write(desk.film(), "").unwrap();
    desk.wait_for_message("moov atom not found");
    ghostty.wait_until_still();
    assert!(desk.player().is_some());
}

#[test]
fn a_save_reaches_ghostty_without_a_kitty_and_nothing_stays_after_it() {
    let desk = Desk::new();
    let mut ghostty = set_up_ghostty(&desk);
    desk.kitty.close();
    desk.still();
    ghostty.wait_for_reload_after(0);
    assert!(desk.player().is_some());

    let reloads = ghostty.reloads();
    desk.save("[color]\nbrightness = 40\n");
    ghostty.wait_for_reload_after(reloads);

    ghostty.close();
    desk.assert_everything_ended();
}

#[test]
fn a_video_moves_in_ghostty_without_a_kitty() {
    let desk = Desk::new();
    let mut ghostty = set_up_ghostty(&desk);
    desk.kitty.close();
    desk.start("video.mp4");
    let player = desk.player().unwrap();
    next_ghostty_frames(&desk, 5);

    let kitty = desk.open_kitty(2);
    kitty.assert_moves();
    kitty.close();
    next_ghostty_frames(&desk, 5);
    assert_eq!(desk.player(), Some(player));

    ghostty.close();
    desk.assert_everything_ended();
    assert!(!desk.path("run/cimate").exists());
}

#[test]
fn a_long_delay_does_not_hide_that_ghostty_was_closed() {
    let desk = Desk::new();
    let mut ghostty = set_up_ghostty(&desk);
    desk.kitty.close();
    gif(&desk.path("slow.gif"), 2, 40, 600_000);
    desk.start("slow.gif");
    next_ghostty_frames(&desk, 1);
    ghostty.close();
    desk.assert_everything_ended();
}

#[test]
fn without_a_runtime_folder_ghostty_shows_the_first_frame() {
    let desk = Desk::new();
    let ghostty = set_up_ghostty(&desk);
    desk.kitty.close();
    fs::remove_dir(desk.path("run")).unwrap();
    desk.start("video.mp4");
    ghostty.wait_for_reload_after(0);
    desk.wait_for_ffmpeg_to_end();
    let starts = desk.ffmpeg_starts();
    thread::sleep(Duration::from_millis(200));
    assert_eq!(desk.ffmpeg_starts(), starts);
    desk.open_kitty(2).assert_moves();
}

#[test]
fn off_and_on_reach_both_terminals() {
    let desk = Desk::new();
    let ghostty = set_up_ghostty(&desk);
    desk.still();
    ghostty.wait_for_reload_after(0);

    let reloads = ghostty.reloads();
    desk.switch("off");
    ghostty.wait_for_reload_after(reloads);
    desk.kitty.assert_was_cleared();
    desk.assert_everything_ended();

    let reloads = ghostty.reloads();
    desk.switch("on");
    ghostty.wait_for_reload_after(reloads);
    assert!(desk.kitty.shows(&fs::read(desk.wallpaper()).unwrap()));
    assert!(desk.player().is_some());
}
