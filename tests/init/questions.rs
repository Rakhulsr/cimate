use std::{
    fs::{self, File},
    os::unix::fs::MetadataExt,
    process,
    time::{Duration, SystemTime},
};

use assert_cmd::{Command, cargo::cargo_bin};
use cimate::config::source::TEMPLATE;
use predicates::prelude::*;

use super::{
    files::{STILL, kitty, names, settings, write},
    sandbox::Sandbox,
    terminal::{
        BACKSPACE, BRIGHTNESS, CONTROL_C, ENTER, ESCAPE, FPS, HIDE_CURSOR, SHOW_CURSOR, SIZE,
        THEME, Terminal,
    },
};

#[test]
fn enter_all_the_way_gives_the_default_settings() {
    let sandbox = Sandbox::new();
    let mut terminal = Terminal::init(&sandbox);
    for question in [THEME, SIZE, FPS, BRIGHTNESS] {
        terminal.answer(question, 0);
    }
    let (status, output) = terminal.finish();
    assert!(status.success(), "{output}");
    assert!(output.contains("(recommended)"), "{output}");
    assert!(output.contains("cimate convert"), "{output}");
    assert_eq!(settings(&sandbox), TEMPLATE);
    assert!(kitty(&sandbox, "cimate.conf").exists());
    assert_eq!(
        fs::read_to_string(kitty(&sandbox, "kitty.conf")).unwrap(),
        "include cimate.conf\n"
    );
}

#[test]
fn an_arrow_picks_another_value_and_changes_only_that_line() {
    let sandbox = Sandbox::new();
    sandbox.cimate(&["init"]).assert().success();
    let mut terminal = Terminal::init(&sandbox);
    terminal.answer(THEME, 0);
    terminal.answer(SIZE, 0);
    terminal.answer(FPS, 1);
    terminal.answer(BRIGHTNESS, 0);
    let (status, output) = terminal.finish();
    assert!(status.success(), "{output}");
    assert_eq!(settings(&sandbox), TEMPLATE.replace("fps = 10", "fps = 5"));
}

#[test]
fn cancelling_changes_nothing() {
    for key in [CONTROL_C, ESCAPE] {
        let sandbox = Sandbox::new();
        let mut terminal = Terminal::init(&sandbox);
        terminal.answer(THEME, 1);
        terminal.answer(SIZE, 1);
        terminal.wait_for(FPS);
        terminal.press(key);
        let (status, output) = terminal.finish();
        assert_eq!(status.code(), Some(1), "{output}");
        assert!(output.contains("nothing was changed"), "{output}");
        assert!(output.rfind(SHOW_CURSOR) > output.rfind(HIDE_CURSOR));
        assert!(!sandbox.settings().exists());
        assert!(!kitty(&sandbox, "").exists());
    }
}

#[test]
fn cancelling_leaves_old_settings_where_they_are() {
    let sandbox = Sandbox::new();
    let old = write(&sandbox, "config/cimate/config", "brightness=40\n");
    let mut terminal = Terminal::init(&sandbox);
    terminal.answer(THEME, 0);
    terminal.answer(SIZE, 0);
    terminal.answer(FPS, 0);
    terminal.wait_for("40 (current)");
    terminal.press(CONTROL_C);
    let (status, output) = terminal.finish();
    assert_eq!(status.code(), Some(1), "{output}");
    assert_eq!(fs::read_to_string(&old).unwrap(), "brightness=40\n");
    assert_eq!(names(old.parent().unwrap()), ["config"]);
    assert!(!sandbox.state().exists());
}

#[test]
fn a_typed_value_is_asked_again_until_it_is_valid() {
    let sandbox = Sandbox::new();
    let mut terminal = Terminal::init(&sandbox);
    terminal.answer(THEME, 0);
    terminal.answer(SIZE, 3);
    terminal.wait_for("WIDTHxHEIGHT");
    terminal.type_text("640x36");
    terminal.press(ENTER);
    terminal.wait_for("from 640x360 to 7680x4320");
    terminal.type_text("0");
    terminal.press(ENTER);
    terminal.answer(FPS, 0);
    terminal.answer(BRIGHTNESS, 3);
    terminal.wait_for("Brightness in percent");
    terminal.type_text("101");
    terminal.press(ENTER);
    terminal.wait_for("from 0 to 100");
    terminal.press(BACKSPACE);
    terminal.wait_for("");
    terminal.press(ENTER);
    let (status, output) = terminal.finish();
    assert!(status.success(), "{output}");
    let expected = TEMPLATE
        .replace("size = \"1920x1080\"", "size = \"640x360\"")
        .replace("brightness = 15", "brightness = 10");
    assert_eq!(settings(&sandbox), expected);
}

#[test]
fn init_leaves_the_wallpaper_to_convert() {
    let sandbox = Sandbox::with_kitten(0);
    sandbox.convert(STILL).assert().success();
    let wallpaper = fs::read(sandbox.wallpaper()).unwrap();
    fs::remove_file(sandbox.path("kitten.log")).unwrap();

    let mut terminal = Terminal::init(&sandbox);
    terminal.answer(THEME, 0);
    terminal.answer(SIZE, 1);
    terminal.answer(FPS, 0);
    terminal.answer(BRIGHTNESS, 0);
    let (status, output) = terminal.finish();
    assert!(status.success(), "{output}");
    assert!(sandbox.kitten_arguments().is_empty());
    assert_eq!(fs::read(sandbox.wallpaper()).unwrap(), wallpaper);

    sandbox.convert(STILL).assert().success();
    assert_eq!(sandbox.picture().dimensions(), (2560, 1440));
}

#[test]
fn a_damaged_config_is_reported_before_any_question() {
    let sandbox = Sandbox::new();
    let text = "[color]\nbrightness = 900\n";
    write(&sandbox, "config/cimate/config.toml", text);
    let mut terminal = Terminal::init(&sandbox);
    let (status, output) = terminal.finish();
    assert_eq!(status.code(), Some(1), "{output}");
    assert!(!output.contains(THEME), "{output}");
    assert_eq!(settings(&sandbox), text);
    assert!(!kitty(&sandbox, "").exists());
    assert!(!sandbox.path("data").exists());
}

#[test]
fn damaged_old_settings_stop_init() {
    let sandbox = Sandbox::new();
    let old = write(&sandbox, "config/cimate/config", "brightness=900\n");
    sandbox
        .cimate(&["init"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("brightness=900"));
    assert_eq!(names(old.parent().unwrap()), ["config"]);
    assert!(!kitty(&sandbox, "").exists());
    assert!(!sandbox.path("data").exists());
}

#[test]
fn without_a_terminal_init_asks_nothing() {
    let sandbox = Sandbox::new();
    sandbox
        .cimate(&["init"])
        .assert()
        .success()
        .stderr(predicate::str::is_empty())
        .stdout(
            predicate::str::contains(sandbox.settings().to_str().unwrap()).and(
                predicate::str::contains(
                    kitty(&sandbox, "").to_str().unwrap().trim_end_matches('/'),
                ),
            ),
        );
    assert_eq!(settings(&sandbox), TEMPLATE);
    assert!(kitty(&sandbox, "cimate.conf").exists());
}

#[test]
fn without_a_terminal_init_keeps_the_config() {
    let sandbox = Sandbox::new();
    let text = "\u{feff}# mine\r\n[color]\r\nbrightness = 40 # dim\r\n";
    write(&sandbox, "config/cimate/config.toml", text);
    sandbox.cimate(&["init"]).assert().success();
    assert_eq!(settings(&sandbox), text);
}

#[test]
fn the_same_answers_rewrite_nothing() {
    let sandbox = Sandbox::new();
    sandbox.cimate(&["init"]).assert().success();
    let files = [
        sandbox.settings(),
        kitty(&sandbox, "cimate.conf"),
        kitty(&sandbox, "cimate.sh"),
        kitty(&sandbox, "kitty.conf"),
    ];
    let long_ago = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    let inodes = files.each_ref().map(|file| {
        File::options()
            .write(true)
            .open(file)
            .unwrap()
            .set_modified(long_ago)
            .unwrap();
        fs::metadata(file).unwrap().ino()
    });

    sandbox.cimate(&["init"]).assert().success();
    let mut terminal = Terminal::init(&sandbox);
    for question in [THEME, SIZE, FPS, BRIGHTNESS] {
        terminal.answer(question, 0);
    }
    let (status, output) = terminal.finish();
    assert!(status.success(), "{output}");

    for (file, inode) in files.iter().zip(inodes) {
        let metadata = fs::metadata(file).unwrap();
        assert_eq!(metadata.modified().unwrap(), long_ago, "{}", file.display());
        assert_eq!(metadata.ino(), inode, "{}", file.display());
    }
}

#[test]
fn init_uses_the_config_beside_the_program() {
    let sandbox = Sandbox::new();
    let program = sandbox.path("portable/cimate");
    let beside = write(&sandbox, "portable/config.toml", "# mine\n");
    let copied = process::Command::new("cp")
        .args([cargo_bin!("cimate"), &program])
        .status()
        .unwrap();
    assert!(copied.success());
    let mut command = Command::new(&program);
    sandbox
        .isolate(&mut command)
        .arg("init")
        .assert()
        .success()
        .stdout(predicate::str::contains(beside.to_str().unwrap()));
    assert_eq!(fs::read_to_string(&beside).unwrap(), "# mine\n");
    assert!(!sandbox.settings().exists());
}
