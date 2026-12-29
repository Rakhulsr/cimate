use std::{fs, path::Path, process::Command};

// Linux refuses to run a file that is open for writing, and a process another test is starting holds
// a copy of every open file until it runs its own program.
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
