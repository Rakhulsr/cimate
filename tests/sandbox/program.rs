use std::{fs, path::Path, process::Command};

pub fn install(path: &Path, script: &str) {
    let source = path.with_extension("source");
    fs::write(&source, script).unwrap();
    let status = Command::new("install")
        .args(["-m", "755"])
        .args([source.as_path(), path])
        .status()
        .unwrap();
    assert!(status.success());
}
