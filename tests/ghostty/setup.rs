use std::{fs, os::unix::fs::PermissionsExt};

use predicates::prelude::*;

use super::{
    sandbox::Sandbox,
    window::{ANIMATED, STILL, include, main_file, own_file, set_up, write},
};

#[test]
fn init_sets_up_the_terminal_it_runs_in() {
    for (name, value, terminal) in [
        ("TERM", "xterm-ghostty", "Ghostty"),
        ("TERM_PROGRAM", "ghostty", "Ghostty"),
        ("TERM", "xterm-kitty", "Kitty"),
        ("KITTY_WINDOW_ID", "1", "Kitty"),
        ("TERM", "foot", "Kitty"),
    ] {
        let sandbox = Sandbox::new();
        write(&main_file(&sandbox), "font-size = 12\n");
        sandbox
            .cimate(&["init"])
            .env(name, value)
            .assert()
            .success()
            .stdout(predicate::str::contains(format!("{terminal} is set up in")));
        let is_ghostty = terminal == "Ghostty";
        assert_eq!(own_file(&sandbox).exists(), is_ghostty, "{value}");
        assert_eq!(
            sandbox.path("config/kitty").exists(),
            !is_ghostty,
            "{value}"
        );
    }
}

#[test]
fn a_named_terminal_is_set_up_from_inside_the_other_one() {
    let sandbox = set_up();
    let ghostty = fs::read_to_string(main_file(&sandbox)).unwrap();
    let settings = fs::read_to_string(sandbox.settings()).unwrap();
    sandbox
        .cimate(&["init", "kitty"])
        .env("TERM", "xterm-ghostty")
        .assert()
        .success()
        .stdout(predicate::str::contains("Kitty is set up in"));
    assert!(sandbox.path("config/kitty/cimate.conf").exists());
    assert_eq!(fs::read_to_string(main_file(&sandbox)).unwrap(), ghostty);
    assert_eq!(fs::read_to_string(sandbox.settings()).unwrap(), settings);
}

#[test]
fn signs_of_both_terminals_change_nothing_until_one_is_named() {
    let sandbox = Sandbox::new();
    let init = |arguments: &[&str]| {
        let mut command = sandbox.cimate(arguments);
        command
            .env("TERM", "xterm-256color")
            .env("TERM_PROGRAM", "ghostty")
            .env("KITTY_WINDOW_ID", "1");
        command
    };
    init(&["init"])
        .assert()
        .code(1)
        .stdout(predicate::str::is_empty())
        .stderr(
            predicate::str::contains("cimate init ghostty")
                .and(predicate::str::contains("cimate init kitty")),
        );
    assert!(!sandbox.path("config").exists());
    assert!(!sandbox.path("data").exists());
    init(&["init", "kitty"]).assert().success();
}

#[test]
fn an_unknown_terminal_is_refused() {
    Sandbox::new()
        .cimate(&["init", "foot"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("kitty, ghostty"));
}

#[test]
fn init_ghostty_adds_one_line_and_leaves_kitty_alone() {
    let sandbox = set_up();
    let expected = format!("font-size = 12\n{}", include(&sandbox));
    assert_eq!(fs::read_to_string(main_file(&sandbox)).unwrap(), expected);
    assert_eq!(
        fs::read_to_string(sandbox.path("config/ghostty/config.cimate-bak")).unwrap(),
        "font-size = 12\n"
    );
    assert!(sandbox.settings().exists());
    assert!(!sandbox.path("config/kitty").exists());

    sandbox
        .cimate(&["init", "ghostty"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Ghostty is set up in"));
    assert_eq!(fs::read_to_string(main_file(&sandbox)).unwrap(), expected);
}

#[test]
fn the_newer_config_file_is_used_if_there_is_one() {
    let sandbox = Sandbox::new();
    let newer = sandbox.path("config/ghostty/config.ghostty");
    write(&newer, "font-size = 12");
    write(&main_file(&sandbox), "theme = x\n");
    sandbox.cimate(&["init", "ghostty"]).assert().success();
    assert_eq!(
        fs::read_to_string(newer).unwrap(),
        format!("font-size = 12\n{}", include(&sandbox))
    );
    assert_eq!(
        fs::read_to_string(main_file(&sandbox)).unwrap(),
        "theme = x\n"
    );
}

#[test]
fn a_missing_ghostty_is_said_before_anything_changes() {
    let sandbox = Sandbox::new();
    sandbox
        .cimate(&["init", "ghostty"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("cannot find Ghostty"));
    assert!(!sandbox.path("config").exists());
    assert!(!sandbox.path("data").exists());
}

#[test]
fn a_config_that_cannot_be_written_does_not_count_as_set_up() {
    let sandbox = Sandbox::new();
    write(&main_file(&sandbox), "font-size = 12\n");
    fs::set_permissions(main_file(&sandbox), fs::Permissions::from_mode(0o444)).unwrap();
    sandbox
        .cimate(&["init", "ghostty"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("cannot access"));
    assert!(!own_file(&sandbox).exists());
    assert_eq!(
        fs::read_to_string(main_file(&sandbox)).unwrap(),
        "font-size = 12\n"
    );
}

#[test]
fn a_wallpaper_in_ghostty_before_init_names_the_command_for_ghostty() {
    for (kitten, image) in [(false, STILL), (true, STILL), (false, ANIMATED)] {
        let sandbox = if kitten {
            Sandbox::with_kitten(1)
        } else {
            Sandbox::new()
        };
        sandbox
            .convert(image)
            .env("TERM", "xterm-ghostty")
            .assert()
            .code(1)
            .stderr(
                predicate::str::contains("cimate init ghostty")
                    .and(predicate::str::contains("Kitty").not()),
            );
        assert!(!sandbox.path("config/kitty").exists());
    }
}

#[test]
fn a_setting_changed_in_ghostty_before_init_names_the_command_for_ghostty() {
    let sandbox = Sandbox::new();
    let in_ghostty = |arguments: &[&str]| {
        sandbox
            .cimate(arguments)
            .env("TERM", "xterm-ghostty")
            .assert()
            .code(1)
            .stderr(predicate::str::contains("cimate init ghostty"));
    };
    in_ghostty(&["convert", STILL]);
    in_ghostty(&["config", "brightness", "30"]);
}
