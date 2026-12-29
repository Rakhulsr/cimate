mod sandbox;

use std::{fs, path::PathBuf, process};

use assert_cmd::{Command, cargo::cargo_bin};
use predicates::prelude::*;

use sandbox::Sandbox;

const STILL: &str = "tests/fixtures/sample.png";
const SMALL: &str = "[wallpaper]\nsize = \"640x360\"\n";

fn write(sandbox: &Sandbox, name: &str, text: &str) -> PathBuf {
    let path = sandbox.path(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text).unwrap();
    path
}

fn converted(sandbox: &Sandbox, settings: &str) -> image::RgbImage {
    write(sandbox, "config/cimate/config.toml", settings);
    sandbox.convert(STILL).assert().success();
    sandbox.picture()
}

fn themed(sandbox: &Sandbox, theme: &str) -> image::RgbImage {
    converted(sandbox, &format!("theme = \"{theme}\"\n{SMALL}"))
}

#[test]
fn without_a_theme_the_wallpaper_looks_as_it_always_did() {
    let sandbox = Sandbox::with_kitten(0);
    let expected = image::open("tests/fixtures/wallpaper.png")
        .unwrap()
        .into_rgb8();
    assert!(converted(&sandbox, SMALL) == expected);
    assert!(themed(&sandbox, "default") == expected);
}

#[test]
fn every_built_in_theme_has_its_own_look() {
    let sandbox = Sandbox::with_kitten(0);
    let looks = ["default", "airy", "chunky", "mono"].map(|theme| themed(&sandbox, theme));
    for (index, look) in looks.iter().enumerate() {
        assert!(!looks[..index].contains(look));
    }
}

#[test]
fn the_theme_stays_when_a_setting_changes() {
    let greenest = |picture: image::RgbImage| {
        assert!(picture.pixels().all(|pixel| {
            let [red, green, blue] = pixel.0;
            red <= blue && blue <= green
        }));
        picture.pixels().map(|pixel| pixel.0[1]).max().unwrap()
    };
    let sandbox = Sandbox::with_kitten(0);
    let dim = greenest(themed(&sandbox, "mono"));
    sandbox
        .cimate(&["config", "brightness", "100"])
        .assert()
        .success();
    assert!(greenest(sandbox.picture()) > dim * 3);
    assert!(!sandbox.kitten_arguments().is_empty());
    assert!(sandbox.state().exists());
}

#[test]
fn a_terminal_background_is_saved_as_transparency() {
    let sandbox = Sandbox::with_kitten(0);
    converted(
        &sandbox,
        &format!("{SMALL}[color]\nbackground = \"terminal\"\n"),
    );
    let wallpaper = image::open(sandbox.wallpaper()).unwrap().into_rgba8();
    assert!(wallpaper.pixels().any(|pixel| pixel.0[3] == 0));
    assert!(wallpaper.pixels().any(|pixel| pixel.0[3] > 200));
}

#[test]
fn extreme_numbers_still_make_a_wallpaper() {
    let sandbox = Sandbox::with_kitten(0);
    let most = u32::MAX;
    for text in [
        format!("[ascii]\npixel_size = {most}\nspacing = {most}\n[layout]\npadding = {most}\n"),
        format!("[layout]\npadding = {most}\nfit = \"contain\"\n"),
        format!("[ascii]\nspacing = {most}\n[color]\ncontrast = 1e300\ndark_cutoff = 100\n"),
    ] {
        let picture = converted(&sandbox, &format!("{SMALL}{text}"));
        assert_eq!(picture.dimensions(), (640, 360));
    }
}

#[test]
fn config_init_writes_one_file_once() {
    let sandbox = Sandbox::new();
    let settings = sandbox.settings();
    let init = || {
        sandbox
            .cimate(&["config", "init"])
            .assert()
            .success()
            .stdout(format!("{}\n", settings.display()));
    };
    init();
    assert!(fs::read_to_string(&settings).unwrap().contains("theme = "));
    let folder = fs::read_dir(settings.parent().unwrap()).unwrap();
    assert_eq!(folder.count(), 1);
    fs::write(&settings, "# mine\n").unwrap();
    init();
    assert_eq!(fs::read_to_string(&settings).unwrap(), "# mine\n");
}

#[test]
fn config_init_reports_a_folder_it_cannot_write() {
    let sandbox = Sandbox::new();
    fs::create_dir_all(sandbox.path("config")).unwrap();
    let blocked = sandbox.path("config/cimate");
    fs::write(&blocked, "").unwrap();
    sandbox.cimate(&["config", "init"]).assert().code(1).stderr(
        predicate::str::contains("cannot access")
            .and(predicate::str::contains(blocked.to_str().unwrap())),
    );
}

#[test]
fn changing_a_setting_changes_one_line() {
    let sandbox = Sandbox::new();
    sandbox.cimate(&["config", "init"]).assert().success();
    let before = fs::read_to_string(sandbox.settings()).unwrap();
    sandbox.cimate(&["config", "fps", "5"]).assert().success();
    let after = fs::read_to_string(sandbox.settings()).unwrap();
    assert_eq!(after, before.replace("fps = 10", "fps = 5"));
    assert_ne!(after, before);
}

#[test]
fn old_settings_are_moved_once() {
    let sandbox = Sandbox::with_kitten(0);
    let image = fs::canonicalize(STILL).unwrap();
    let text = format!(
        "brightness=40\nsize=800x600\nfps=5\nimage={}\n",
        image.display()
    );
    let old = write(&sandbox, "config/cimate/config", &text);
    let shown = format!(
        "brightness 40\nsize 800x600\nfps 5\nimage {}\n",
        image.display()
    );
    for _ in 0..2 {
        sandbox
            .cimate(&["config"])
            .assert()
            .success()
            .stdout(shown.clone());
        assert!(!old.exists());
        assert_eq!(fs::read_to_string(old.with_extension("bak")).unwrap(), text);
    }
    let settings = fs::read_to_string(sandbox.settings()).unwrap();
    assert!(settings.contains("# Frames per second"));
    sandbox
        .cimate(&["config", "brightness", "50"])
        .assert()
        .success();
    assert_eq!(sandbox.picture().dimensions(), (800, 600));
}

#[test]
fn damaged_old_settings_are_reported_and_kept() {
    let sandbox = Sandbox::new();
    let old = write(&sandbox, "config/cimate/config", "brightness=900\n");
    sandbox
        .cimate(&["config"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("brightness=900"));
    assert!(old.exists());
    assert!(!sandbox.settings().exists());
}

#[test]
fn a_config_beside_the_program_wins() {
    let sandbox = Sandbox::with_kitten(0);
    let program = sandbox.path("portable/cimate");
    write(
        &sandbox,
        "portable/config.toml",
        "[wallpaper]\nsize = \"640x360\"\n[color]\nbrightness = 0\n",
    );
    write(
        &sandbox,
        "config/cimate/config.toml",
        "[wallpaper]\nsize = \"800x600\"\n",
    );
    let copied = process::Command::new("cp")
        .args([cargo_bin!("cimate"), &program])
        .status()
        .unwrap();
    assert!(copied.success());
    let mut command = Command::new(&program);
    sandbox
        .isolate(&mut command)
        .args(["convert", STILL])
        .assert()
        .success();
    let picture = sandbox.picture();
    assert_eq!(picture.dimensions(), (640, 360));
    assert!(picture.pixels().all(|pixel| pixel.0 == [0; 3]));
}
