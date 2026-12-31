use std::{fs, thread, time::Duration};

use predicates::prelude::*;

use super::{
    ghostty::Ghostty,
    sandbox::Sandbox,
    window::{ANIMATED, STILL, main_file, open, picture, pictures, set_up, start, write},
};

#[test]
fn every_wallpaper_gets_a_path_that_ghostty_has_not_loaded() {
    let sandbox = set_up();
    let ghostty = open(&sandbox);
    sandbox.convert(STILL).assert().success();
    ghostty.wait_for_reload_after(0);
    let first = picture(&sandbox).unwrap();
    assert_eq!(
        fs::read(&first).unwrap(),
        fs::read(sandbox.wallpaper()).unwrap()
    );
    for brightness in ["40", "60", "80"] {
        let before = ghostty.reloads();
        let previous = picture(&sandbox).unwrap();
        sandbox
            .cimate(&["config", "brightness", brightness])
            .assert()
            .success();
        ghostty.wait_for_reload_after(before);
        assert_ne!(picture(&sandbox).unwrap(), previous);
        assert!(picture(&sandbox).unwrap().exists());
    }
    assert!(pictures(&sandbox) <= 2);
}

#[test]
fn the_same_wallpaper_does_not_reload_ghostty() {
    let sandbox = set_up();
    let ghostty = open(&sandbox);
    sandbox.convert(STILL).assert().success();
    ghostty.wait_for_reload_after(0);
    let before = ghostty.reloads();
    sandbox.convert(STILL).assert().success();
    sandbox.cimate(&["init", "ghostty"]).assert().success();
    thread::sleep(Duration::from_millis(200));
    assert_eq!(ghostty.reloads(), before);
}

#[test]
fn off_and_on_leave_the_config_of_ghostty_alone() {
    let sandbox = set_up();
    let ghostty = open(&sandbox);
    sandbox.convert(STILL).assert().success();
    let config = fs::read(main_file(&sandbox)).unwrap();
    let shown = picture(&sandbox);
    ghostty.wait_for_reload_after(0);

    let before = ghostty.reloads();
    sandbox.cimate(&["off"]).assert().success();
    assert_eq!(picture(&sandbox), None);
    let state = fs::read_to_string(sandbox.state()).unwrap();
    assert!(state.contains("power=off"));
    ghostty.wait_for_reload_after(before);
    sandbox.cimate(&["init", "ghostty"]).assert().success();
    assert_eq!(picture(&sandbox), None);

    let before = ghostty.reloads();
    sandbox.cimate(&["on"]).assert().success();
    assert_eq!(picture(&sandbox), shown);
    ghostty.wait_for_reload_after(before);
    ghostty.wait_until_still();
    assert_eq!(fs::read(main_file(&sandbox)).unwrap(), config);
}

#[test]
fn a_wallpaper_from_before_init_is_shown_at_once() {
    let sandbox = Sandbox::with_kitten(0);
    sandbox.convert(STILL).assert().success();
    write(&main_file(&sandbox), "");
    let ghostty = open(&sandbox);
    sandbox.cimate(&["init", "ghostty"]).assert().success();
    ghostty.wait_for_reload_after(0);
    assert!(picture(&sandbox).is_some());

    fs::remove_file(sandbox.path("kitten.log")).unwrap();
    sandbox.convert(STILL).assert().success();
    assert!(sandbox.kitten_arguments().is_empty());
}

#[test]
fn a_video_shows_its_first_frame_without_a_kitty() {
    let sandbox = set_up();
    sandbox
        .convert(ANIMATED)
        .assert()
        .success()
        .stderr(predicate::str::is_empty());
    assert!(picture(&sandbox).unwrap().exists());
    assert_eq!(sandbox.picture().dimensions(), (1280, 720));
}

#[test]
fn a_ghostty_that_is_still_starting_is_waited_for_and_not_ended() {
    let sandbox = set_up();
    let ghostty = start(&sandbox, "0.1");
    sandbox.convert(STILL).assert().success();
    ghostty.wait_for_reload_after(0);
}

#[test]
fn processes_that_do_not_use_the_config_are_never_signalled() {
    let sandbox = set_up();
    let other = Ghostty::open(&sandbox.path("other"), &sandbox.path("elsewhere"));
    let action = Ghostty::start(
        &sandbox.path("action"),
        &sandbox.path("config"),
        "0",
        &["+list-fonts"],
    );
    thread::sleep(Duration::from_millis(200));
    sandbox.convert(STILL).assert().success();
    thread::sleep(Duration::from_millis(200));
    assert_eq!(other.reloads(), 0);
    assert_eq!(action.reloads(), 0);
}
