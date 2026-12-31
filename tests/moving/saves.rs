use std::{fs, process::Command, time::Duration};

use super::{
    desk::Desk,
    process::{is_running, wait_until},
    settings::{DAMAGED, DIM, SMALL, UNCHANGED, WIDE},
};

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
