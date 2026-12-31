use std::path::PathBuf;

use super::sandbox::Sandbox;

pub const STILL: &str = "tests/fixtures/sample.png";
pub const ANIMATED: &str = "tests/fixtures/sample.gif";

pub fn kitty(sandbox: &Sandbox, name: &str) -> PathBuf {
    sandbox.path("config/kitty").join(name)
}
