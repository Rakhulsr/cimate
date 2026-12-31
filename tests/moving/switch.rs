use std::{fs, os::unix::net::UnixListener, process::Command};

use super::{desk::Desk, kitty::Kitty, process::wait_until};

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
