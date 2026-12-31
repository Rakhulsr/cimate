use std::{
    fs,
    path::{Path, PathBuf},
};

use super::sandbox::Sandbox;

pub const STILL: &str = "tests/fixtures/sample.png";

pub fn kitty(sandbox: &Sandbox, name: &str) -> PathBuf {
    sandbox.path("config/kitty").join(name)
}

pub fn write(sandbox: &Sandbox, name: &str, text: &str) -> PathBuf {
    let path = sandbox.path(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text).unwrap();
    path
}

pub fn names(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

pub fn settings(sandbox: &Sandbox) -> String {
    fs::read_to_string(sandbox.settings()).unwrap()
}
