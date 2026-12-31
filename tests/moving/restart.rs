use std::{
    fs,
    process::{self, Command},
};

use super::{
    desk::Desk,
    kitty::PATIENCE,
    settings::{DAMAGED, DIM, SMALL, UNCHANGED, WIDE},
};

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
