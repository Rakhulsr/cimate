use std::{fs, os::unix::fs::MetadataExt, process};

use assert_cmd::cargo::cargo_bin;
use predicates::prelude::*;

use super::{
    files::kitty,
    sandbox::{Sandbox, program},
};

#[test]
fn kitty_starts_the_program_that_ran_init() {
    let sandbox = Sandbox::new();
    sandbox.cimate(&["init"]).assert().success();
    let own = fs::read_to_string(kitty(&sandbox, "cimate.conf")).unwrap();
    assert!(own.contains("\ngeninclude cimate.sh\n"), "{own}");
    let script = kitty(&sandbox, "cimate.sh");
    assert_eq!(fs::metadata(&script).unwrap().mode() & 0o700, 0o700);
    let program = cargo_bin!("cimate").canonicalize().unwrap();
    let command = format!("'{}' resume", program.display());
    let text = fs::read_to_string(script).unwrap();
    assert!(text.contains(&command), "{text}");
}

#[test]
fn only_kitty_itself_starts_the_program() {
    let sandbox = Sandbox::new();
    sandbox.cimate(&["init"]).assert().success();
    let script = kitty(&sandbox, "cimate.sh");
    let program = cargo_bin!("cimate").canonicalize().unwrap();
    let fake = sandbox.path("fake");
    program::install(&fake, "#!/bin/sh\necho \"$@\" >&3\n");
    let text = fs::read_to_string(&script).unwrap();
    let text = text.replace(program.to_str().unwrap(), fake.to_str().unwrap());
    program::install(&script, &text);

    for (reader, started) in [("kitty", "resume\n"), ("kitten", "")] {
        let reader = sandbox.path(reader);
        program::install(&reader, "#!/bin/sh\nexec 3>&1\n\"$1\"\nexit\n");
        let output = process::Command::new(&reader)
            .arg(&script)
            .output()
            .unwrap();
        assert_eq!(String::from_utf8(output.stdout).unwrap(), started);
    }
}

#[test]
fn the_command_for_kitty_is_not_offered_to_people() {
    Sandbox::new()
        .cimate(&["--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("convert").and(predicate::str::contains("resume").not()));
}

#[test]
fn config_init_is_gone() {
    let sandbox = Sandbox::new();
    sandbox.cimate(&["config", "init"]).assert().code(2);
    assert!(!sandbox.settings().exists());
}
