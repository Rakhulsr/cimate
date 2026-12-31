pub mod ascii;
pub mod commands;
pub mod config;
pub mod decoder;
pub mod error;
mod file;
pub mod player;
pub mod state;
pub mod terminal;
pub mod theme;
pub mod trace;
pub mod wallpaper;

pub use error::{Error, Result};
