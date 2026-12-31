#![cfg(target_os = "linux")]

mod sandbox;

use std::{
    ffi::OsStr,
    fs::{self, File},
    io::{Read, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt, PermissionsExt, symlink},
    },
    path::{Path, PathBuf},
    process::{self, Child, ExitStatus, Stdio},
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime},
};

use assert_cmd::{Command, cargo::cargo_bin};
use cimate::config::source::TEMPLATE;
use predicates::prelude::*;
use rustix::{
    fs::OFlags,
    pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt},
    termios::{LocalModes, Termios, Winsize, tcgetattr, tcsetwinsize},
};

use sandbox::Sandbox;

const STILL: &str = "tests/fixtures/sample.png";
const PATIENCE: Duration = Duration::from_secs(30);
const ENTER: &str = "\r";
const DOWN: &str = "\x1b[B";
const ESCAPE: &str = "\x1b";
const CONTROL_C: &str = "\x03";
const BACKSPACE: &str = "\x7f";
const SHOW_CURSOR: &str = "\x1b[?25h";
const HIDE_CURSOR: &str = "\x1b[?25l";
const THEME: &str = "Theme";
const SIZE: &str = "Wallpaper size";
const FPS: &str = "FPS of moving wallpapers";
const BRIGHTNESS: &str = "Brightness";

fn until<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(found) = check() {
            return found;
        }
        assert!(start.elapsed() < PATIENCE, "never happened: {what}");
        thread::yield_now();
    }
}

struct Terminal {
    master: File,
    slave: Option<File>,
    before: Termios,
    output: Arc<Mutex<Vec<u8>>>,
    reader: Option<JoinHandle<()>>,
    child: Child,
    seen: usize,
}

impl Terminal {
    fn init(sandbox: &Sandbox) -> Self {
        Self::run(sandbox, &["init"])
    }

    fn run(sandbox: &Sandbox, arguments: &[&str]) -> Self {
        let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
        grantpt(&master).unwrap();
        unlockpt(&master).unwrap();
        let name = ptsname(&master, Vec::new()).unwrap();
        let slave = File::options()
            .read(true)
            .write(true)
            .custom_flags(OFlags::NOCTTY.bits() as i32)
            .open(OsStr::from_bytes(name.to_bytes()))
            .unwrap();
        let size = Winsize {
            ws_row: 40,
            ws_col: 100,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        tcsetwinsize(&slave, size).unwrap();
        let before = tcgetattr(&slave).unwrap();

        let master = File::from(master);
        let output = Arc::new(Mutex::new(Vec::new()));
        let mut source = master.try_clone().unwrap();
        let sink = Arc::clone(&output);
        let reader = thread::spawn(move || {
            let mut chunk = [0; 4096];
            while let Ok(length @ 1..) = source.read(&mut chunk) {
                sink.lock().unwrap().extend_from_slice(&chunk[..length]);
            }
        });

        let isolated = sandbox.cimate(arguments);
        let child = {
            let mut command = process::Command::new(isolated.get_program());
            command.args(isolated.get_args());
            for (name, value) in isolated.get_envs() {
                match value {
                    Some(value) => command.env(name, value),
                    None => command.env_remove(name),
                };
            }
            command
                .env("TERM", "xterm")
                .stdin(Stdio::from(slave.try_clone().unwrap()))
                .stdout(Stdio::from(slave.try_clone().unwrap()))
                .stderr(Stdio::from(slave.try_clone().unwrap()))
                .spawn()
                .unwrap()
        };

        Self {
            master,
            slave: Some(slave),
            before,
            output,
            reader: Some(reader),
            child,
            seen: 0,
        }
    }

    fn modes(&self) -> Termios {
        tcgetattr(self.slave.as_ref().unwrap()).unwrap()
    }

    // A key sent while the terminal is not in raw mode is handled by the terminal itself.
    fn wait_for(&mut self, text: &str) {
        until(text, || {
            let output = self.output.lock().unwrap();
            let new = String::from_utf8_lossy(&output[self.seen..]);
            (!new.is_empty() && new.contains(text)).then_some(())
        });
        until("raw mode", || {
            (!self.modes().local_modes.contains(LocalModes::ICANON)).then_some(())
        });
    }

    fn press(&mut self, key: &str) {
        self.seen = self.output.lock().unwrap().len();
        self.master.write_all(key.as_bytes()).unwrap();
    }

    fn answer(&mut self, question: &str, downs: usize) {
        self.wait_for(question);
        for _ in 0..downs {
            self.press(DOWN);
            self.wait_for("");
        }
        self.press(ENTER);
    }

    fn type_text(&mut self, text: &str) {
        for character in text.chars() {
            self.press(&character.to_string());
            self.wait_for("");
        }
    }

    fn finish(&mut self) -> (ExitStatus, String) {
        let status = until("the end of cimate", || self.child.try_wait().unwrap());
        let after = self.modes();
        assert_eq!(after.input_modes, self.before.input_modes);
        assert_eq!(after.output_modes, self.before.output_modes);
        assert_eq!(after.control_modes, self.before.control_modes);
        assert_eq!(after.local_modes, self.before.local_modes);
        self.slave = None;
        let reader = self.reader.take().unwrap();
        until("the end of the output", || {
            reader.is_finished().then_some(())
        });
        reader.join().unwrap();
        let output = self.output.lock().unwrap();
        (status, String::from_utf8_lossy(&output).into_owned())
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn kitty(sandbox: &Sandbox, name: &str) -> PathBuf {
    sandbox.path("config/kitty").join(name)
}

fn write(sandbox: &Sandbox, name: &str, text: &str) -> PathBuf {
    let path = sandbox.path(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text).unwrap();
    path
}

fn names(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn settings(sandbox: &Sandbox) -> String {
    fs::read_to_string(sandbox.settings()).unwrap()
}

#[test]
fn enter_all_the_way_gives_the_default_settings() {
    let sandbox = Sandbox::new();
    let mut terminal = Terminal::init(&sandbox);
    for question in [THEME, SIZE, FPS, BRIGHTNESS] {
        terminal.answer(question, 0);
    }
    let (status, output) = terminal.finish();
    assert!(status.success(), "{output}");
    assert!(output.contains("(recommended)"), "{output}");
    assert!(output.contains("cimate convert"), "{output}");
    assert_eq!(settings(&sandbox), TEMPLATE);
    assert!(kitty(&sandbox, "cimate.conf").exists());
    assert_eq!(
        fs::read_to_string(kitty(&sandbox, "kitty.conf")).unwrap(),
        "include cimate.conf\n"
    );
}

#[test]
fn an_arrow_picks_another_value_and_changes_only_that_line() {
    let sandbox = Sandbox::new();
    sandbox.cimate(&["init"]).assert().success();
    let mut terminal = Terminal::init(&sandbox);
    terminal.answer(THEME, 0);
    terminal.answer(SIZE, 0);
    terminal.answer(FPS, 1);
    terminal.answer(BRIGHTNESS, 0);
    let (status, output) = terminal.finish();
    assert!(status.success(), "{output}");
    assert_eq!(settings(&sandbox), TEMPLATE.replace("fps = 10", "fps = 5"));
}

#[test]
fn cancelling_changes_nothing() {
    for key in [CONTROL_C, ESCAPE] {
        let sandbox = Sandbox::new();
        let mut terminal = Terminal::init(&sandbox);
        terminal.answer(THEME, 1);
        terminal.answer(SIZE, 1);
        terminal.wait_for(FPS);
        terminal.press(key);
        let (status, output) = terminal.finish();
        assert_eq!(status.code(), Some(1), "{output}");
        assert!(output.contains("nothing was changed"), "{output}");
        assert!(output.rfind(SHOW_CURSOR) > output.rfind(HIDE_CURSOR));
        assert!(!sandbox.settings().exists());
        assert!(!kitty(&sandbox, "").exists());
    }
}

#[test]
fn cancelling_leaves_old_settings_where_they_are() {
    let sandbox = Sandbox::new();
    let old = write(&sandbox, "config/cimate/config", "brightness=40\n");
    let mut terminal = Terminal::init(&sandbox);
    terminal.answer(THEME, 0);
    terminal.answer(SIZE, 0);
    terminal.answer(FPS, 0);
    terminal.wait_for("40 (current)");
    terminal.press(CONTROL_C);
    let (status, output) = terminal.finish();
    assert_eq!(status.code(), Some(1), "{output}");
    assert_eq!(fs::read_to_string(&old).unwrap(), "brightness=40\n");
    assert_eq!(names(old.parent().unwrap()), ["config"]);
    assert!(!sandbox.state().exists());
}

#[test]
fn a_typed_value_is_asked_again_until_it_is_valid() {
    let sandbox = Sandbox::new();
    let mut terminal = Terminal::init(&sandbox);
    terminal.answer(THEME, 0);
    terminal.answer(SIZE, 3);
    terminal.wait_for("WIDTHxHEIGHT");
    terminal.type_text("640x36");
    terminal.press(ENTER);
    terminal.wait_for("from 640x360 to 7680x4320");
    terminal.type_text("0");
    terminal.press(ENTER);
    terminal.answer(FPS, 0);
    terminal.answer(BRIGHTNESS, 3);
    terminal.wait_for("Brightness in percent");
    terminal.type_text("101");
    terminal.press(ENTER);
    terminal.wait_for("from 0 to 100");
    terminal.press(BACKSPACE);
    terminal.wait_for("");
    terminal.press(ENTER);
    let (status, output) = terminal.finish();
    assert!(status.success(), "{output}");
    let expected = TEMPLATE
        .replace("size = \"1920x1080\"", "size = \"640x360\"")
        .replace("brightness = 15", "brightness = 10");
    assert_eq!(settings(&sandbox), expected);
}

#[test]
fn init_leaves_the_wallpaper_to_convert() {
    let sandbox = Sandbox::with_kitten(0);
    sandbox.convert(STILL).assert().success();
    let wallpaper = fs::read(sandbox.wallpaper()).unwrap();
    fs::remove_file(sandbox.path("kitten.log")).unwrap();

    let mut terminal = Terminal::init(&sandbox);
    terminal.answer(THEME, 0);
    terminal.answer(SIZE, 1);
    terminal.answer(FPS, 0);
    terminal.answer(BRIGHTNESS, 0);
    let (status, output) = terminal.finish();
    assert!(status.success(), "{output}");
    assert!(sandbox.kitten_arguments().is_empty());
    assert_eq!(fs::read(sandbox.wallpaper()).unwrap(), wallpaper);

    sandbox.convert(STILL).assert().success();
    assert_eq!(sandbox.picture().dimensions(), (2560, 1440));
}

#[test]
fn a_damaged_config_is_reported_before_any_question() {
    let sandbox = Sandbox::new();
    let text = "[color]\nbrightness = 900\n";
    write(&sandbox, "config/cimate/config.toml", text);
    let mut terminal = Terminal::init(&sandbox);
    let (status, output) = terminal.finish();
    assert_eq!(status.code(), Some(1), "{output}");
    assert!(!output.contains(THEME), "{output}");
    assert_eq!(settings(&sandbox), text);
    assert!(!kitty(&sandbox, "").exists());
    assert!(!sandbox.path("data").exists());
}

#[test]
fn damaged_old_settings_stop_init() {
    let sandbox = Sandbox::new();
    let old = write(&sandbox, "config/cimate/config", "brightness=900\n");
    sandbox
        .cimate(&["init"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("brightness=900"));
    assert_eq!(names(old.parent().unwrap()), ["config"]);
    assert!(!kitty(&sandbox, "").exists());
    assert!(!sandbox.path("data").exists());
}

#[test]
fn without_a_terminal_init_asks_nothing() {
    let sandbox = Sandbox::new();
    sandbox
        .cimate(&["init"])
        .assert()
        .success()
        .stderr(predicate::str::is_empty())
        .stdout(
            predicate::str::contains(sandbox.settings().to_str().unwrap()).and(
                predicate::str::contains(
                    kitty(&sandbox, "").to_str().unwrap().trim_end_matches('/'),
                ),
            ),
        );
    assert_eq!(settings(&sandbox), TEMPLATE);
    assert!(kitty(&sandbox, "cimate.conf").exists());
}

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
    sandbox::program::install(&fake, "#!/bin/sh\necho \"$@\" >&3\n");
    let text = fs::read_to_string(&script).unwrap();
    let text = text.replace(program.to_str().unwrap(), fake.to_str().unwrap());
    sandbox::program::install(&script, &text);

    for (reader, started) in [("kitty", "resume\n"), ("kitten", "")] {
        let reader = sandbox.path(reader);
        // The output ends only when nothing in the background holds it open any more.
        sandbox::program::install(&reader, "#!/bin/sh\nexec 3>&1\n\"$1\"\nexit\n");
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
fn without_a_terminal_init_keeps_the_config() {
    let sandbox = Sandbox::new();
    let text = "\u{feff}# mine\r\n[color]\r\nbrightness = 40 # dim\r\n";
    write(&sandbox, "config/cimate/config.toml", text);
    sandbox.cimate(&["init"]).assert().success();
    assert_eq!(settings(&sandbox), text);
}

#[test]
fn the_same_answers_rewrite_nothing() {
    let sandbox = Sandbox::new();
    sandbox.cimate(&["init"]).assert().success();
    let files = [
        sandbox.settings(),
        kitty(&sandbox, "cimate.conf"),
        kitty(&sandbox, "cimate.sh"),
        kitty(&sandbox, "kitty.conf"),
    ];
    let long_ago = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    let inodes = files.each_ref().map(|file| {
        File::options()
            .write(true)
            .open(file)
            .unwrap()
            .set_modified(long_ago)
            .unwrap();
        fs::metadata(file).unwrap().ino()
    });

    sandbox.cimate(&["init"]).assert().success();
    let mut terminal = Terminal::init(&sandbox);
    for question in [THEME, SIZE, FPS, BRIGHTNESS] {
        terminal.answer(question, 0);
    }
    let (status, output) = terminal.finish();
    assert!(status.success(), "{output}");

    for (file, inode) in files.iter().zip(inodes) {
        let metadata = fs::metadata(file).unwrap();
        assert_eq!(metadata.modified().unwrap(), long_ago, "{}", file.display());
        assert_eq!(metadata.ino(), inode, "{}", file.display());
    }
}

#[test]
fn init_uses_the_config_beside_the_program() {
    let sandbox = Sandbox::new();
    let program = sandbox.path("portable/cimate");
    let beside = write(&sandbox, "portable/config.toml", "# mine\n");
    let copied = process::Command::new("cp")
        .args([cargo_bin!("cimate"), &program])
        .status()
        .unwrap();
    assert!(copied.success());
    let mut command = Command::new(&program);
    sandbox
        .isolate(&mut command)
        .arg("init")
        .assert()
        .success()
        .stdout(predicate::str::contains(beside.to_str().unwrap()));
    assert_eq!(fs::read_to_string(&beside).unwrap(), "# mine\n");
    assert!(!sandbox.settings().exists());
}

#[test]
fn config_init_is_gone() {
    let sandbox = Sandbox::new();
    sandbox.cimate(&["config", "init"]).assert().code(2);
    assert!(!sandbox.settings().exists());
}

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
    // Root writes a read-only file all the same, so there is nothing to refuse.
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
