#![cfg(target_os = "linux")]

#[path = "sandbox/ghostty.rs"]
mod ghostty;
mod sandbox;

use std::{
    fs::{self, File},
    ops::Deref,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use predicates::prelude::*;
use rustix::fs::{FlockOperation, flock};

use ghostty::Ghostty;
use sandbox::{Sandbox, program};

const STILL: &str = "tests/fixtures/sample.png";
const ANIMATED: &str = "tests/fixtures/sample.gif";

fn main_file(sandbox: &Sandbox) -> PathBuf {
    sandbox.path("config/ghostty/config")
}

fn own_file(sandbox: &Sandbox) -> PathBuf {
    sandbox.path("data/cimate/ghostty.conf")
}

fn include(sandbox: &Sandbox) -> String {
    format!("config-file = ?{}\n", own_file(sandbox).display())
}

fn picture(sandbox: &Sandbox) -> Option<PathBuf> {
    let text = fs::read_to_string(own_file(sandbox)).unwrap();
    text.lines()
        .find_map(|line| line.strip_prefix("background-image = ?"))
        .map(PathBuf::from)
}

fn pictures(sandbox: &Sandbox) -> usize {
    let entries = fs::read_dir(sandbox.path("data/cimate")).unwrap();
    entries
        .filter(|entry| {
            let name = entry.as_ref().unwrap().file_name();
            name.to_str().unwrap().starts_with("ghostty-")
        })
        .count()
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn set_up() -> Sandbox {
    let sandbox = Sandbox::new();
    write(&main_file(&sandbox), "font-size = 12\n");
    sandbox.cimate(&["init", "ghostty"]).assert().success();
    sandbox
}

struct Opened<'a> {
    ghostty: Ghostty,
    sandbox: &'a Sandbox,
}

impl Deref for Opened<'_> {
    type Target = Ghostty;

    fn deref(&self) -> &Ghostty {
        &self.ghostty
    }
}

impl Drop for Opened<'_> {
    fn drop(&mut self) {
        self.ghostty.close();
        let Ok(lock) = File::open(self.sandbox.path("data/cimate/player.pid")) else {
            return;
        };
        while flock(&lock, FlockOperation::NonBlockingLockExclusive).is_err() {
            thread::sleep(Duration::from_millis(5));
        }
    }
}

fn open(sandbox: &Sandbox) -> Opened<'_> {
    start(sandbox, "0")
}

fn start<'a>(sandbox: &'a Sandbox, starts_in: &str) -> Opened<'a> {
    let (directory, config) = (sandbox.path("open"), sandbox.path("config"));
    let ghostty = match starts_in {
        "0" => Ghostty::open(&directory, &config),
        _ => Ghostty::start(&directory, &config, starts_in, &[]),
    };
    Opened { ghostty, sandbox }
}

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
fn every_wallpaper_gets_a_path_that_ghostty_has_not_loaded() {
    let sandbox = set_up();
    let ghostty = open(&sandbox);
    sandbox.convert(STILL).assert().success();
    ghostty.wait_for_reload_after(0);
    let first = picture(&sandbox).unwrap();
    assert_eq!(
        fs::read(&first).unwrap(),
        fs::read(sandbox.wallpaper()).unwrap()
    );
    for brightness in ["40", "60", "80"] {
        let before = ghostty.reloads();
        let previous = picture(&sandbox).unwrap();
        sandbox
            .cimate(&["config", "brightness", brightness])
            .assert()
            .success();
        ghostty.wait_for_reload_after(before);
        assert_ne!(picture(&sandbox).unwrap(), previous);
        assert!(picture(&sandbox).unwrap().exists());
    }
    assert!(pictures(&sandbox) <= 2);
}

#[test]
fn the_same_wallpaper_does_not_reload_ghostty() {
    let sandbox = set_up();
    let ghostty = open(&sandbox);
    sandbox.convert(STILL).assert().success();
    ghostty.wait_for_reload_after(0);
    let before = ghostty.reloads();
    sandbox.convert(STILL).assert().success();
    sandbox.cimate(&["init", "ghostty"]).assert().success();
    thread::sleep(Duration::from_millis(200));
    assert_eq!(ghostty.reloads(), before);
}

#[test]
fn off_and_on_leave_the_config_of_ghostty_alone() {
    let sandbox = set_up();
    let ghostty = open(&sandbox);
    sandbox.convert(STILL).assert().success();
    let config = fs::read(main_file(&sandbox)).unwrap();
    let shown = picture(&sandbox);
    ghostty.wait_for_reload_after(0);

    let before = ghostty.reloads();
    sandbox.cimate(&["off"]).assert().success();
    assert_eq!(picture(&sandbox), None);
    let state = fs::read_to_string(sandbox.state()).unwrap();
    assert!(state.contains("power=off"));
    ghostty.wait_for_reload_after(before);
    sandbox.cimate(&["init", "ghostty"]).assert().success();
    assert_eq!(picture(&sandbox), None);

    let before = ghostty.reloads();
    sandbox.cimate(&["on"]).assert().success();
    assert_eq!(picture(&sandbox), shown);
    ghostty.wait_for_reload_after(before);
    ghostty.wait_until_still();
    assert_eq!(fs::read(main_file(&sandbox)).unwrap(), config);
}

#[test]
fn a_wallpaper_from_before_init_is_shown_at_once() {
    let sandbox = Sandbox::with_kitten(0);
    sandbox.convert(STILL).assert().success();
    write(&main_file(&sandbox), "");
    let ghostty = open(&sandbox);
    sandbox.cimate(&["init", "ghostty"]).assert().success();
    ghostty.wait_for_reload_after(0);
    assert!(picture(&sandbox).is_some());

    fs::remove_file(sandbox.path("kitten.log")).unwrap();
    sandbox.convert(STILL).assert().success();
    assert!(sandbox.kitten_arguments().is_empty());
}

#[test]
fn a_video_shows_its_first_frame_without_a_kitty() {
    let sandbox = set_up();
    sandbox
        .convert(ANIMATED)
        .assert()
        .success()
        .stderr(predicate::str::is_empty());
    assert!(picture(&sandbox).unwrap().exists());
    assert_eq!(sandbox.picture().dimensions(), (1280, 720));
}

#[test]
fn a_ghostty_that_is_still_starting_is_waited_for_and_not_ended() {
    let sandbox = set_up();
    let ghostty = start(&sandbox, "0.1");
    sandbox.convert(STILL).assert().success();
    ghostty.wait_for_reload_after(0);
}

#[test]
fn processes_that_do_not_use_the_config_are_never_signalled() {
    let sandbox = set_up();
    let other = Ghostty::open(&sandbox.path("other"), &sandbox.path("elsewhere"));
    let action = Ghostty::start(
        &sandbox.path("action"),
        &sandbox.path("config"),
        "0",
        &["+list-fonts"],
    );
    thread::sleep(Duration::from_millis(200));
    sandbox.convert(STILL).assert().success();
    thread::sleep(Duration::from_millis(200));
    assert_eq!(other.reloads(), 0);
    assert_eq!(action.reloads(), 0);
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
