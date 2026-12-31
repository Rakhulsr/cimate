use std::{
    fs,
    net::Shutdown,
    os::{fd::OwnedFd, unix::net::UnixStream},
};

use assert_cmd::{Command, cargo::cargo_bin_cmd};
use predicates::prelude::*;

use super::{
    files::{ANIMATED, STILL},
    sandbox::Sandbox,
};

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
        &["--theme", "airy"],
        &["-t", "airy"],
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
        .stderr(predicate::str::contains("cimate init kitty"));
    assert!(!sandbox.wallpaper().exists());
    assert!(!sandbox.state().exists());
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
    assert!(!sandbox.state().exists());
}

#[test]
fn a_closed_output_is_an_error_and_not_a_panic() {
    let sandbox = Sandbox::new();
    let (reader, writer) = UnixStream::pair().unwrap();
    reader.shutdown(Shutdown::Both).unwrap();
    let output = std::process::Command::new(assert_cmd::cargo::cargo_bin!("cimate"))
        .arg("config")
        .env("XDG_CONFIG_HOME", sandbox.path("config"))
        .env("XDG_DATA_HOME", sandbox.path("data"))
        .stdout(OwnedFd::from(writer))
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
        .stderr(predicate::str::contains("cimate init kitty"));
    assert!(sandbox.wallpaper().exists());
}

#[test]
fn a_wallpaper_whose_file_cannot_be_remembered_comes_back() {
    let sandbox = Sandbox::with_kitten(0);
    let image = sandbox.path("two\nlines.png");
    fs::copy(STILL, &image).unwrap();
    sandbox.convert(&image).assert().success();
    sandbox.cimate(&["off"]).assert().success();
    sandbox.cimate(&["on"]).assert().success();
    assert_eq!(fs::read_to_string(sandbox.state()).unwrap(), "");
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
fn bad_images_leave_the_wallpaper_and_the_last_image_alone() {
    let sandbox = Sandbox::with_kitten(0);
    sandbox.convert(STILL).assert().success();
    let state = fs::read(sandbox.state()).unwrap();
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
    assert_eq!(fs::read(sandbox.state()).unwrap(), state);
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
