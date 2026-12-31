use std::{
    fs::{self, File},
    thread,
    time::{Duration, Instant},
};

use image::{Delay, Frame, Rgba, RgbaImage, codecs::gif::GifEncoder};

use super::{
    desk::{Desk, gif},
    ghostty::Ghostty,
    kitty::PATIENCE,
    process::wait_until,
    settings::DAMAGED,
};

pub fn set_up_ghostty(desk: &Desk) -> Ghostty {
    fs::create_dir_all(desk.path("config/ghostty")).unwrap();
    let output = desk.cimate(&["init", "ghostty"]);
    assert!(output.status.success(), "{output:?}");
    Ghostty::open(&desk.path("open"), &desk.path("config"))
}

fn ghostty_frame(desk: &Desk) -> Option<Vec<u8>> {
    let text = fs::read_to_string(desk.path("run/cimate/ghostty.conf")).ok()?;
    let path = text.lines().next()?.strip_prefix("background-image = ")?;
    fs::read(path).ok()
}

pub fn next_ghostty_frames(desk: &Desk, count: usize) -> Vec<Vec<u8>> {
    let mut frames: Vec<Vec<u8>> = Vec::new();
    let start = Instant::now();
    while frames.len() < count {
        assert!(start.elapsed() < PATIENCE, "only {} frames", frames.len());
        if let Some(frame) = ghostty_frame(desk)
            && frames.last() != Some(&frame)
        {
            frames.push(frame);
        }
        thread::sleep(Duration::from_millis(5));
    }
    frames
}

#[test]
fn ghostty_gets_the_same_ascii_frames_as_kitty() {
    let desk = Desk::new();
    let ghostty = set_up_ghostty(&desk);
    desk.start("video.mp4");
    let frames = next_ghostty_frames(&desk, 6);
    ghostty.wait_for_reload_after(3);
    let mut unseen = frames;
    while !unseen.is_empty() {
        let of_kitty = desk.kitty.frames.recv_timeout(PATIENCE).unwrap();
        unseen.retain(|frame| *frame != of_kitty);
    }
}

#[test]
fn ghostty_is_not_reloaded_more_than_five_times_a_second() {
    let desk = Desk::new();
    let ghostty = set_up_ghostty(&desk);
    desk.save("[wallpaper]\nfps = 30\n");
    desk.start("video.mp4");
    ghostty.wait_for_reload_after(3);
    let before = ghostty.reloads();
    let start = Instant::now();
    thread::sleep(Duration::from_secs(1));
    let reloads = ghostty.reloads() - before;
    let most = start.elapsed().as_millis() / 200 + 2;
    assert!(reloads as u128 <= most, "{reloads} reloads");
}

#[test]
fn a_still_image_and_off_end_the_motion_in_ghostty() {
    let desk = Desk::new();
    let _ghostty = set_up_ghostty(&desk);
    for end in ["still", "off"] {
        desk.start("video.mp4");
        next_ghostty_frames(&desk, 2);
        if end == "still" {
            desk.still();
        } else {
            desk.switch("off");
        }
        thread::sleep(Duration::from_millis(300));
        assert!(!desk.path("run/cimate").exists(), "{end}");
    }
}

#[test]
fn only_the_latest_frames_are_kept_for_ghostty() {
    let desk = Desk::new();
    let _ghostty = set_up_ghostty(&desk);
    gif(&desk.path("many.gif"), 12, 40, 200);
    desk.start("many.gif");
    next_ghostty_frames(&desk, 9);
    let files = fs::read_dir(desk.path("run/cimate")).unwrap().count();
    assert!(files <= 9, "{files} files");
}

#[test]
fn a_frame_skipped_for_ghostty_is_shown_as_soon_as_allowed() {
    let desk = Desk::new();
    let _ghostty = set_up_ghostty(&desk);
    let mut encoder = GifEncoder::new(File::create(desk.path("uneven.gif")).unwrap());
    for (shade, delay) in [(60, 110), (250, 600_000)] {
        let picture = RgbaImage::from_pixel(40, 40, Rgba([shade, shade, shade, 255]));
        let delay = Delay::from_numer_denom_ms(delay, 1);
        encoder
            .encode_frame(Frame::from_parts(picture, 0, 0, delay))
            .unwrap();
    }
    drop(encoder);
    desk.start("uneven.gif");
    let bright = |png: Vec<u8>| {
        let frame = image::load_from_memory(&png).unwrap().into_rgb8();
        frame.into_raw().into_iter().max() > Some(200)
    };
    wait_until("Ghostty got the last frame", || {
        ghostty_frame(&desk).is_some_and(bright)
    });
}

#[test]
fn frames_that_cannot_be_written_for_ghostty_do_not_stop_kitty() {
    let desk = Desk::new();
    let _ghostty = set_up_ghostty(&desk);
    fs::write(desk.path("run/cimate"), "in the way").unwrap();
    desk.start("video.mp4");
    desk.kitty.assert_moves();
    desk.wait_for_message("run/cimate");
}

#[test]
fn a_video_that_fails_gives_ghostty_its_still_image_back() {
    let desk = Desk::new();
    let ghostty = set_up_ghostty(&desk);
    desk.ffmpeg_makes(3, 69);
    desk.start("video.mp4");
    desk.assert_everything_ended();
    ghostty.wait_until_still();
    assert!(!desk.path("run/cimate").exists());
}

#[test]
fn a_video_that_cannot_go_on_after_a_damaged_config_stands_still_in_ghostty() {
    let desk = Desk::new();
    let ghostty = set_up_ghostty(&desk);
    desk.start("video.mp4");
    wait_until("the film is recorded", || desk.film().exists());
    desk.save(DAMAGED);
    desk.wait_for_message("from 0 to 100");
    desk.ffmpeg_makes(0, 1);
    fs::write(desk.film(), "").unwrap();
    desk.wait_for_message("moov atom not found");
    ghostty.wait_until_still();
    assert!(desk.player().is_some());
}

#[test]
fn a_save_reaches_ghostty_without_a_kitty_and_nothing_stays_after_it() {
    let desk = Desk::new();
    let mut ghostty = set_up_ghostty(&desk);
    desk.kitty.close();
    desk.still();
    ghostty.wait_for_reload_after(0);
    assert!(desk.player().is_some());

    let reloads = ghostty.reloads();
    desk.save("[color]\nbrightness = 40\n");
    ghostty.wait_for_reload_after(reloads);

    ghostty.close();
    desk.assert_everything_ended();
}

#[test]
fn a_video_moves_in_ghostty_without_a_kitty() {
    let desk = Desk::new();
    let mut ghostty = set_up_ghostty(&desk);
    desk.kitty.close();
    desk.start("video.mp4");
    let player = desk.player().unwrap();
    next_ghostty_frames(&desk, 5);

    let kitty = desk.open_kitty(2);
    kitty.assert_moves();
    kitty.close();
    next_ghostty_frames(&desk, 5);
    assert_eq!(desk.player(), Some(player));

    ghostty.close();
    desk.assert_everything_ended();
    assert!(!desk.path("run/cimate").exists());
}

#[test]
fn a_long_delay_does_not_hide_that_ghostty_was_closed() {
    let desk = Desk::new();
    let mut ghostty = set_up_ghostty(&desk);
    desk.kitty.close();
    gif(&desk.path("slow.gif"), 2, 40, 600_000);
    desk.start("slow.gif");
    next_ghostty_frames(&desk, 1);
    ghostty.close();
    desk.assert_everything_ended();
}

#[test]
fn without_a_runtime_folder_ghostty_shows_the_first_frame() {
    let desk = Desk::new();
    let ghostty = set_up_ghostty(&desk);
    desk.kitty.close();
    fs::remove_dir(desk.path("run")).unwrap();
    desk.start("video.mp4");
    ghostty.wait_for_reload_after(0);
    desk.wait_for_ffmpeg_to_end();
    let starts = desk.ffmpeg_starts();
    thread::sleep(Duration::from_millis(200));
    assert_eq!(desk.ffmpeg_starts(), starts);
    desk.open_kitty(2).assert_moves();
}

#[test]
fn off_and_on_reach_both_terminals() {
    let desk = Desk::new();
    let ghostty = set_up_ghostty(&desk);
    desk.still();
    ghostty.wait_for_reload_after(0);

    let reloads = ghostty.reloads();
    desk.switch("off");
    ghostty.wait_for_reload_after(reloads);
    desk.kitty.assert_was_cleared();
    desk.assert_everything_ended();

    let reloads = ghostty.reloads();
    desk.switch("on");
    ghostty.wait_for_reload_after(reloads);
    assert!(desk.kitty.shows(&fs::read(desk.wallpaper()).unwrap()));
    assert!(desk.player().is_some());
}
