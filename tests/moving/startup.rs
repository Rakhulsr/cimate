use std::{
    fs,
    process::{Child, Command, Stdio},
    thread,
    time::Duration,
};

use super::{
    both_terminals::{next_ghostty_frames, set_up_ghostty},
    desk::Desk,
    ghostty::Ghostty,
    process::{is_running, processor_ticks, wait_until},
};

struct Waiter(Child);

impl Waiter {
    fn start(desk: &Desk) -> Self {
        let mut command = Command::new(assert_cmd::cargo::cargo_bin!("cimate"));
        desk.prepare(command.arg("wait"))
            .env_remove("KITTY_LISTEN_ON")
            .stdin(Stdio::null());
        let waiter = Self(command.spawn().unwrap());
        waiter.wait_until_watching();
        waiter
    }

    fn wait_until_watching(&self) {
        let folder = format!("/proc/{}/fdinfo", self.0.id());
        wait_until("the waiter watches", || {
            fs::read_dir(&folder).is_ok_and(|entries| {
                entries.flatten().any(|entry| {
                    fs::read_to_string(entry.path()).is_ok_and(|info| info.contains("inotify wd"))
                })
            })
        });
    }
}

impl Drop for Waiter {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn closed_ghostty() -> Desk {
    let desk = Desk::new();
    let mut ghostty = set_up_ghostty(&desk);
    desk.kitty.close();
    desk.start("video.mp4");
    next_ghostty_frames(&desk, 2);
    ghostty.close();
    desk.assert_everything_ended();
    desk
}

fn open(desk: &Desk) -> Ghostty {
    Ghostty::open(&desk.path("open"), &desk.path("config"))
}

#[test]
fn a_video_moves_again_every_time_ghostty_is_opened() {
    let desk = closed_ghostty();
    let _waiter = Waiter::start(&desk);
    for _ in 0..3 {
        let mut ghostty = open(&desk);
        next_ghostty_frames(&desk, 4);
        let player = desk.player().unwrap().to_string();
        ghostty.close();
        desk.assert_everything_ended();
        wait_until("nothing is left of the player", || {
            !fs::exists(format!("/proc/{player}")).unwrap()
        });
    }
}

#[test]
fn a_ghostty_that_was_faster_than_the_waiter_is_served_too() {
    let desk = closed_ghostty();
    let _ghostty = open(&desk);
    let _waiter = Waiter::start(&desk);
    next_ghostty_frames(&desk, 4);
}

#[test]
fn off_lasts_when_ghostty_is_opened_again_and_on_ends_it() {
    let desk = closed_ghostty();
    let _waiter = Waiter::start(&desk);
    desk.switch("off");
    let mut ghostty = open(&desk);
    thread::sleep(Duration::from_millis(300));
    assert_eq!(desk.player(), None);

    desk.switch("on");
    next_ghostty_frames(&desk, 2);
    ghostty.close();
    desk.assert_everything_ended();
    let _ghostty = open(&desk);
    next_ghostty_frames(&desk, 2);
}

#[test]
fn switching_quickly_is_not_disturbed_by_the_waiter() {
    let desk = closed_ghostty();
    let _waiter = Waiter::start(&desk);
    let _ghostty = open(&desk);
    next_ghostty_frames(&desk, 2);
    for _ in 0..15 {
        desk.switch("off");
        assert_eq!(desk.player(), None);
        desk.switch("on");
        assert!(desk.player().is_some());
    }
}

#[test]
fn the_waiter_lets_a_command_finish_first() {
    let desk = closed_ghostty();
    let waiter = Waiter::start(&desk);
    let command = desk.lock_commands();
    let _ghostty = open(&desk);
    wait_until("the waiter waits for the command", || {
        Desk::waits_for_commands(waiter.0.id())
    });
    assert_eq!(desk.player(), None);
    drop(command);
    next_ghostty_frames(&desk, 2);
}

#[test]
fn the_waiter_uses_no_processor_time() {
    let desk = closed_ghostty();
    let waiter = Waiter::start(&desk);
    let before = processor_ticks(waiter.0.id());
    thread::sleep(Duration::from_millis(300));
    let _ghostty = open(&desk);
    next_ghostty_frames(&desk, 8);
    let ticks = processor_ticks(waiter.0.id()) - before;
    assert!(ticks <= 3, "{ticks} ticks");
}

#[test]
fn a_video_that_cannot_be_played_is_not_tried_again_and_again() {
    let desk = closed_ghostty();
    let waiter = Waiter::start(&desk);
    let _ = fs::remove_file(desk.film());
    desk.ffmpeg_makes(3, 69);
    let starts = desk.ffmpeg_starts();
    let _ghostty = open(&desk);
    wait_until("the video was tried", || desk.ffmpeg_starts() > starts);
    thread::sleep(Duration::from_secs(1));
    assert!(desk.ffmpeg_starts() <= starts + 2);
    assert!(is_running(&waiter.0.id().to_string()));
}

#[test]
fn the_waiter_ends_when_ghostty_is_no_longer_set_up() {
    let desk = closed_ghostty();
    let mut waiter = Waiter::start(&desk);
    fs::remove_dir_all(desk.path("data/cimate")).unwrap();
    assert!(waiter.0.wait().unwrap().success());
    assert!(!desk.path("data/cimate").exists());
}
