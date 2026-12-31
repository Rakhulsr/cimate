use std::{fs, os::unix::fs::PermissionsExt};

use predicates::prelude::*;

use super::{
    sandbox::Sandbox,
    window::{include, main_file, own_file, set_up, write},
};

#[test]
fn init_inside_ghostty_changes_nothing_and_names_both_choices() {
    let sandbox = Sandbox::new();
    for (name, value) in [("TERM", "xterm-ghostty"), ("TERM_PROGRAM", "ghostty")] {
        sandbox
            .cimate(&["init"])
            .env(name, value)
            .assert()
            .code(1)
            .stdout(predicate::str::is_empty())
            .stderr(
                predicate::str::contains("cimate init ghostty")
                    .and(predicate::str::contains("cimate init kitty")),
            );
    }
    assert!(!sandbox.path("config").exists());
    assert!(!sandbox.path("data").exists());
}

#[test]
fn kitty_is_set_up_unless_ghostty_is_named() {
    for (arguments, term) in [
        (&["init"][..], "foot"),
        (&["init", "kitty"], "xterm-ghostty"),
    ] {
        let sandbox = Sandbox::new();
        sandbox
            .cimate(arguments)
            .env("TERM", term)
            .assert()
            .success()
            .stdout(predicate::str::contains("Kitty is set up in"));
        assert!(sandbox.path("config/kitty/cimate.conf").exists());
        assert!(!sandbox.path("config/ghostty").exists());
        assert!(!own_file(&sandbox).exists());
    }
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
