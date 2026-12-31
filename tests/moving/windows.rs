use std::{
    fs,
    os::unix::net::UnixListener,
    process::Command,
    thread,
    time::{Duration, Instant},
};

use super::{
    desk::{Desk, FFMPEG, gif},
    kitty::Kitty,
    process::{processor_ticks, resident_kilobytes, wait_until},
    program,
    settings::{SMALL, WIDE},
};

#[test]
fn a_video_moves_in_a_loop_after_the_command_has_returned() {
    let desk = Desk::new();
    desk.start("video.mp4");
    assert!(desk.player().is_some());
    let first = desk.kitty.next_brightest();
    assert!((0..6).all(|_| first <= desk.kitty.next_brightest()));
    desk.kitty.assert_moves();
    let wallpaper = image::open(desk.path("data/cimate/wallpaper.png")).unwrap();
    assert_eq!((wallpaper.width(), wallpaper.height()), (1280, 720));
    assert_eq!(desk.message(), "");
}

#[test]
fn an_animated_gif_moves_too() {
    let desk = Desk::new();
    gif(&desk.path("animation.gif"), 3, 32, 120);
    desk.start("animation.gif");
    desk.kitty.assert_moves();
}

#[test]
fn nothing_runs_after_the_last_kitty_is_closed_and_the_next_one_moves_again() {
    let desk = Desk::new();
    desk.start("video.mp4");
    wait_until("the film is recorded", || desk.film().exists());
    desk.kitty.close();
    desk.assert_everything_ended();
    assert_eq!(desk.message(), "");
    for process in 2..5 {
        let kitty = desk.open_kitty(process);
        desk.resume_in(process);
        kitty.assert_moves();
        assert_eq!(desk.message(), "");
        kitty.close();
        desk.assert_everything_ended();
    }
}

#[test]
fn the_process_of_a_still_image_ends_with_the_last_kitty() {
    let desk = Desk::new();
    desk.still();
    let later = desk.open_kitty(2);
    let player = desk.player().unwrap();
    desk.save(SMALL);
    desk.assert_receives_wallpaper(&later, (640, 360));
    let before = processor_ticks(player);
    thread::sleep(Duration::from_millis(500));
    assert!(processor_ticks(player) <= before + 1);
    desk.kitty.close();
    desk.save(WIDE);
    desk.assert_receives_wallpaper(&later, (800, 600));
    assert_eq!(desk.player(), Some(player));
    later.close();
    desk.assert_everything_ended();
    assert_eq!(desk.message(), "");
}

#[test]
fn a_kitty_opened_while_the_process_is_ending_keeps_it() {
    let desk = Desk::new();
    desk.start("video.mp4");
    let player = desk.player().unwrap();
    let lock = desk.lock_commands();
    desk.kitty.close();
    wait_until("the player wants to end", || desk.is_player_waiting());
    let kitty = desk.open_kitty(2);
    drop(lock);
    kitty.assert_moves();
    assert_eq!(desk.player(), Some(player));
}

#[test]
fn a_kitty_opened_right_after_the_last_one_closed_always_gets_the_wallpaper() {
    let desk = Desk::new();
    desk.still();
    let mut open = desk.open_kitty(2);
    desk.kitty.close();
    for process in 3..30 {
        let next = desk.path(&format!("cimate-{process}"));
        open.close();
        thread::sleep(Duration::from_micros(u64::from(process) * 100));
        open = Kitty::listen(&next, true);
        desk.resume_in(process);
        assert!(desk.player().is_some());
        desk.save(if process % 2 == 0 { SMALL } else { WIDE });
        let size = if process % 2 == 0 {
            (640, 360)
        } else {
            (800, 600)
        };
        assert!(open.receives(size));
    }
}

#[test]
fn a_kitty_that_is_still_starting_is_waited_for() {
    let desk = Desk::new();
    desk.start("video.mp4");
    desk.end_player();
    desk.kitty.close();
    let mut command = Command::new(assert_cmd::cargo::cargo_bin!("cimate"));
    let mut resuming = desk.prepare(command.arg("resume")).spawn().unwrap();
    thread::sleep(Duration::from_millis(300));
    assert!(resuming.try_wait().unwrap().is_none());
    let kitty = desk.open_kitty(1);
    assert!(resuming.wait().unwrap().success());
    kitty.assert_moves();
}

#[test]
fn many_saves_leave_no_files_open_and_no_memory_behind() {
    let desk = Desk::new();
    desk.still();
    let player = desk.player().unwrap();
    let files = || fs::read_dir(format!("/proc/{player}/fd")).unwrap().count();
    let round = |times: u32| {
        for step in 0..times {
            let (text, size) = if step % 2 == 0 {
                (SMALL, (640, 360))
            } else {
                (WIDE, (800, 600))
            };
            desk.save(text);
            assert!(desk.kitty.receives(size));
        }
    };
    round(10);
    let (open, memory) = (files(), resident_kilobytes(player));
    round(60);
    assert_eq!(files(), open);
    let after = resident_kilobytes(player);
    assert!(after < memory + 2048, "{memory} kB grew to {after} kB");
}

#[test]
fn nothing_is_drawn_or_kept_when_kitty_closes_during_the_first_round() {
    let desk = Desk::new();
    let script = FFMPEG.replace(
        "    shade=$((shade + 1))",
        "    shade=$((shade + 1)); [ $shade -lt 3 ] || /usr/bin/sleep 0.5",
    );
    program::install(&desk.path("bin/ffmpeg"), &script);
    desk.ffmpeg_makes(200, 0);
    desk.start("video.mp4");
    let unfinished = desk.path("cache/cimate/film.part");
    assert!(unfinished.exists());
    desk.kitty.close();
    desk.assert_everything_ended();
    assert!(!unfinished.exists());
    desk.ffmpeg_makes(3, 0);
    let kitty = desk.open_kitty(2);
    desk.resume_in(2);
    kitty.assert_moves();
    assert_eq!(desk.message(), "");
}

#[test]
fn a_long_delay_does_not_hide_that_kitty_was_closed() {
    let desk = Desk::new();
    gif(&desk.path("slow.gif"), 2, 32, 600_000);
    desk.start("slow.gif");
    desk.kitty.close();
    desk.assert_everything_ended();
    assert!(!desk.path("cache/cimate/film.part").exists());
}

#[test]
fn every_open_kitty_moves_and_closing_one_does_not_stop_the_others() {
    let desk = Desk::new();
    let earlier = desk.open_kitty(2);
    desk.start("video.mp4");
    let later = desk.open_kitty(3);
    for kitty in [&desk.kitty, &earlier, &later] {
        kitty.assert_moves();
    }
    desk.kitty.close();
    earlier.assert_moves();
    later.assert_moves();
    let refusing = Kitty::listen(&desk.path("cimate-4"), false);
    let unrelated = Kitty::listen(&desk.path("other-5"), true);
    later.assert_moves();
    for kitty in [refusing, unrelated] {
        assert!(kitty.frames.try_recv().is_err());
    }
    assert_eq!(desk.message(), "");
}

#[test]
fn a_kitty_that_does_not_answer_delays_nobody() {
    let desk = Desk::new();
    let _silent = UnixListener::bind(desk.path("cimate-2")).unwrap();
    drop(UnixListener::bind(desk.path("cimate-3")).unwrap());
    desk.start("video.mp4");
    wait_until("the film is recorded", || desk.film().exists());
    desk.kitty.forget_frames();
    desk.kitty.next_brightest();
    wait_until("ten frames arrive in time", || {
        let start = Instant::now();
        for _ in 0..10 {
            desk.kitty.next_brightest();
        }
        start.elapsed() < Duration::from_millis(1400)
    });
}
