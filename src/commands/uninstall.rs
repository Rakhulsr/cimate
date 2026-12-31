use std::{
    env, fs,
    path::{Path, PathBuf},
};

use super::wait_for_other_commands;
use crate::{
    Error, Result,
    config::{base_directory, source::Directories},
    player,
    terminal::{ghostty, kitty},
    trace::Trace,
    wallpaper::data_directory,
};

const SHELL_FILES: [&str; 6] = [
    ".profile",
    ".bashrc",
    ".bash_profile",
    ".bash_login",
    ".zshrc",
    ".zshenv",
];
const FISH_FILE: &str = ".config/fish/conf.d/cimate.env.fish";

pub enum Program {
    FromCargo,
    File(PathBuf),
}

impl Program {
    pub fn find() -> Result<Self> {
        let path = env::current_exe().map_err(Error::Program)?;
        Ok(if is_from_cargo(&path) {
            Self::FromCargo
        } else {
            Self::File(path)
        })
    }
}

pub fn traces() -> Result<Vec<Trace>> {
    let directories = Directories::find()?;
    let mut traces = kitty::traces()?;
    traces.extend(ghostty::traces()?);
    traces.extend(shell_traces(directories.user())?);
    for folder in [
        directories.user().to_owned(),
        player::cache_directory()?,
        data_directory()?,
    ] {
        traces.extend(Trace::folder(folder)?);
    }
    Ok(traces)
}

pub fn uninstall() -> Result<bool> {
    let _turn = wait_for_other_commands()?;
    ghostty::service::remove()?;
    player::stop()?;
    let ghostty = ghostty::clear();
    let kitty = kitty::clear_background();
    for trace in traces()? {
        trace.remove()?;
    }
    Ok(ghostty.is_ok() && matches!(kitty, Ok(0)))
}

fn shell_traces(settings: &Path) -> Result<Vec<Trace>> {
    let home = base_directory("HOME", "")?;
    let zsh = base_directory("ZDOTDIR", "")?;
    let mut directories = vec![home.as_path()];
    if zsh != home {
        directories.push(&zsh);
    }
    let mut traces = Vec::new();
    for directory in directories {
        for name in SHELL_FILES {
            let is_own = |line: &str| loads_own_path(line, settings, &home);
            traces.extend(Trace::lines(&directory.join(name), is_own)?);
        }
    }
    traces.extend(Trace::file(home.join(FISH_FILE)));
    Ok(traces)
}

fn loads_own_path(line: &str, settings: &Path, home: &Path) -> bool {
    let line = line.trim();
    let Some(script) = line
        .strip_prefix(". ")
        .or_else(|| line.strip_prefix("source "))
    else {
        return false;
    };
    let script = script.trim().trim_matches('"');
    let script = match script.strip_prefix("$HOME/") {
        Some(script) => home.join(script),
        None => script.into(),
    };
    script == settings.join("env.sh")
}

fn is_from_cargo(program: &Path) -> bool {
    program
        .parent()
        .and_then(Path::parent)
        .and_then(|root| fs::read_to_string(root.join(".crates.toml")).ok())
        .is_some_and(|installed| installed.contains("\"cimate "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_line_of_the_installer_is_recognized() {
        let (home, settings) = (Path::new("/home/me"), Path::new("/home/me/.config/cimate"));
        for line in [
            ". \"$HOME/.config/cimate/env.sh\"",
            "source \"$HOME/.config/cimate/env.sh\"",
            ". \"/home/me/.config/cimate/env.sh\"",
        ] {
            assert!(loads_own_path(line, settings, home), "{line}");
        }
        for line in [
            "",
            "# . \"$HOME/.config/cimate/env.sh\"",
            ". \"$HOME/.local/bin/env\"",
            ". \"$HOME/.config/cimate/env.sh\" && echo mine",
            "vim $HOME/.config/cimate/env.sh",
        ] {
            assert!(!loads_own_path(line, settings, home), "{line}");
        }
    }

    #[test]
    fn a_program_built_by_cargo_is_told_apart() {
        let root = tempfile::tempdir().unwrap();
        let program = root.path().join("bin/cimate");
        assert!(!is_from_cargo(&program));
        for (list, expected) in [
            ("[v1]\n\"ripgrep 14.1.1 (registry)\" = [\"rg\"]\n", false),
            ("[v1]\n\"cimate 0.2.3 (path)\" = [\"cimate\"]\n", true),
        ] {
            fs::write(root.path().join(".crates.toml"), list).unwrap();
            assert_eq!(is_from_cargo(&program), expected);
        }
    }
}
