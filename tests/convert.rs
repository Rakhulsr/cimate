use std::fs;

use assert_cmd::cargo::cargo_bin_cmd;
use predicates::prelude::*;

const SAMPLE: &str = "tests/fixtures/sample.png";

#[test]
fn piped_output_is_plain_text_with_corrected_aspect() {
    let assert = cargo_bin_cmd!("cimate")
        .args(["convert", SAMPLE, "--width", "64"])
        .assert()
        .success()
        .stdout(predicate::str::contains('\u{1b}').not());
    let text = String::from_utf8(assert.get_output().stdout.clone()).unwrap();
    assert_eq!(text.lines().count(), 24);
    assert!(text.lines().all(|line| line.chars().count() <= 64));
    assert!(text.contains(|glyph: char| !glyph.is_whitespace()));
}

#[test]
fn forced_color_emits_ansi() {
    cargo_bin_cmd!("cimate")
        .args(["convert", SAMPLE, "--width", "20", "--color", "always"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\u{1b}[38;2;"));
}

#[test]
fn writes_text_and_png_files() {
    let directory = tempfile::tempdir().unwrap();
    let text = directory.path().join("out.txt");
    let png = directory.path().join("out.png");
    for path in [&text, &png] {
        cargo_bin_cmd!("cimate")
            .args([
                "convert",
                SAMPLE,
                "--width",
                "40",
                "--font-size",
                "20",
                "-o",
            ])
            .arg(path)
            .assert()
            .success();
    }
    assert_eq!(fs::read_to_string(&text).unwrap().lines().count(), 15);

    let image = image::open(&png).unwrap().into_rgb8();
    assert_eq!(image.width() % 40, 0);
    assert_eq!(image.height() % 20, 0);
    let aspect = image.width() as f32 / image.height() as f32;
    assert!((aspect - 64.0 / 48.0).abs() < 0.1, "{aspect}");
}

#[test]
fn custom_characters_are_the_only_ones_used() {
    let assert = cargo_bin_cmd!("cimate")
        .args(["convert", SAMPLE, "--custom-chars", "ab"])
        .assert()
        .success();
    let text = String::from_utf8(assert.get_output().stdout.clone()).unwrap();
    assert!(text.chars().all(|glyph| "ab\n".contains(glyph)));
}

#[test]
fn bad_input_fails_with_a_clear_message() {
    cargo_bin_cmd!("cimate")
        .args(["convert", "missing.png"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("cannot read missing.png"));
    cargo_bin_cmd!("cimate")
        .args(["convert", SAMPLE, "-o", "out.webm"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("unsupported output format"));
}
