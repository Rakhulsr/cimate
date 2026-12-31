use std::{
    fs,
    time::{Duration, SystemTime},
};

use super::{files::kitty, sandbox::Sandbox};

#[test]
fn init_writes_its_own_kitty_file_and_includes_it_once() {
    let sandbox = Sandbox::new();
    fs::create_dir_all(kitty(&sandbox, "")).unwrap();
    fs::write(kitty(&sandbox, "kitty.conf"), "font_size 11.5").unwrap();

    for _ in 0..2 {
        sandbox.cimate(&["init"]).assert().success();
    }

    assert_eq!(
        fs::read_to_string(kitty(&sandbox, "kitty.conf")).unwrap(),
        "font_size 11.5\ninclude cimate.conf\n"
    );
    assert_eq!(
        fs::read_to_string(kitty(&sandbox, "kitty.conf.cimate-bak")).unwrap(),
        "font_size 11.5"
    );
    let own = fs::read_to_string(kitty(&sandbox, "cimate.conf")).unwrap();
    let settings: Vec<&str> = own
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    let picture = format!("background_image {}", sandbox.wallpaper().display());
    assert_eq!(
        settings,
        [
            "allow_remote_control password",
            "remote_control_password \"\" set-background-image",
            "listen_on unix:cimate",
            "geninclude cimate.sh",
            picture.as_str(),
            "background_image_layout cscaled",
            "background_image_linear yes",
            "resize_debounce_time 0",
            "background_tint 0.0",
        ]
    );
}

#[test]
fn repeating_init_writes_nothing_so_kitty_keeps_its_zoom() {
    let sandbox = Sandbox::new();
    sandbox.cimate(&["init"]).assert().success();
    let files = ["cimate.conf", "kitty.conf"].map(|name| kitty(&sandbox, name));
    let long_ago = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    for file in &files {
        fs::File::options()
            .write(true)
            .open(file)
            .unwrap()
            .set_modified(long_ago)
            .unwrap();
    }

    sandbox.cimate(&["init"]).assert().success();
    for file in &files {
        let modified = fs::metadata(file).unwrap().modified().unwrap();
        assert_eq!(modified, long_ago, "{}", file.display());
    }
}

#[test]
fn init_replaces_an_outdated_file_of_its_own() {
    let sandbox = Sandbox::new();
    sandbox.cimate(&["init"]).assert().success();
    let current = fs::read(kitty(&sandbox, "cimate.conf")).unwrap();
    fs::write(kitty(&sandbox, "cimate.conf"), "background_tint 0.9\n").unwrap();
    sandbox.cimate(&["init"]).assert().success();
    assert_eq!(fs::read(kitty(&sandbox, "cimate.conf")).unwrap(), current);
}

#[test]
fn init_works_without_an_existing_kitty_config() {
    let sandbox = Sandbox::new();
    sandbox.cimate(&["init"]).assert().success();
    assert_eq!(
        fs::read_to_string(kitty(&sandbox, "kitty.conf")).unwrap(),
        "include cimate.conf\n"
    );
    assert!(!kitty(&sandbox, "kitty.conf.cimate-bak").exists());
}
