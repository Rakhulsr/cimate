use std::{
    fmt::{self, Display},
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use crate::{Error, Result, file};

const OWN_FILES: [&str; 14] = [
    "config.toml",
    "config",
    "config.bak",
    "env.sh",
    "env.fish",
    "cimate-receipt.json",
    "wallpaper.png",
    "empty.png",
    "ghostty.conf",
    "state",
    "command.lock",
    "player.log",
    "player.pid",
    "film",
];

#[derive(Debug, PartialEq, Eq)]
pub enum Trace {
    Line { file: PathBuf, text: String },
    File(PathBuf),
    Folder { path: PathBuf, has_others: bool },
}

impl Display for Trace {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Line { file, text } => {
                write!(formatter, "the line `{text}` in {}", file.display())
            }
            Self::File(path) => write!(formatter, "{}", path.display()),
            Self::Folder { path, has_others } => {
                write!(formatter, "{}", path.display())?;
                if *has_others {
                    write!(formatter, " (only files of cimate, your other files stay)")?;
                }
                Ok(())
            }
        }
    }
}

impl Trace {
    pub(crate) fn lines(file: &Path, is_own: impl Fn(&str) -> bool) -> Result<Vec<Self>> {
        let mut found: Vec<Self> = Vec::new();
        for text in String::from_utf8_lossy(&read(file)?).lines() {
            let trace = Self::Line {
                file: file.to_owned(),
                text: text.to_owned(),
            };
            if is_own(text) && !found.contains(&trace) {
                found.push(trace);
            }
        }
        Ok(found)
    }

    pub(crate) fn file(path: PathBuf) -> Option<Self> {
        fs::symlink_metadata(&path)
            .is_ok_and(|metadata| !metadata.is_dir())
            .then_some(Self::File(path))
    }

    pub(crate) fn folder(path: PathBuf) -> Result<Option<Self>> {
        if path.is_symlink() {
            return Ok(Some(Self::File(path)));
        }
        if !path.is_dir() {
            return Ok(None);
        }
        let (own, has_others) = contents(&path)?;
        let is_foreign = own.is_empty() && has_others;
        Ok((!is_foreign).then_some(Self::Folder { path, has_others }))
    }

    pub(crate) fn remove(&self) -> Result<()> {
        match self {
            Self::Line { file, text } => remove_line(file, text),
            Self::File(path) => remove_file(path),
            Self::Folder { path, .. } => {
                let (own, has_others) = contents(path)?;
                own.iter().try_for_each(|file| remove_file(file))?;
                if has_others {
                    return Ok(());
                }
                fs::remove_dir(path).map_err(|source| Error::access(path, source))
            }
        }
    }
}

fn read(path: &Path) -> Result<Vec<u8>> {
    match fs::read(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        content => content.map_err(|source| Error::access(path, source)),
    }
}

fn remove_line(path: &Path, text: &str) -> Result<()> {
    let content = read(path)?;
    let kept: Vec<&[u8]> = content
        .split_inclusive(|&byte| byte == b'\n')
        .filter(|line| String::from_utf8_lossy(line).lines().next() != Some(text))
        .collect();
    let kept = kept.concat();
    if kept.len() == content.len() {
        return Ok(());
    }
    file::write(path, kept).map_err(|source| Error::access(path, source))
}

fn remove_file(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(Error::access(path, error)),
        _ => Ok(()),
    }
}

fn contents(folder: &Path) -> Result<(Vec<PathBuf>, bool)> {
    let error = |source| Error::access(folder, source);
    let (mut own, mut has_others) = (Vec::new(), false);
    for entry in fs::read_dir(folder).map_err(error)? {
        let entry = entry.map_err(error)?;
        let is_folder = entry.file_type().map_err(error)?.is_dir();
        if !is_folder && entry.file_name().to_str().is_some_and(is_own) {
            own.push(entry.path());
        } else {
            has_others = true;
        }
    }
    Ok((own, has_others))
}

fn is_own(name: &str) -> bool {
    OWN_FILES.contains(&name)
        || name.ends_with(".part")
        || (name.starts_with("ghostty-") && name.ends_with(".png"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_own_lines_leave_a_file_and_every_other_byte_stays() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("kitty.conf");
        for (before, after) in [
            (&b"a\nown\nb\n"[..], &b"a\nb\n"[..]),
            (b"own", b""),
            (b"a\r\nown\r\n\r\nb", b"a\r\n\r\nb"),
            (b"\xff\nown\n# own\nown\n", b"\xff\n# own\n"),
        ] {
            fs::write(&path, before).unwrap();
            let traces = Trace::lines(&path, |line| line == "own").unwrap();
            assert_eq!(traces.len(), 1);
            traces[0].remove().unwrap();
            assert_eq!(fs::read(&path).unwrap(), after);
        }
        assert_eq!(Trace::lines(&path, |line| line == "own").unwrap(), []);
    }

    #[test]
    fn a_file_that_does_not_exist_is_no_trace_and_is_not_created() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("missing");
        assert_eq!(Trace::lines(&path, |_| true).unwrap(), []);
        assert_eq!(Trace::file(path.clone()), None);
        assert_eq!(Trace::folder(path.clone()).unwrap(), None);
        assert!(!path.exists());
    }
}
