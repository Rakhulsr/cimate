use std::process::Command;

use assert_cmd::cargo::cargo_bin_cmd;
use predicates::prelude::*;

const STILL: &str = "tests/fixtures/sample.png";
const ANIMATED: &str = "tests/fixtures/sample.gif";

fn has_ffmpeg() -> bool {
    ["ffmpeg", "ffprobe"].into_iter().all(|program| {
        Command::new(program)
            .arg("-version")
            .output()
            .is_ok_and(|output| output.status.success())
    })
}

#[test]
fn png_matches_the_requested_resolution() {
    let directory = tempfile::tempdir().unwrap();
    for (size, dimensions) in [("4k", (3840, 2160)), ("1001x333", (1001, 333))] {
        for fit in ["cover", "contain"] {
            let path = directory.path().join("wall.png");
            cargo_bin_cmd!("cimate")
                .args(["wallpaper", STILL, "--size", size, "--fit", fit, "-o"])
                .arg(&path)
                .assert()
                .success();
            let image = image::open(&path).unwrap().into_rgb8();
            assert_eq!(image.dimensions(), dimensions);
            assert!(image.pixels().any(|pixel| pixel.0 != [0; 3]));
        }
    }
}

#[test]
fn gif_matches_the_requested_resolution() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("wall.gif");
    cargo_bin_cmd!("cimate")
        .args(["wallpaper", STILL, "--size", "1080p"])
        .args(["--fps", "5", "--duration", "0.4", "-o"])
        .arg(&path)
        .assert()
        .success();
    let decoder = gif::DecodeOptions::new()
        .read_info(std::fs::File::open(&path).unwrap())
        .unwrap();
    assert_eq!((decoder.width(), decoder.height()), (1920, 1080));
}

#[test]
fn mp4_has_the_requested_size_and_frame_count() {
    if !has_ffmpeg() {
        eprintln!("skipped: ffmpeg and ffprobe are required");
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("wall.mp4");
    for (input, frames) in [(STILL, "10"), (ANIMATED, "6")] {
        cargo_bin_cmd!("cimate")
            .args(["wallpaper", input, "--size", "640x360"])
            .args(["--fps", "10", "--duration", "1", "-o"])
            .arg(&path)
            .assert()
            .success();
        let probe = Command::new("ffprobe")
            .args(["-v", "error", "-count_frames", "-show_entries"])
            .args(["stream=codec_name,width,height,nb_read_frames"])
            .args(["-of", "csv=p=0"])
            .arg(&path)
            .output()
            .unwrap();
        let report = String::from_utf8(probe.stdout).unwrap();
        assert_eq!(report.trim(), format!("h264,640,360,{frames}"));
    }
}

#[test]
fn still_png_rejects_effects() {
    let directory = tempfile::tempdir().unwrap();
    cargo_bin_cmd!("cimate")
        .args(["wallpaper", STILL, "--effect", "wave", "-o"])
        .arg(directory.path().join("wall.png"))
        .assert()
        .failure()
        .stderr(predicate::str::contains("wallpaper is still"));
}
