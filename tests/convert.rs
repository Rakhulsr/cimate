mod sandbox;

use std::{
    fs,
    path::PathBuf,
    time::{Duration, SystemTime},
};

use assert_cmd::{Command, cargo::cargo_bin_cmd};
use predicates::prelude::*;

use sandbox::Sandbox;

const STILL: &str = "tests/fixtures/sample.png";
const ANIMATED: &str = "tests/fixtures/sample.gif";

fn kitty(sandbox: &Sandbox, name: &str) -> PathBuf {
    sandbox.path("config/kitty").join(name)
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
        .stderr(predicate::str::contains("cimate init"));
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
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let output = std::process::Command::new(assert_cmd::cargo::cargo_bin!("cimate"))
        .arg("config")
        .env("XDG_CONFIG_HOME", sandbox.path("config"))
        .env("XDG_DATA_HOME", sandbox.path("data"))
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
fn there_is_nothing_to_turn_on_before_the_first_wallpaper() {
    let sandbox = Sandbox::new();
    sandbox
        .cimate(&["on"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("cimate convert"));
}

#[test]
fn the_switch_is_remembered_without_a_kitty() {
    let sandbox = Sandbox::with_kitten(0);
    sandbox.convert(STILL).assert().success();
    let on = fs::read(sandbox.state()).unwrap();
    fs::remove_file(sandbox.path("kitten.log")).unwrap();

    sandbox.cimate(&["off"]).assert().success();
    assert_ne!(fs::read(sandbox.state()).unwrap(), on);
    sandbox.cimate(&["on"]).assert().success();
    assert_eq!(fs::read(sandbox.state()).unwrap(), on);
    assert!(sandbox.kitten_arguments().is_empty());
}

#[test]
fn a_kitty_without_a_socket_is_switched_through_kitten() {
    let sandbox = Sandbox::with_kitten(0);
    sandbox.convert(STILL).assert().success();
    let wallpaper = sandbox.wallpaper().display().to_string();
    let empty = sandbox.path("data/cimate/empty.png");
    for (switch, shown) in [("off", empty.to_str().unwrap()), ("on", &wallpaper)] {
        sandbox
            .cimate(&[switch])
            .env("KITTY_WINDOW_ID", "1")
            .assert()
            .success();
        let arguments = sandbox.kitten_arguments();
        assert!(arguments.contains(&"--configured".to_owned()));
        assert_eq!(arguments.last().map(String::as_str), Some(shown));
    }
    let empty = image::open(empty).unwrap().into_rgba8();
    assert!(empty.pixels().all(|pixel| pixel[3] == 0));
}

#[test]
fn a_kitty_that_keeps_the_wallpaper_is_reported() {
    let sandbox = Sandbox::with_kitten(1);
    sandbox
        .cimate(&["off"])
        .env("KITTY_WINDOW_ID", "1")
        .assert()
        .code(1)
        .stderr(predicate::str::contains("did not remove the wallpaper"));
    assert_eq!(fs::read_to_string(sandbox.state()).unwrap(), "power=off\n");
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
fn a_damaged_settings_file_changes_nothing() {
    let sandbox = Sandbox::with_kitten(0);
    sandbox.convert(STILL).assert().success();
    let wallpaper = fs::read(sandbox.wallpaper()).unwrap();
    fs::create_dir_all(sandbox.path("config/cimate")).unwrap();
    for (text, hint) in [
        ("[color]\nbrightness = 900\n", "from 0 to 100"),
        ("[wallpaper]\nsize = \"4k\"\n", "from 640x360"),
        ("[wallpaper]\nfsp = 5\n", "fsp"),
        ("theme = \"none\"\n", "chunky"),
        ("[ascii]\npixel_size = 0\n", "from 1"),
        ("[ascii]\ncustom_chars = \" ░\"\n", "printable ASCII"),
        ("brightness=", "brightness="),
    ] {
        fs::write(sandbox.settings(), text).unwrap();
        for arguments in [
            &["config"][..],
            &["config", "fps", "5"],
            &["convert", STILL],
        ] {
            sandbox.cimate(arguments).assert().code(1).stderr(
                predicate::str::contains(sandbox.settings().to_str().unwrap())
                    .and(predicate::str::contains(hint)),
            );
        }
        assert_eq!(fs::read_to_string(sandbox.settings()).unwrap(), text);
    }
    assert_eq!(fs::read(sandbox.wallpaper()).unwrap(), wallpaper);
}

#[test]
fn init_writes_its_own_kitty_file_and_includes_it_once() {
    let sandbox = Sandbox::new();
    fs::create_dir_all(kitty(&sandbox, "")).unwrap();
    fs::write(kitty(&sandbox, "kitty.conf"), "font_size 11.5").unwrap();

    for _ in 0..2 {
        sandbox.cimate(&["init"]).assert().success();
    }

    assert_eq!(
        fs::read_to_string(kitty(&sandbox, "kitty.conf")).unwrap(),
        "font_size 11.5\ninclude cimate.conf\n"
    );
    assert_eq!(
        fs::read_to_string(kitty(&sandbox, "kitty.conf.cimate-bak")).unwrap(),
        "font_size 11.5"
    );
    let own = fs::read_to_string(kitty(&sandbox, "cimate.conf")).unwrap();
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
            "geninclude cimate.sh",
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
    let files = ["cimate.conf", "kitty.conf"].map(|name| kitty(&sandbox, name));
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
    let current = fs::read(kitty(&sandbox, "cimate.conf")).unwrap();
    fs::write(kitty(&sandbox, "cimate.conf"), "background_tint 0.9\n").unwrap();
    sandbox.cimate(&["init"]).assert().success();
    assert_eq!(fs::read(kitty(&sandbox, "cimate.conf")).unwrap(), current);
}

#[test]
fn init_works_without_an_existing_kitty_config() {
    let sandbox = Sandbox::new();
    sandbox.cimate(&["init"]).assert().success();
    assert_eq!(
        fs::read_to_string(kitty(&sandbox, "kitty.conf")).unwrap(),
        "include cimate.conf\n"
    );
    assert!(!kitty(&sandbox, "kitty.conf.cimate-bak").exists());
}
