use std::path::PathBuf;

use cimate::{
    config::{Brightness, FrameRate},
    wallpaper::Size,
};
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    version,
    about = "Turn an image or a video into an ASCII art terminal background",
    disable_help_subcommand = true
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    #[command(about = "Choose the settings and set up Kitty")]
    Init,
    #[command(about = "Set an image or a video as ASCII art background of Kitty")]
    Convert { image_path: PathBuf },
    #[command(about = "Show the last wallpaper again after `cimate off`")]
    On,
    #[command(about = "Remove the wallpaper from Kitty until `cimate on`")]
    Off,
    #[command(
        about = "Show the last wallpaper again, run by Kitty when it is opened",
        hide = true
    )]
    Resume,
    #[command(about = "Show or change the settings", disable_help_subcommand = true)]
    Config {
        #[command(subcommand)]
        setting: Option<Setting>,
    },
}

#[derive(Subcommand)]
pub enum Setting {
    #[command(about = "From 0 (black) to 100 (as bright as the image), default 15")]
    Brightness { percent: Brightness },
    #[command(about = "WIDTHxHEIGHT from 640x360 to 7680x4320, default 1920x1080")]
    Size { pixels: Size },
    #[command(about = "Frames per second of a moving wallpaper, from 1 to 30, default 10")]
    Fps { rate: FrameRate },
}
