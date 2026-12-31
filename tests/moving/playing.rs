use std::{
    fs,
    process::{Command, Stdio},
    sync::mpsc::RecvTimeoutError,
    time::{Duration, Instant},
};

use rustix::process::Signal;

use super::{
    desk::{Desk, FFMPEG, gif},
    process::{is_running, resident_kilobytes, send, wait_until},
    program,
};

#[test]
fn a_still_image_stops_the_moving_one_before_it_is_shown() {
    let desk = Desk::new();
    desk.start("video.mp4");
    desk.kitty.next_brightest();
    fs::copy("tests/fixtures/sample.png", desk.path("still.png")).unwrap();
    let moving = desk.player().unwrap();
    desk.start("still.png");
    assert_ne!(desk.player(), Some(moving));
    desk.wait_for_ffmpeg_to_end();
    desk.kitty.forget_frames();
    let silence = desk.kitty.frames.recv_timeout(Duration::from_millis(300));
    assert_eq!(silence, Err(RecvTimeoutError::Timeout));
}

#[test]
fn a_bad_file_leaves_the_moving_wallpaper_running() {
    let desk = Desk::new();
    desk.start("video.mp4");
    let player = desk.player().unwrap();
    fs::write(desk.path("corrupt.png"), b"not an image").unwrap();
    assert_eq!(desk.convert("corrupt.png").status.code(), Some(1));
    assert_eq!(desk.convert("missing.mp4").status.code(), Some(1));
    desk.ffmpeg_makes(0, 1);
    let output = desk.convert("video.mp4");
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("moov atom not found"));
    assert_eq!(desk.player(), Some(player));
}

#[test]
fn many_conversions_at_once_leave_one_player() {
    let desk = Desk::new();
    for _ in 0..3 {
        let program = assert_cmd::cargo::cargo_bin!("cimate");
        let rivals: Vec<_> = (0..4)
            .map(|_| {
                let mut rival = Command::new(program);
                rival.arg("convert").arg(desk.path("video.mp4"));
                desk.prepare(&mut rival)
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap()
            })
            .collect();
        for mut rival in rivals {
            rival.wait().unwrap();
        }
        desk.start("video.mp4");
        let player = desk.player().unwrap();
        let log = fs::read_to_string(desk.path("bin/ffmpeg.log")).unwrap();
        wait_until("one ffmpeg is left", || {
            log.lines().filter(|process| is_running(process)).count() <= 1
        });
        assert_eq!(desk.player(), Some(player));
    }
}

#[test]
fn a_killed_player_leaves_nothing_behind_and_can_be_replaced() {
    let desk = Desk::new();
    for signal in [Signal::TERM, Signal::KILL, Signal::HUP] {
        desk.start("video.mp4");
        send(desk.player().unwrap(), signal);
        desk.assert_everything_ended();
    }
    desk.start("video.mp4");
    let frozen = desk.player().unwrap();
    desk.kitty.forget_frames();
    desk.kitty.next_brightest();
    send(frozen, Signal::STOP);
    desk.start("video.mp4");
    assert_ne!(desk.player(), Some(frozen));
    assert!(!is_running(&frozen.to_string()));
}

#[test]
fn a_changed_setting_applies_to_the_moving_wallpaper() {
    let desk = Desk::new();
    desk.start("video.mp4");
    let bright = (0..3).map(|_| desk.kitty.next_brightest()).max().unwrap();
    let output = desk.cimate(&["config", "brightness", "20"]);
    assert!(output.status.success(), "{output:?}");
    desk.kitty.forget_frames();
    let dim = (0..3).map(|_| desk.kitty.next_brightest()).max().unwrap();
    assert!(dim * 4 < bright, "{dim} and {bright}");
}

#[test]
fn a_failure_during_playback_is_recorded() {
    let desk = Desk::new();
    desk.ffmpeg_makes(3, 69);
    desk.start("video.mp4");
    desk.assert_everything_ended();
    wait_until("the failure is recorded", || {
        desk.message().contains("ffmpeg stopped with")
    });
}

#[test]
fn a_refusing_kitty_is_reported_by_the_command() {
    let desk = Desk::with_kitty(false);
    let output = desk.convert("video.mp4");
    assert_eq!(output.status.code(), Some(1));
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains("not allowed"), "{message}");
    desk.assert_everything_ended();
}

#[test]
fn a_video_with_one_frame_is_a_still_wallpaper() {
    let desk = Desk::new();
    desk.ffmpeg_makes(1, 0);
    desk.start("video.mp4");
    assert_eq!(desk.ffmpeg_starts(), 0);
    let wallpaper = image::open(desk.path("data/cimate/wallpaper.png")).unwrap();
    assert_eq!((wallpaper.width(), wallpaper.height()), (1920, 1080));
}

#[test]
fn memory_depends_neither_on_the_frame_count_nor_on_the_time() {
    let desk = Desk::new();
    let (side, frames) = (1000, 60);
    gif(&desk.path("long.gif"), frames, side, 20);
    let half_of_all_frames = side * side * 4 * frames / 2 / 1024;
    let mut limited = Command::new("/bin/sh");
    limited
        .args(["-c", "ulimit -v \"$1\" && exec \"$2\" convert \"$3\"", "sh"])
        .arg(half_of_all_frames.to_string())
        .arg(assert_cmd::cargo::cargo_bin!("cimate"))
        .arg(desk.path("long.gif"));
    let output = desk.prepare(&mut limited).output().unwrap();
    assert!(output.status.success(), "{output:?}");

    let player = desk.player().unwrap();
    let shown_per_round = 12;
    for _ in 0..shown_per_round {
        desk.kitty.next_brightest();
    }
    let early = resident_kilobytes(player);
    for _ in 0..3 * shown_per_round {
        desk.kitty.next_brightest();
    }
    let late = resident_kilobytes(player);
    assert!(late < early + 4096, "{early} then {late}");
}

#[test]
fn the_frame_rate_is_a_setting() {
    let desk = Desk::new();
    desk.start("video.mp4");
    let output = desk.cimate(&["config", "fps", "2"]);
    assert!(output.status.success(), "{output:?}");
    desk.kitty.forget_frames();
    desk.kitty.next_brightest();
    let start = Instant::now();
    for _ in 0..4 {
        desk.kitty.next_brightest();
    }
    assert!(start.elapsed() > Duration::from_secs(1));
    let arguments = fs::read_to_string(desk.path("bin/ffmpeg.arguments")).unwrap();
    let rates: Vec<_> = arguments
        .lines()
        .filter_map(|line| line.split_once("fps=")?.1.split(',').next())
        .collect();
    assert_eq!(rates.first(), Some(&"10"));
    assert_eq!(rates.last(), Some(&"2"));
}

#[test]
fn the_look_applies_to_the_moving_wallpaper() {
    let desk = Desk::new();
    let script = FFMPEG.replace("921600", &(640 * 160 * 4).to_string());
    program::install(&desk.path("bin/ffmpeg"), &script);
    fs::write(
        desk.path("config/cimate/config.toml"),
        "[color]\nbrightness = 100\n[layout]\nfit = \"contain\"\n[animation]\nspeed = 2\n",
    )
    .unwrap();
    desk.start("video.mp4");
    desk.kitty.assert_moves();

    let output = desk.cimate(&["config", "brightness", "90"]);
    assert!(output.status.success(), "{output:?}");
    desk.kitty.assert_moves();

    let wallpaper = image::open(desk.path("data/cimate/wallpaper.png"))
        .unwrap()
        .into_rgb8();
    let lit_rows = |rows: std::ops::Range<u32>| {
        rows.filter(|&y| (0..1280).any(|x| wallpaper.get_pixel(x, y).0 != [0; 3]))
            .count()
    };
    assert_eq!(lit_rows(0..200) + lit_rows(520..720), 0);
    assert!(lit_rows(200..520) > 0);

    let arguments = fs::read_to_string(desk.path("bin/ffmpeg.arguments")).unwrap();
    assert!(arguments.lines().count() >= 4);
    for line in arguments.lines() {
        assert!(
            line.contains("-vf setpts=PTS/2,fps=10,scale=640:160:flags=bilinear"),
            "{line}"
        );
    }
    assert_eq!(desk.message(), "");
}
