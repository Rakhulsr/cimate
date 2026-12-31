use std::{fs, sync::mpsc::RecvTimeoutError, time::Duration};

use super::{
    desk::{Desk, FFMPEG, gif},
    kitty::PATIENCE,
    process::wait_until,
    program,
};

#[test]
fn a_recorded_video_moves_without_ffmpeg() {
    let desk = Desk::new();
    desk.start("video.mp4");
    wait_until("the film is recorded", || desk.film().exists());
    desk.wait_for_ffmpeg_to_end();
    let starts = desk.ffmpeg_starts();
    desk.kitty.assert_moves();
    desk.kitty.assert_moves();
    assert!(desk.player().is_some());
    assert_eq!(desk.ffmpeg_starts(), starts);
    assert!(!desk.path("cache/cimate/film.part").exists());

    let recorded = fs::metadata(desk.film()).unwrap().modified().unwrap();
    desk.start("video.mp4");
    desk.wait_for_ffmpeg_to_end();
    desk.kitty.assert_moves();
    let kept = fs::metadata(desk.film()).unwrap().modified().unwrap();
    assert_eq!(kept, recorded);
}

#[test]
fn a_damaged_film_is_recorded_again() {
    let desk = Desk::new();
    desk.start("video.mp4");
    wait_until("the film is recorded", || desk.film().exists());
    let whole = fs::read(desk.film()).unwrap();
    let mut changed = whole.clone();
    changed[whole.len() - 100] ^= 0x55;
    for damaged in [&whole[..whole.len() - 100], &whole[..20], &changed, b""] {
        fs::write(desk.film(), damaged).unwrap();
        desk.start("video.mp4");
        wait_until("the film is whole again", || {
            fs::read(desk.film()).is_ok_and(|film| film == whole)
        });
        desk.kitty.assert_moves();
    }
    assert_eq!(desk.message(), "");
}

#[test]
fn another_video_under_the_same_name_is_not_taken_for_the_old_one() {
    let desk = Desk::new();
    desk.start("video.mp4");
    wait_until("the film is recorded", || desk.film().exists());
    let old = fs::read(desk.film()).unwrap();
    fs::write(desk.path("video.mp4"), b"\0\0\0 ftypisom another").unwrap();
    desk.ffmpeg_makes(4, 0);
    desk.start("video.mp4");
    wait_until("the new film is recorded", || {
        fs::read(desk.film()).is_ok_and(|film| film.len() > old.len())
    });
}

#[test]
fn a_cache_that_cannot_be_written_does_not_stop_the_video() {
    let desk = Desk::new();
    fs::write(desk.path("cache"), b"not a directory").unwrap();
    desk.start("video.mp4");
    desk.kitty.assert_moves();
    assert!(desk.ffmpeg_starts() > 2);

    fs::remove_file(desk.path("cache")).unwrap();
    fs::create_dir_all(desk.path("cache/cimate")).unwrap();
    std::os::unix::fs::symlink("/dev/full", desk.path("cache/cimate/film.part")).unwrap();
    let output = desk.cimate(&["config", "brightness", "90"]);
    assert!(output.status.success(), "{output:?}");
    desk.kitty.assert_moves();
    desk.kitty.assert_moves();
    assert_eq!(desk.message(), "");
}

#[test]
fn a_killed_recording_is_cleared_by_the_next_wallpaper() {
    let desk = Desk::new();
    gif(&desk.path("slow.gif"), 2, 32, 600_000);
    desk.start("slow.gif");
    let unfinished = desk.path("cache/cimate/film.part");
    assert!(unfinished.exists());
    fs::copy("tests/fixtures/sample.png", desk.path("still.png")).unwrap();
    desk.start("still.png");
    assert!(!unfinished.exists());
}

#[test]
fn a_film_of_equal_frames_is_sent_once() {
    let desk = Desk::new();
    program::install(
        &desk.path("bin/ffmpeg"),
        &FFMPEG.replace("shade * 60", "60"),
    );
    desk.start("video.mp4");
    wait_until("the film is recorded", || desk.film().exists());
    desk.kitty.next_brightest();
    let film_start = desk.kitty.frames.recv_timeout(PATIENCE);
    assert!(film_start.is_ok());
    let silence = desk.kitty.frames.recv_timeout(Duration::from_secs(1));
    assert_eq!(silence, Err(RecvTimeoutError::Timeout));
    assert!(desk.player().is_some());
}
