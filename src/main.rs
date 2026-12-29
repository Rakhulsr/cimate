mod cli;

use std::io::{self, Write};

use cimate::commands;
use clap::Parser;

use cli::{Cli, Command, Setting};

fn main() -> anyhow::Result<()> {
    run(Cli::parse().command)
}

fn run(command: Command) -> anyhow::Result<()> {
    match command {
        Command::Init => writeln!(
            io::stdout(),
            "Kitty is set up in {}. Close every Kitty window, open it again, then run `cimate convert <IMAGE_PATH>`.",
            commands::init()?.display()
        )?,
        Command::Convert { image_path } => commands::convert(&image_path)?,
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
            setting: Some(Setting::Init),
        } => writeln!(io::stdout(), "{}", commands::export_config()?.display())?,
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
