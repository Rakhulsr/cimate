#![cfg(target_os = "linux")]

mod both_terminals;
mod desk;
mod film;
#[path = "../sandbox/ghostty.rs"]
mod ghostty;
mod kitty;
mod playing;
mod process;
#[path = "../sandbox/program.rs"]
mod program;
mod restart;
mod saves;
mod settings;
mod startup;
mod still;
mod switch;
mod windows;
