use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use assert_cmd::{Command, cargo::cargo_bin_cmd};
use predicates::prelude::*;

const STILL: &str = "tests/fixtures/sample.png";
const ANIMATED: &str = "tests/fixtures/sample.gif";

struct Sandbox {
    directory: tempfile::TempDir,
}

impl Sandbox {
    fn new() -> Self {
        Self {
            directory: tempfile::tempdir().unwrap(),
        }
    }

    fn with_kitten(exit_code: u8) -> Self {
        let sandbox = Self::new();
        let kitten = sandbox.path("kitten");
        let script =
            format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$KITTEN_LOG\"\nexit {exit_code}\n");
        fs::write(&kitten, script).unwrap();
        fs::set_permissions(&kitten, fs::Permissions::from_mode(0o755)).unwrap();
        sandbox
    }

    fn path(&self, name: &str) -> PathBuf {
        self.directory.path().join(name)
    }

    fn kitty(&self, name: &str) -> PathBuf {
        self.path("config/kitty").join(name)
    }

    fn settings(&self) -> PathBuf {
        self.path("config/cimate/config")
    }

    fn cimate(&self, arguments: &[&str]) -> Command {
        let mut command = cargo_bin_cmd!("cimate");
        self.isolate(command.args(arguments));
        command
    }

    fn isolate<'a>(&self, command: &'a mut Command) -> &'a mut Command {
        command
            .env("XDG_DATA_HOME", self.path("data"))
            .env("XDG_CONFIG_HOME", self.path("config"))
            .env("XDG_CACHE_HOME", self.path("cache"))
            .env("HOME", self.path("home"))
            .env_remove("KITTY_CONFIG_DIRECTORY")
            .env_remove("KITTY_LISTEN_ON")
            .env("PATH", self.directory.path())
            .env("KITTEN_LOG", self.path("kitten.log"))
    }

    fn convert(&self, image: impl AsRef<Path>) -> Command {
        let mut command = self.cimate(&["convert"]);
        command.arg(image.as_ref());
        command
    }

    fn wallpaper(&self) -> PathBuf {
        self.path("data/cimate/wallpaper.png")
    }

    fn picture(&self) -> image::RgbImage {
        image::open(self.wallpaper()).unwrap().into_rgb8()
    }

    fn kitten_arguments(&self) -> Vec<String> {
        fs::read_to_string(self.path("kitten.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

#[test]
fn convert_takes_nothing_but_an_image_path() {
    for extra in [
        &["-o", "out.png"][..],
        &["--width", "80"],
        &["--charset", "dense"],
        &["--invert"],
        &["--color", "always"],
        &["--effect", "wave"],
        &["--preset", "4k"],
        &["--fps", "30"],
        &[STILL],
    ] {
        cargo_bin_cmd!("cimate")
            .args(["convert", STILL])
            .args(extra)
            .assert()
            .code(2)
            .stdout(predicate::str::is_empty());
    }
    cargo_bin_cmd!("cimate").arg("convert").assert().code(2);
}

#[test]
fn there_are_no_other_commands() {
    for argument in ["animate", "wallpaper", "redraw", "help"] {
        cargo_bin_cmd!("cimate").arg(argument).assert().code(2);
    }
}

#[test]
fn version_is_the_one_being_released() {
    cargo_bin_cmd!("cimate")
        .arg("--version")
        .assert()
        .success()
        .stdout(concat!("cimate ", env!("CARGO_PKG_VERSION"), "\n"));
}

#[test]
fn convert_saves_the_wallpaper_and_gives_it_to_every_kitty_window() {
    for name in ["still.png", "still.gif", "still.webp"] {
        let sandbox = Sandbox::with_kitten(0);
        let still = sandbox.path(name);
        image::open(STILL)
            .unwrap()
            .into_rgba8()
            .save(&still)
            .unwrap();
        sandbox
            .convert(&still)
            .assert()
            .success()
            .stderr(predicate::str::is_empty());

        assert_eq!(sandbox.picture().dimensions(), (1920, 1080));
        assert_eq!(
            sandbox.kitten_arguments(),
            [
                "@",
                "set-background-image",
                "--all",
                "--configured",
                "--layout",
                "cscaled",
                sandbox.wallpaper().to_str().unwrap(),
            ]
        );
    }
}

#[test]
fn a_moving_wallpaper_without_a_way_to_reach_kitty_changes_nothing() {
    let sandbox = Sandbox::with_kitten(0);
    sandbox
        .convert(ANIMATED)
        .assert()
        .code(1)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("cimate init"));
    assert!(!sandbox.wallpaper().exists());
    assert!(!sandbox.settings().exists());
    assert!(sandbox.kitten_arguments().is_empty());
}

#[test]
fn a_video_without_ffmpeg_changes_nothing() {
    let sandbox = Sandbox::with_kitten(0);
    let video = sandbox.path("video.mp4");
    fs::write(&video, b"\0\0\0 ftypisom").unwrap();
    sandbox
        .convert(&video)
        .assert()
        .code(1)
        .stderr(predicate::str::contains("cannot run ffmpeg"));
    assert!(!sandbox.wallpaper().exists());
    assert!(!sandbox.settings().exists());
}

#[test]
fn a_closed_output_is_an_error_and_not_a_panic() {
    let sandbox = Sandbox::new();
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let output = std::process::Command::new(assert_cmd::cargo::cargo_bin!("cimate"))
        .arg("config")
        .env("XDG_CONFIG_HOME", sandbox.path("config"))
        .stdout(writer)
        .stderr(std::process::Stdio::piped())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(!String::from_utf8_lossy(&output.stderr).contains("panicked"));
}

#[test]
fn a_refusing_kitty_keeps_the_wallpaper_and_says_what_to_do() {
    let sandbox = Sandbox::with_kitten(1);
    sandbox
        .convert(STILL)
        .assert()
        .code(1)
        .stderr(predicate::str::contains("cimate init"));
    assert!(sandbox.wallpaper().exists());
}

#[test]
fn a_missing_kitten_keeps_the_wallpaper() {
    let sandbox = Sandbox::new();
    sandbox
        .convert(STILL)
        .assert()
        .code(1)
        .stderr(predicate::str::contains("cannot run kitten"));
    assert!(sandbox.wallpaper().exists());
}

#[test]
fn bad_images_leave_the_wallpaper_and_settings_alone() {
    let sandbox = Sandbox::with_kitten(0);
    sandbox.convert(STILL).assert().success();
    let settings = fs::read(sandbox.settings()).unwrap();
    let wallpaper = fs::read(sandbox.wallpaper()).unwrap();
    fs::remove_file(sandbox.path("kitten.log")).unwrap();
    fs::write(sandbox.path("corrupt.png"), b"not an image").unwrap();

    for (image, message) in [
        ("missing.png", "cannot read missing.png"),
        (
            sandbox.path("corrupt.png").to_str().unwrap(),
            "cannot decode",
        ),
    ] {
        sandbox
            .convert(image)
            .assert()
            .code(1)
            .stderr(predicate::str::contains(message));
    }
    assert_eq!(fs::read(sandbox.settings()).unwrap(), settings);
    assert_eq!(fs::read(sandbox.wallpaper()).unwrap(), wallpaper);
    assert!(sandbox.kitten_arguments().is_empty());
}

#[cfg(target_os = "linux")]
#[test]
fn a_large_photo_is_never_held_in_memory_twice() {
    let sandbox = Sandbox::with_kitten(0);
    let photo = sandbox.path("photo.png");
    image::RgbImage::from_pixel(6000, 4000, image::Rgb([200, 90, 40]))
        .save(&photo)
        .unwrap();
    let photo_kilobytes = 6000 * 4000 * 3 / 1024;

    let mut limited = Command::new("/bin/sh");
    limited
        .args(["-c", "ulimit -v \"$1\" && exec \"$2\" convert \"$3\"", "sh"])
        .arg((photo_kilobytes * 2).to_string())
        .arg(assert_cmd::cargo::cargo_bin!("cimate"))
        .arg(&photo);
    sandbox.isolate(&mut limited).assert().success();
}

#[test]
fn changing_a_setting_redraws_the_last_image() {
    let brightest = |sandbox: &Sandbox| sandbox.picture().into_raw().into_iter().max().unwrap();
    let sandbox = Sandbox::with_kitten(0);
    sandbox.convert(STILL).assert().success();
    let dim = brightest(&sandbox);
    fs::remove_file(sandbox.path("kitten.log")).unwrap();

    sandbox
        .cimate(&["config", "brightness", "100"])
        .assert()
        .success();
    assert!(brightest(&sandbox) > dim * 3);
    assert!(!sandbox.kitten_arguments().is_empty());

    sandbox
        .cimate(&["config", "size", "640x360"])
        .assert()
        .success();
    assert_eq!(sandbox.picture().dimensions(), (640, 360));
}

#[test]
fn a_setting_is_remembered_before_any_image() {
    let sandbox = Sandbox::new();
    sandbox
        .cimate(&["config", "size", "2560x1440"])
        .assert()
        .success();
    sandbox
        .cimate(&["config"])
        .assert()
        .success()
        .stdout("brightness 15\nsize 2560x1440\nfps 10\n");
    assert!(!sandbox.wallpaper().exists());
}

#[test]
fn config_shows_the_defaults() {
    Sandbox::new()
        .cimate(&["config"])
        .assert()
        .success()
        .stdout("brightness 15\nsize 1920x1080\nfps 10\n");
}

#[test]
fn values_outside_the_documented_range_change_nothing() {
    let sandbox = Sandbox::new();
    for arguments in [
        &["config", "brightness", "101"][..],
        &["config", "brightness", "-1"],
        &["config", "brightness", "half"],
        &["config", "scale", "fill"],
        &["config", "size", "639x360"],
        &["config", "size", "640x359"],
        &["config", "size", "7681x4320"],
        &["config", "size", "1920"],
        &["config", "fps", "0"],
        &["config", "fps", "31"],
        &["config", "fps", "fast"],
    ] {
        sandbox.cimate(arguments).assert().code(2);
    }
    assert!(!sandbox.settings().exists());
}

#[test]
fn a_damaged_settings_file_is_reported() {
    let sandbox = Sandbox::new();
    fs::create_dir_all(sandbox.path("config/cimate")).unwrap();
    fs::write(sandbox.settings(), "brightness=900\n").unwrap();
    sandbox
        .cimate(&["config"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("invalid setting"));
}

#[test]
fn init_writes_its_own_kitty_file_and_includes_it_once() {
    let sandbox = Sandbox::new();
    fs::create_dir_all(sandbox.kitty("")).unwrap();
    fs::write(sandbox.kitty("kitty.conf"), "font_size 11.5").unwrap();

    for _ in 0..2 {
        sandbox.cimate(&["init"]).assert().success();
    }

    assert_eq!(
        fs::read_to_string(sandbox.kitty("kitty.conf")).unwrap(),
        "font_size 11.5\ninclude cimate.conf\n"
    );
    assert_eq!(
        fs::read_to_string(sandbox.kitty("kitty.conf.cimate-bak")).unwrap(),
        "font_size 11.5"
    );
    let own = fs::read_to_string(sandbox.kitty("cimate.conf")).unwrap();
    let settings: Vec<&str> = own
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    let picture = format!("background_image {}", sandbox.wallpaper().display());
    assert_eq!(
        settings,
        [
            "allow_remote_control password",
            "remote_control_password \"\" set-background-image",
            "listen_on unix:cimate",
            picture.as_str(),
            "background_image_layout cscaled",
            "background_image_linear yes",
            "resize_debounce_time 0",
            "background_tint 0.0",
        ]
    );
}

#[test]
fn repeating_init_writes_nothing_so_kitty_keeps_its_zoom() {
    let sandbox = Sandbox::new();
    sandbox.cimate(&["init"]).assert().success();
    let files = ["cimate.conf", "kitty.conf"].map(|name| sandbox.kitty(name));
    let long_ago = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    for file in &files {
        fs::File::options()
            .write(true)
            .open(file)
            .unwrap()
            .set_modified(long_ago)
            .unwrap();
    }

    sandbox.cimate(&["init"]).assert().success();
    for file in &files {
        let modified = fs::metadata(file).unwrap().modified().unwrap();
        assert_eq!(modified, long_ago, "{}", file.display());
    }
}

#[test]
fn init_replaces_an_outdated_file_of_its_own() {
    let sandbox = Sandbox::new();
    sandbox.cimate(&["init"]).assert().success();
    let current = fs::read(sandbox.kitty("cimate.conf")).unwrap();
    fs::write(sandbox.kitty("cimate.conf"), "background_tint 0.9\n").unwrap();
    sandbox.cimate(&["init"]).assert().success();
    assert_eq!(fs::read(sandbox.kitty("cimate.conf")).unwrap(), current);
}

#[test]
fn init_works_without_an_existing_kitty_config() {
    let sandbox = Sandbox::new();
    sandbox.cimate(&["init"]).assert().success();
    assert_eq!(
        fs::read_to_string(sandbox.kitty("kitty.conf")).unwrap(),
        "include cimate.conf\n"
    );
    assert!(!sandbox.kitty("kitty.conf.cimate-bak").exists());
}
