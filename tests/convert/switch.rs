use std::fs;

use predicates::prelude::*;

use super::{files::STILL, sandbox::Sandbox};

#[test]
fn there_is_nothing_to_turn_on_before_the_first_wallpaper() {
    let sandbox = Sandbox::new();
    sandbox
        .cimate(&["on"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("cimate convert"));
}

#[test]
fn the_switch_is_remembered_without_a_kitty() {
    let sandbox = Sandbox::with_kitten(0);
    sandbox.convert(STILL).assert().success();
    let on = fs::read(sandbox.state()).unwrap();
    fs::remove_file(sandbox.path("kitten.log")).unwrap();

    sandbox.cimate(&["off"]).assert().success();
    assert_ne!(fs::read(sandbox.state()).unwrap(), on);
    sandbox.cimate(&["on"]).assert().success();
    assert_eq!(fs::read(sandbox.state()).unwrap(), on);
    assert!(sandbox.kitten_arguments().is_empty());
}

#[test]
fn a_kitty_without_a_socket_is_switched_through_kitten() {
    let sandbox = Sandbox::with_kitten(0);
    sandbox.convert(STILL).assert().success();
    let wallpaper = sandbox.wallpaper().display().to_string();
    let empty = sandbox.path("data/cimate/empty.png");
    for (switch, shown) in [("off", empty.to_str().unwrap()), ("on", &wallpaper)] {
        sandbox
            .cimate(&[switch])
            .env("KITTY_WINDOW_ID", "1")
            .assert()
            .success();
        let arguments = sandbox.kitten_arguments();
        assert!(arguments.contains(&"--configured".to_owned()));
        assert_eq!(arguments.last().map(String::as_str), Some(shown));
    }
    let empty = image::open(empty).unwrap().into_rgba8();
    assert!(empty.pixels().all(|pixel| pixel[3] == 0));
}

#[test]
fn a_kitty_that_keeps_the_wallpaper_is_reported() {
    let sandbox = Sandbox::with_kitten(1);
    sandbox
        .cimate(&["off"])
        .env("KITTY_WINDOW_ID", "1")
        .assert()
        .code(1)
        .stderr(predicate::str::contains("did not remove the wallpaper"));
    assert_eq!(fs::read_to_string(sandbox.state()).unwrap(), "power=off\n");
}
