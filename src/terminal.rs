pub mod ghostty;
pub mod kitty;

use std::{
    env, fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use crate::{Error, Result, file};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terminal {
    Kitty,
    Ghostty,
}

impl Terminal {
    pub fn current() -> Option<Self> {
        let variable = |name| env::var(name).unwrap_or_default();
        Self::named(
            &variable("TERM"),
            &variable("TERM_PROGRAM"),
            env::var_os("KITTY_WINDOW_ID").is_some(),
            env::var_os("GHOSTTY_RESOURCES_DIR").is_some(),
        )
    }

    // A terminal opened from another one inherits its variables, but always sets TERM itself.
    fn named(
        term: &str,
        program: &str,
        has_kitty_window: bool,
        has_ghostty_resources: bool,
    ) -> Option<Self> {
        if term.contains("ghostty") {
            Some(Self::Ghostty)
        } else if term.contains("kitty") || has_kitty_window {
            Some(Self::Kitty)
        } else {
            let is_ghostty = program == "ghostty" || (program == "tmux" && has_ghostty_resources);
            is_ghostty.then_some(Self::Ghostty)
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
        let mut backup = path.as_os_str().to_owned();
        backup.push(".cimate-bak");
        let backup = PathBuf::from(backup);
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
                Terminal::named(term, program, has_kitty_window, has_ghostty_resources),
                expected,
                "{term} {program} {has_kitty_window} {has_ghostty_resources}"
            );
        }
    }
}
