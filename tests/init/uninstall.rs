use std::{
    fs::{self, File},
    os::unix::fs::symlink,
    path::Path,
    process::ExitStatus,
};

use predicates::prelude::*;
use rustix::fs::{FlockOperation, flock};

use super::{
    files::{STILL, kitty, names, write},
    ghostty::Ghostty,
    sandbox::{Sandbox, program},
    terminal::{CONTROL_C, ENTER, ESCAPE, Terminal},
};

const ANIMATED: &str = "tests/fixtures/sample.gif";
const QUESTION: &str = "Remove all of this?";
const SHELL_LINE: &str = ". \"$HOME/.config/cimate/env.sh\"\n";

fn uninstall(sandbox: &Sandbox) -> (ExitStatus, String) {
    let mut terminal = Terminal::run(sandbox, &["uninstall"]);
    terminal.wait_for(QUESTION);
    terminal.type_text("y");
    terminal.press(ENTER);
    terminal.finish()
}

fn read(path: impl AsRef<Path>) -> String {
    fs::read_to_string(path).unwrap()
}

fn is_player_running(sandbox: &Sandbox) -> bool {
    File::open(sandbox.path("data/cimate/player.pid"))
        .is_ok_and(|lock| flock(&lock, FlockOperation::NonBlockingLockExclusive).is_err())
}

#[test]
fn everything_cimate_made_is_gone_and_the_rest_is_as_before() {
    let sandbox = Sandbox::new();
    let kitty_conf = write(&sandbox, "config/kitty/kitty.conf", "font_size 12\n");
    let ghostty_conf = write(&sandbox, "config/ghostty/config", "font-size = 12\n");
    let video = sandbox.path("photos/moving.gif");
    fs::create_dir(video.parent().unwrap()).unwrap();
    fs::copy(ANIMATED, &video).unwrap();
    let systemctl = "#!/bin/sh\necho \"$*\" >>\"$0.log\"\n";
    program::install(&sandbox.path("systemctl"), systemctl);
    for terminal in ["kitty", "ghostty"] {
        sandbox.cimate(&["init", terminal]).assert().success();
    }
    let ghostty = Ghostty::open(&sandbox.path("open"), &sandbox.path("config"));
    sandbox.convert(&video).assert().success();
    ghostty.wait_for_reload_after(2);
    assert!(is_player_running(&sandbox));
    let before = ghostty.reloads();
    let lock = File::open(sandbox.path("data/cimate/player.pid")).unwrap();

    let (status, output) = uninstall(&sandbox);
    assert!(status.success(), "{output}");
    for shown in [
        "include cimate.conf",
        "config-file = ?",
        "kitty.conf.cimate-bak",
        "config.cimate-bak",
        "config/cimate",
        "data/cimate",
        "removed from your terminals",
        "systemd/user/cimate.service",
        "to remove the program too",
    ] {
        assert!(output.contains(shown), "{shown} is not in {output}");
    }
    flock(&lock, FlockOperation::NonBlockingLockExclusive).unwrap();
    ghostty.wait_for_reload_after(before);
    ghostty.wait_until_still();
    assert_eq!(read(kitty_conf), "font_size 12\n");
    assert_eq!(read(ghostty_conf), "font-size = 12\n");
    assert_eq!(names(&kitty(&sandbox, "")), ["kitty.conf"]);
    assert_eq!(names(&sandbox.path("config/ghostty")), ["config"]);
    assert_eq!(names(&sandbox.path("config/systemd/user")), [""; 0]);
    assert!(
        read(sandbox.path("systemctl.log"))
            .ends_with("--user disable --now cimate.service\n--user daemon-reload\n")
    );
    for folder in ["data/cimate", "cache/cimate", "run/cimate"] {
        assert!(!sandbox.path(folder).exists(), "{folder}");
    }
    assert!(video.exists());
}

#[test]
fn nothing_changes_without_a_yes() {
    let sandbox = Sandbox::new();
    sandbox.cimate(&["init", "kitty"]).assert().success();
    sandbox.convert(STILL).assert().failure();
    let kitty_conf = read(kitty(&sandbox, "kitty.conf"));
    let folders = ["config/kitty", "config/cimate", "data/cimate"].map(|name| sandbox.path(name));
    let before = folders.each_ref().map(|folder| names(folder));
    for key in [ENTER, ESCAPE, CONTROL_C] {
        let mut terminal = Terminal::run(&sandbox, &["uninstall"]);
        terminal.wait_for(QUESTION);
        terminal.press(key);
        let (status, output) = terminal.finish();
        assert_eq!(status.code(), Some(1), "{output}");
        assert!(output.contains("nothing was changed"), "{output}");
    }
    sandbox
        .cimate(&["uninstall"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("in a terminal"));
    assert_eq!(folders.each_ref().map(|folder| names(folder)), before);
    assert_eq!(read(kitty(&sandbox, "kitty.conf")), kitty_conf);
}

#[test]
fn a_second_time_there_is_nothing_to_remove() {
    let sandbox = Sandbox::new();
    sandbox.cimate(&["init", "kitty"]).assert().success();
    assert!(uninstall(&sandbox).0.success());
    let after = names(&sandbox.path(""));
    sandbox
        .cimate(&["uninstall"])
        .assert()
        .success()
        .stdout(predicate::str::contains("nothing to remove"));
    assert_eq!(names(&sandbox.path("")), after);
    assert!(!sandbox.path("data/cimate").exists());
}

#[test]
fn files_of_the_user_in_the_folders_of_cimate_stay() {
    let sandbox = Sandbox::new();
    sandbox.cimate(&["init", "kitty"]).assert().success();
    let picture = write(&sandbox, "config/cimate/photos/config.toml", "mine");
    write(&sandbox, "data/cimate/wave.png", "mine");
    let (status, output) = uninstall(&sandbox);
    assert!(status.success(), "{output}");
    assert!(output.contains("other files stay"), "{output}");
    assert_eq!(read(picture), "mine");
    assert_eq!(names(&sandbox.path("config/cimate")), ["photos"]);
    assert_eq!(names(&sandbox.path("data/cimate")), ["wave.png"]);
}

#[test]
fn links_into_a_folder_of_dotfiles_are_respected() {
    let sandbox = Sandbox::new();
    let settings = write(&sandbox, "dotfiles/cimate/config.toml", "");
    let kitty_conf = write(&sandbox, "dotfiles/kitty.conf", "font_size 12\n");
    fs::create_dir_all(sandbox.path("config/kitty")).unwrap();
    symlink(settings.parent().unwrap(), sandbox.path("config/cimate")).unwrap();
    symlink(&kitty_conf, kitty(&sandbox, "kitty.conf")).unwrap();
    sandbox.cimate(&["init", "kitty"]).assert().success();
    assert!(read(&kitty_conf).contains("cimate"));

    let (status, output) = uninstall(&sandbox);
    assert!(status.success(), "{output}");
    assert!(kitty(&sandbox, "kitty.conf").is_symlink());
    assert_eq!(read(&kitty_conf), "font_size 12\n");
    assert!(settings.exists());
    assert!(!sandbox.path("config/cimate").is_symlink());
}

#[test]
fn a_config_that_is_broken_does_not_prevent_it() {
    let sandbox = Sandbox::new();
    sandbox.cimate(&["init", "kitty"]).assert().success();
    fs::write(sandbox.settings(), "[nonsense").unwrap();
    let (status, output) = uninstall(&sandbox);
    assert!(status.success(), "{output}");
    assert!(!sandbox.path("config/cimate").exists());
}

#[test]
fn a_kitty_that_keeps_the_wallpaper_does_not_prevent_it() {
    let sandbox = Sandbox::with_kitten(1);
    sandbox.cimate(&["init", "kitty"]).assert().success();
    let mut command = sandbox.cimate(&["uninstall"]);
    let mut terminal = Terminal::open(command.env("KITTY_WINDOW_ID", "1"));
    terminal.wait_for(QUESTION);
    terminal.type_text("y");
    terminal.press(ENTER);
    let (status, output) = terminal.finish();
    assert!(status.success(), "{output}");
    assert!(output.contains("may still be visible"), "{output}");
    assert!(!sandbox.path("data/cimate").exists());
    assert!(!kitty(&sandbox, "cimate.conf").exists());
}

#[test]
fn the_lines_of_the_installer_leave_the_shell() {
    let sandbox = Sandbox::new();
    let own = "alias config='vim ~/.config/cimate/env.sh'\n";
    let shells = [
        ".profile",
        ".bashrc",
        ".bash_profile",
        ".bash_login",
        ".zshenv",
        "zsh/.zshrc",
    ]
    .map(|name| {
        write(
            &sandbox,
            &format!("home/{name}"),
            &format!("{own}\n{SHELL_LINE}"),
        )
    });
    let fish = "home/.config/fish/conf.d/cimate.env.fish";
    let fish = write(
        &sandbox,
        fish,
        "\nsource \"$HOME/.config/cimate/env.fish\"\n",
    );
    for name in ["env.sh", "env.fish", "cimate-receipt.json"] {
        write(&sandbox, &format!("home/.config/cimate/{name}"), "");
    }
    let mut command = sandbox.cimate(&["uninstall"]);
    command
        .env_remove("XDG_CONFIG_HOME")
        .env("ZDOTDIR", sandbox.path("home/zsh"));
    let mut terminal = Terminal::open(&command);
    terminal.wait_for(QUESTION);
    terminal.type_text("y");
    terminal.press(ENTER);
    let (status, output) = terminal.finish();
    assert!(status.success(), "{output}");
    for shell in shells {
        assert_eq!(read(&shell), format!("{own}\n"), "{}", shell.display());
    }
    assert!(!fish.exists());
    assert!(!sandbox.path("home/.config/cimate").exists());
}
