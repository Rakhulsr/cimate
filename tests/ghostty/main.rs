#![cfg(target_os = "linux")]

#[path = "../sandbox/ghostty.rs"]
mod ghostty;
#[path = "../sandbox/mod.rs"]
mod sandbox;
mod service;
mod setup;
mod showing;
mod window;

use sandbox::program;
