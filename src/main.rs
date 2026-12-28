mod cli;

use cimate::commands;
use clap::Parser;

use cli::{Cli, Command, Setting};

fn main() -> anyhow::Result<()> {
    run(Cli::parse().command)?;
    Ok(())
}

fn run(command: Command) -> cimate::Result<()> {
    match command {
        Command::Init => println!(
            "Kitty is set up in {}. Close every Kitty window, open it again, then run `cimate convert <IMAGE_PATH>`.",
            commands::init()?.display()
        ),
        Command::Convert { image_path } => commands::convert(&image_path)?,
        Command::Config { setting: None } => {
            let config = commands::settings()?;
            println!("brightness {}", config.brightness);
            println!("size {}", config.size);
            if let Some(image) = config.image {
                println!("image {}", image.display());
            }
        }
        Command::Config {
            setting: Some(Setting::Brightness { percent }),
        } => commands::set_brightness(percent)?,
        Command::Config {
            setting: Some(Setting::Size { pixels }),
        } => commands::set_size(pixels)?,
    }
    Ok(())
}
