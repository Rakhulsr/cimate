use std::{
    fs,
    os::unix::net::UnixListener,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use image::{Rgba, RgbaImage};

use super::{
    desk::Desk,
    kitty::{Kitty, PATIENCE},
    process::{is_running, wait_until},
    settings::{DIM, SMALL, WIDE},
};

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
