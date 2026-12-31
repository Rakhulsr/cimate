pub mod ghostty;
pub mod kitty;

use std::{
    env, fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use crate::{Error, Result, file, trace::Trace};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terminal {
    Kitty,
    Ghostty,
}

impl Terminal {
    pub fn current() -> Result<Option<Self>> {
        let variable = |name| env::var(name).unwrap_or_default();
        Self::named(
            &variable("TERM"),
            &variable("TERM_PROGRAM"),
            env::var_os("KITTY_WINDOW_ID").is_some(),
            env::var_os("GHOSTTY_RESOURCES_DIR").is_some(),
        )
    }

    fn named(
        term: &str,
        program: &str,
        has_kitty_window: bool,
        has_ghostty_resources: bool,
    ) -> Result<Option<Self>> {
        if term.contains("ghostty") {
            return Ok(Some(Self::Ghostty));
        }
        if term.contains("kitty") {
            return Ok(Some(Self::Kitty));
        }
        let is_ghostty = program == "ghostty" || (program == "tmux" && has_ghostty_resources);
        match (has_kitty_window, is_ghostty) {
            (true, true) => Err(Error::UnclearTerminal),
            (true, false) => Ok(Some(Self::Kitty)),
            (false, true) => Ok(Some(Self::Ghostty)),
            (false, false) => Ok(None),
        }
    }
}

fn write_if_changed(path: &Path, content: &[u8]) -> Result<bool> {
    if fs::read(path).ok().as_deref() == Some(content) {
        return Ok(false);
    }
    file::write(path, content).map_err(|source| Error::access(path, source))?;
    Ok(true)
}

fn add_line(path: &Path, line: &str, is_same: impl Fn(&str) -> bool) -> Result<bool> {
    let existing = match fs::read(path) {
        Ok(content) => Some(content),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(source) => return Err(Error::access(path, source)),
    };
    let mut content = existing.clone().unwrap_or_default();
    if String::from_utf8_lossy(&content).lines().any(is_same) {
        return Ok(false);
    }
    if let Some(original) = existing {
        let backup = backup(path);
        if !backup.exists() {
            file::write(&backup, original).map_err(|source| Error::access(&backup, source))?;
        }
    }
    if content.last().is_some_and(|&byte| byte != b'\n') {
        content.push(b'\n');
    }
    content.extend_from_slice(format!("{line}\n").as_bytes());
    file::write(path, content).map_err(|source| Error::access(path, source))?;
    Ok(true)
}

fn backup(path: &Path) -> PathBuf {
    let mut backup = path.as_os_str().to_owned();
    backup.push(".cimate-bak");
    backup.into()
}

fn traces_of_line(path: &Path, is_same: impl Fn(&str) -> bool) -> Result<Vec<Trace>> {
    let mut traces = Trace::lines(path, is_same)?;
    traces.extend(Trace::file(backup(path)));
    Ok(traces)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_terminal_opened_from_another_one_is_told_apart() {
        for (term, program, has_kitty_window, has_ghostty_resources, expected) in [
            ("xterm-kitty", "", true, false, Some(Terminal::Kitty)),
            ("xterm-kitty", "ghostty", true, true, Some(Terminal::Kitty)),
            (
                "xterm-ghostty",
                "ghostty",
                false,
                true,
                Some(Terminal::Ghostty),
            ),
            (
                "xterm-ghostty",
                "ghostty",
                true,
                true,
                Some(Terminal::Ghostty),
            ),
            (
                "xterm-256color",
                "ghostty",
                false,
                true,
                Some(Terminal::Ghostty),
            ),
            ("xterm-256color", "", true, false, Some(Terminal::Kitty)),
            (
                "tmux-256color",
                "tmux",
                false,
                true,
                Some(Terminal::Ghostty),
            ),
            ("tmux-256color", "tmux", true, false, Some(Terminal::Kitty)),
            ("tmux-256color", "tmux", false, false, None),
            ("foot", "foot", false, true, None),
            ("foot", "", false, false, None),
        ] {
            assert_eq!(
                Terminal::named(term, program, has_kitty_window, has_ghostty_resources).unwrap(),
                expected,
                "{term} {program} {has_kitty_window} {has_ghostty_resources}"
            );
        }
    }

    #[test]
    fn signs_of_two_terminals_are_not_guessed_from() {
        for (term, program) in [("xterm-256color", "ghostty"), ("tmux-256color", "tmux")] {
            let terminal = Terminal::named(term, program, true, true);
            assert!(matches!(terminal, Err(Error::UnclearTerminal)), "{term}");
        }
    }
}
