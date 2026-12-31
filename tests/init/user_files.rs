use std::{
    fs::{self, File},
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    path::{Path, PathBuf},
};

use assert_cmd::{Command, cargo::cargo_bin};
use predicates::prelude::*;

use super::{
    files::{STILL, kitty, names, settings, write},
    sandbox::Sandbox,
    terminal::{ESCAPE, SIZE, THEME, Terminal},
};

fn on_a_full_disk(sandbox: &Sandbox, arguments: &str) -> Command {
    let mut command = Command::new("/bin/sh");
    command
        .arg("-c")
        .arg(format!(
            "trap '' XFSZ; ulimit -f 0; exec \"$1\" {arguments}"
        ))
        .arg("sh")
        .arg(cargo_bin!("cimate"));
    sandbox.isolate(&mut command);
    command
}

#[test]
fn a_full_disk_keeps_the_config() {
    let sandbox = Sandbox::new();
    let text = "# mine\n[color]\nbrightness = 20\n";
    let path = write(&sandbox, "config/cimate/config.toml", text);
    on_a_full_disk(&sandbox, "config brightness 50")
        .assert()
        .code(1)
        .stderr(predicate::str::contains("config.toml"));
    assert_eq!(settings(&sandbox), text);
    assert_eq!(names(path.parent().unwrap()), ["config.toml"]);
}

#[test]
fn a_full_disk_keeps_kitty_conf_and_leaves_no_empty_backup() {
    for backup in [None, Some("font_size 10\n")] {
        let sandbox = Sandbox::new();
        sandbox.cimate(&["init"]).assert().success();
        fs::write(kitty(&sandbox, "kitty.conf"), "font_size 11.5\n").unwrap();
        if let Some(backup) = backup {
            fs::write(kitty(&sandbox, "kitty.conf.cimate-bak"), backup).unwrap();
        }
        let before = names(&kitty(&sandbox, ""));

        on_a_full_disk(&sandbox, "init")
            .assert()
            .code(1)
            .stderr(predicate::str::contains("kitty.conf"));

        assert_eq!(
            fs::read_to_string(kitty(&sandbox, "kitty.conf")).unwrap(),
            "font_size 11.5\n"
        );
        assert_eq!(names(&kitty(&sandbox, "")), before);
    }
}

fn linked(sandbox: &Sandbox, link: &Path, name: &str, text: &str) -> PathBuf {
    let target = write(sandbox, &format!("dotfiles/{name}"), text);
    fs::set_permissions(&target, fs::Permissions::from_mode(0o600)).unwrap();
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    symlink(format!("../../dotfiles/{name}"), link).unwrap();
    target
}

fn assert_still_linked(link: &Path, target: &Path) {
    assert!(fs::symlink_metadata(link).unwrap().is_symlink());
    assert_eq!(fs::metadata(target).unwrap().mode() & 0o7777, 0o600);
}

#[test]
fn a_linked_config_stays_a_link_with_its_permissions() {
    let sandbox = Sandbox::new();
    let link = sandbox.settings();
    let target = linked(&sandbox, &link, "config.toml", "[wallpaper]\nfps = 10\n");
    sandbox.cimate(&["config", "fps", "5"]).assert().success();
    assert_still_linked(&link, &target);
    assert_eq!(
        fs::read_to_string(&target).unwrap(),
        "[wallpaper]\nfps = 5\n"
    );
}

#[test]
fn a_linked_kitty_conf_stays_a_link_with_its_permissions() {
    let sandbox = Sandbox::new();
    let link = kitty(&sandbox, "kitty.conf");
    let target = linked(&sandbox, &link, "kitty.conf", "font_size 11.5\n");
    sandbox.cimate(&["init"]).assert().success();
    assert_still_linked(&link, &target);
    assert_eq!(
        fs::read_to_string(&target).unwrap(),
        "font_size 11.5\ninclude cimate.conf\n"
    );
}

#[test]
fn a_read_only_config_is_refused() {
    let sandbox = Sandbox::new();
    let text = "[wallpaper]\nfps = 10\n";
    let path = write(&sandbox, "config/cimate/config.toml", text);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o400)).unwrap();
    if File::options().write(true).open(&path).is_ok() {
        return;
    }
    sandbox
        .cimate(&["config", "fps", "5"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("config.toml"));
    assert_eq!(settings(&sandbox), text);
}

#[test]
fn a_second_terminal_takes_the_settings_of_the_first_without_asking() {
    for (first, second, set_up) in [
        ("kitty", "ghostty", "data/cimate/ghostty.conf"),
        ("ghostty", "kitty", "config/kitty/cimate.conf"),
    ] {
        let sandbox = Sandbox::new();
        write(&sandbox, "config/ghostty/config", "");
        sandbox.cimate(&["init", first]).assert().success();
        let chosen = settings(&sandbox).replace("fps = 10", "fps = 7");
        fs::write(sandbox.settings(), &chosen).unwrap();

        let mut terminal = Terminal::run(&sandbox, &["init", second]);
        let (status, output) = terminal.finish();
        assert!(status.success(), "{output}");
        assert!(!output.contains(THEME), "{output}");
        assert!(sandbox.path(set_up).exists());
        assert_eq!(settings(&sandbox), chosen);

        let mut terminal = Terminal::run(&sandbox, &["init", second]);
        terminal.answer(THEME, 0);
        terminal.wait_for(SIZE);
        terminal.press(ESCAPE);
        terminal.finish();
    }
}

#[test]
fn the_configs_of_the_user_only_ever_get_one_line() {
    let sandbox = Sandbox::with_kitten(0);
    let mine: &[u8] =
        b"# mine \xff\r\nfont-size = 12\n\n  theme = x # keep\nbackground-image = /a.png";
    let ghostty = write(&sandbox, "config/ghostty/config", "");
    let kitty = write(&sandbox, "config/kitty/kitty.conf", "");
    fs::write(&ghostty, mine).unwrap();
    fs::write(&kitty, mine).unwrap();

    for arguments in [
        &["init", "kitty"][..],
        &["init", "ghostty"],
        &["convert", STILL],
        &["config", "brightness", "40"],
        &["off"],
        &["on"],
        &["init", "kitty"],
        &["init", "ghostty"],
    ] {
        sandbox.cimate(arguments).assert().success();
    }

    let own = sandbox.path("data/cimate/ghostty.conf");
    for (file, line) in [
        (&ghostty, format!("\nconfig-file = ?{}\n", own.display())),
        (&kitty, "\ninclude cimate.conf\n".to_owned()),
    ] {
        assert_eq!(fs::read(file).unwrap(), [mine, line.as_bytes()].concat());
        let mut backup = file.clone().into_os_string();
        backup.push(".cimate-bak");
        assert_eq!(fs::read(backup).unwrap(), mine);
    }
    assert_eq!(
        names(&sandbox.path("config/ghostty")),
        ["config", "config.cimate-bak"]
    );
    assert_eq!(
        names(&sandbox.path("config/kitty")),
        [
            "cimate.conf",
            "cimate.sh",
            "kitty.conf",
            "kitty.conf.cimate-bak"
        ]
    );
}
