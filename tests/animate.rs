use std::{fs::File, path::Path};

use assert_cmd::cargo::cargo_bin_cmd;
use predicates::prelude::*;

const STILL: &str = "tests/fixtures/sample.png";
const ANIMATED: &str = "tests/fixtures/sample.gif";

struct GifInfo {
    width: u16,
    height: u16,
    delays: Vec<u16>,
}

fn inspect(path: &Path) -> Result<GifInfo, Box<dyn std::error::Error>> {
    let mut decoder = gif::DecodeOptions::new().read_info(File::open(path)?)?;
    let (width, height) = (decoder.width(), decoder.height());
    let mut delays = Vec::new();
    while let Some(frame) = decoder.read_next_frame()? {
        delays.push(frame.delay);
    }
    Ok(GifInfo {
        width,
        height,
        delays,
    })
}

#[test]
fn every_effect_writes_a_valid_gif() {
    let directory = tempfile::tempdir().unwrap();
    for effect in ["matrix", "wave", "glitch", "reveal"] {
        let path = directory.path().join(effect).with_extension("gif");
        cargo_bin_cmd!("cimate")
            .args(["animate", STILL, "--effect", effect, "--width", "30"])
            .args(["--fps", "10", "--duration", "1", "-o"])
            .arg(&path)
            .assert()
            .success();
        let info = inspect(&path).unwrap();
        assert_eq!(info.delays, vec![10; 10], "{effect}");
        assert_eq!(info.width % 30, 0);
        assert_eq!(info.height % 16, 0);
    }
}

#[test]
fn fractional_frame_delays_keep_the_total_duration() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("out.gif");
    cargo_bin_cmd!("cimate")
        .args(["animate", STILL, "--width", "10"])
        .args(["--fps", "30", "--duration", "1", "-o"])
        .arg(&path)
        .assert()
        .success();
    let info = inspect(&path).unwrap();
    assert_eq!(info.delays.len(), 30);
    assert_eq!(info.delays.iter().sum::<u16>(), 100);
}

#[test]
fn animated_input_keeps_its_frames_and_timing() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("out.gif");
    cargo_bin_cmd!("cimate")
        .args(["animate", ANIMATED, "--width", "20", "-o"])
        .arg(&path)
        .assert()
        .success();
    let source = inspect(Path::new(ANIMATED)).unwrap();
    assert_eq!(source.delays.len(), 3);
    assert_eq!(inspect(&path).unwrap().delays, source.delays);
}

#[test]
fn gif_rejects_more_than_50_fps() {
    let directory = tempfile::tempdir().unwrap();
    cargo_bin_cmd!("cimate")
        .args(["animate", STILL, "--fps", "60", "-o"])
        .arg(directory.path().join("out.gif"))
        .assert()
        .failure()
        .stderr(predicate::str::contains("at most 50 FPS"));
}
