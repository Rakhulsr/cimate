mod cli;
mod prompt;

use std::io::{self, Write};

use cimate::commands;
use clap::Parser;

use cli::{Cli, Command, Setting};

fn main() -> anyhow::Result<()> {
    run(Cli::parse().command)
}

fn run(command: Command) -> anyhow::Result<()> {
    match command {
        Command::Init => {
            let questions = commands::questions()?;
            let answers = if prompt::can_ask() {
                Some(prompt::ask(questions)?)
            } else {
                None
            };
            let installed = commands::init(answers)?;
            writeln!(
                io::stdout(),
                "Settings are in {}\nKitty is set up in {}\nThe first time, close every Kitty window, open it again, then run `cimate convert <IMAGE_PATH>`.\nAfter that, saving config.toml changes the wallpaper.",
                installed.settings.display(),
                installed.kitty.display()
            )?;
        }
        Command::Convert { image_path } => commands::convert(&image_path)?,
        Command::On => commands::on()?,
        Command::Off => {
            let refusals = commands::off()?;
            if refusals > 0 {
                writeln!(
                    io::stderr(),
                    "cimate is off, but the wallpaper may still be visible in {refusals} other running Kitty"
                )?;
            }
        }
        Command::Resume => commands::resume()?,
        Command::Config { setting: None } => {
            let config = commands::settings()?;
            let mut stdout = io::stdout();
            writeln!(stdout, "brightness {}", config.brightness)?;
            writeln!(stdout, "size {}", config.size)?;
            writeln!(stdout, "fps {}", config.frame_rate)?;
            if let Some(image) = config.image {
                writeln!(stdout, "image {}", image.display())?;
            }
        }
        Command::Config {
            setting: Some(Setting::Brightness { percent }),
        } => commands::set_brightness(percent)?,
        Command::Config {
            setting: Some(Setting::Size { pixels }),
        } => commands::set_size(pixels)?,
        Command::Config {
            setting: Some(Setting::Fps { rate }),
        } => commands::set_frame_rate(rate)?,
    }
    Ok(())
}
