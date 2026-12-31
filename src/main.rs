mod cli;
mod prompt;

use std::io::{self, Write};

use cimate::{
    commands::{self, Program},
    terminal::Terminal,
};
use clap::Parser;

use cli::{Cli, Command, Setting};

fn main() -> anyhow::Result<()> {
    run(Cli::parse().command)
}

fn run(command: Command) -> anyhow::Result<()> {
    match command {
        Command::Init { terminal } => {
            let terminal = commands::choose_terminal(terminal.map(Terminal::from))?;
            let answers = match commands::questions(terminal)? {
                Some(questions) if prompt::can_ask() => Some(prompt::ask(questions)?),
                _ => None,
            };
            let installed = commands::init(terminal, answers)?;
            let (name, first_time) = match terminal {
                Terminal::Kitty => (
                    "Kitty",
                    "The first time, close every Kitty window, open it again, then run",
                ),
                Terminal::Ghostty => ("Ghostty", "Set a wallpaper with"),
            };
            writeln!(
                io::stdout(),
                "Settings are in {}\n{name} is set up in {}\n{first_time} `cimate convert <FILE>`.\nAfter that, saving config.toml changes the wallpaper.",
                installed.settings.display(),
                installed.terminal.display()
            )?;
            if !installed.resumes {
                writeln!(
                    io::stdout(),
                    "\nWithout systemd a video stands still after you reopen Ghostty. Run `cimate off` and `cimate on` to start it."
                )?;
            }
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
        Command::Uninstall => uninstall()?,
        Command::Wait => commands::wait()?,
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

fn uninstall() -> anyhow::Result<()> {
    let mut stdout = io::stdout();
    let traces = commands::traces()?;
    if traces.is_empty() {
        writeln!(stdout, "There is nothing to remove from the terminals.")?;
    } else {
        writeln!(stdout, "This turns the wallpaper off and removes:")?;
        for trace in &traces {
            writeln!(stdout, "  {trace}")?;
        }
        anyhow::ensure!(
            prompt::can_ask(),
            "run `cimate uninstall` in a terminal, it asks before it removes anything"
        );
        prompt::confirm("Remove all of this?")?;
        if !commands::uninstall()? {
            writeln!(
                io::stderr(),
                "The wallpaper may still be visible in open windows until you close them."
            )?;
        }
        writeln!(stdout, "cimate is removed from your terminals.")?;
    }
    match Program::find()? {
        Program::FromCargo => writeln!(
            stdout,
            "Run `cargo uninstall cimate` to remove the program too."
        )?,
        Program::File(path) => writeln!(
            stdout,
            "Delete {} to remove the program too.",
            path.display()
        )?,
    }
    Ok(())
}
