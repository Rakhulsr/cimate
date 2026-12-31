#![cfg(target_os = "linux")]

mod files;
#[path = "../sandbox/ghostty.rs"]
mod ghostty;
mod questions;
#[path = "../sandbox/mod.rs"]
mod sandbox;
mod startup;
mod terminal;
mod uninstall;
mod user_files;

use sandbox::program;
