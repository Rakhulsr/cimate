use std::{fs, path::PathBuf};

use predicates::prelude::*;

use super::{
    sandbox::{Sandbox, program},
    window::{main_file, own_file, write},
};

const SYSTEMCTL: &str = "#!/bin/sh\necho \"$*\" >>\"$0.log\"\n";

fn sandbox_with(systemctl: &str) -> Sandbox {
    let sandbox = Sandbox::new();
    write(&main_file(&sandbox), "font-size = 12\n");
    program::install(&sandbox.path("systemctl"), systemctl);
    sandbox
}

fn service(sandbox: &Sandbox) -> PathBuf {
    sandbox.path("config/systemd/user/cimate.service")
}

#[test]
fn init_starts_the_waiter_now_and_at_every_login() {
    let sandbox = sandbox_with(SYSTEMCTL);
    let mut init = sandbox.cimate(&["init", "ghostty"]);
    let program = init.get_program().to_str().unwrap().to_owned();
    init.assert()
        .success()
        .stdout(predicate::str::contains("cimate off").not());
    let unit = fs::read_to_string(service(&sandbox)).unwrap();
    let data = sandbox.path("data").display().to_string();
    for line in [
        format!("ExecStart=\"{program}\" wait"),
        format!("Environment=\"XDG_DATA_HOME={data}\""),
        "KillMode=process".to_owned(),
        "WantedBy=default.target".to_owned(),
    ] {
        assert!(unit.lines().any(|other| other == line), "{line}\n{unit}");
    }
    assert_eq!(
        fs::read_to_string(sandbox.path("systemctl.log")).unwrap(),
        "--user daemon-reload\n--user daemon-reload\n--user enable cimate.service\n--user restart cimate.service\n"
    );
}

#[test]
fn plain_init_inside_ghostty_starts_the_waiter_too() {
    let sandbox = sandbox_with(SYSTEMCTL);
    sandbox
        .cimate(&["init"])
        .env("TERM", "xterm-ghostty")
        .assert()
        .success();
    assert!(service(&sandbox).exists());
}

#[test]
fn without_systemd_ghostty_is_set_up_and_the_limit_is_said() {
    for systemctl in [None, Some("#!/bin/sh\nexit 1\n")] {
        let sandbox = sandbox_with(systemctl.unwrap_or(SYSTEMCTL));
        if systemctl.is_none() {
            fs::remove_file(sandbox.path("systemctl")).unwrap();
        }
        sandbox
            .cimate(&["init", "ghostty"])
            .assert()
            .success()
            .stdout(predicate::str::contains("`cimate off` and `cimate on`"));
        assert!(own_file(&sandbox).exists());
        assert!(!service(&sandbox).exists());
    }
}

#[test]
fn a_service_that_does_not_start_leaves_nothing_behind() {
    let sandbox = sandbox_with(&format!("{SYSTEMCTL}[ \"$2\" != restart ]\n"));
    sandbox
        .cimate(&["init", "ghostty"])
        .assert()
        .success()
        .stdout(predicate::str::contains("`cimate off` and `cimate on`"));
    assert!(!service(&sandbox).exists());
    assert!(
        fs::read_to_string(sandbox.path("systemctl.log"))
            .unwrap()
            .ends_with("--user disable --now cimate.service\n--user daemon-reload\n")
    );
}

#[test]
fn a_service_that_works_survives_when_systemd_cannot_be_reached() {
    let sandbox = sandbox_with(SYSTEMCTL);
    sandbox.cimate(&["init", "ghostty"]).assert().success();
    let unit = fs::read(service(&sandbox)).unwrap();
    program::install(&sandbox.path("systemctl"), "#!/bin/sh\nexit 1\n");
    sandbox
        .cimate(&["init", "ghostty"])
        .assert()
        .success()
        .stdout(predicate::str::contains("cimate off").not());
    assert_eq!(fs::read(service(&sandbox)).unwrap(), unit);
}

#[test]
fn kitty_alone_needs_no_service() {
    let sandbox = sandbox_with(SYSTEMCTL);
    sandbox.cimate(&["init", "kitty"]).assert().success();
    assert!(!service(&sandbox).exists());
    assert!(!sandbox.path("systemctl.log").exists());
}
