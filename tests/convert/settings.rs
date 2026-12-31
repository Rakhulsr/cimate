use std::fs;

use predicates::prelude::*;

use super::{files::STILL, sandbox::Sandbox};

#[test]
fn changing_a_setting_redraws_the_last_image() {
    let brightest = |sandbox: &Sandbox| sandbox.picture().into_raw().into_iter().max().unwrap();
    let sandbox = Sandbox::with_kitten(0);
    sandbox.convert(STILL).assert().success();
    let dim = brightest(&sandbox);
    fs::remove_file(sandbox.path("kitten.log")).unwrap();

    sandbox
        .cimate(&["config", "brightness", "100"])
        .assert()
        .success();
    assert!(brightest(&sandbox) > dim * 3);
    assert!(!sandbox.kitten_arguments().is_empty());

    sandbox
        .cimate(&["config", "size", "640x360"])
        .assert()
        .success();
    assert_eq!(sandbox.picture().dimensions(), (640, 360));
}

#[test]
fn a_setting_is_remembered_before_any_image() {
    let sandbox = Sandbox::new();
    sandbox
        .cimate(&["config", "size", "2560x1440"])
        .assert()
        .success();
    sandbox
        .cimate(&["config"])
        .assert()
        .success()
        .stdout("brightness 15\nsize 2560x1440\nfps 10\n");
    assert!(!sandbox.wallpaper().exists());
}

#[test]
fn config_shows_the_defaults() {
    Sandbox::new()
        .cimate(&["config"])
        .assert()
        .success()
        .stdout("brightness 15\nsize 1920x1080\nfps 10\n");
}

#[test]
fn values_outside_the_documented_range_change_nothing() {
    let sandbox = Sandbox::new();
    for arguments in [
        &["config", "brightness", "101"][..],
        &["config", "brightness", "-1"],
        &["config", "brightness", "half"],
        &["config", "scale", "fill"],
        &["config", "size", "639x360"],
        &["config", "size", "640x359"],
        &["config", "size", "7681x4320"],
        &["config", "size", "1920"],
        &["config", "fps", "0"],
        &["config", "fps", "31"],
        &["config", "fps", "fast"],
    ] {
        sandbox.cimate(arguments).assert().code(2);
    }
    assert!(!sandbox.settings().exists());
}

#[test]
fn a_damaged_settings_file_changes_nothing() {
    let sandbox = Sandbox::with_kitten(0);
    sandbox.convert(STILL).assert().success();
    let wallpaper = fs::read(sandbox.wallpaper()).unwrap();
    fs::create_dir_all(sandbox.path("config/cimate")).unwrap();
    for (text, hint) in [
        ("[color]\nbrightness = 900\n", "from 0 to 100"),
        ("[wallpaper]\nsize = \"4k\"\n", "from 640x360"),
        ("[wallpaper]\nfsp = 5\n", "fsp"),
        ("theme = \"none\"\n", "chunky"),
        ("[ascii]\npixel_size = 0\n", "from 1"),
        ("[ascii]\ncustom_chars = \" ░\"\n", "printable ASCII"),
        ("brightness=", "brightness="),
    ] {
        fs::write(sandbox.settings(), text).unwrap();
        for arguments in [
            &["config"][..],
            &["config", "fps", "5"],
            &["convert", STILL],
        ] {
            sandbox.cimate(arguments).assert().code(1).stderr(
                predicate::str::contains(sandbox.settings().to_str().unwrap())
                    .and(predicate::str::contains(hint)),
            );
        }
        assert_eq!(fs::read_to_string(sandbox.settings()).unwrap(), text);
    }
    assert_eq!(fs::read(sandbox.wallpaper()).unwrap(), wallpaper);
}
