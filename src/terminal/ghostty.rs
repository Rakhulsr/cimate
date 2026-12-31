pub mod motion;
pub mod openings;
mod process;
pub mod service;

use std::{
    collections::HashSet,
    env,
    fmt::Write,
    fs,
    io::{self, ErrorKind},
    os::fd::OwnedFd,
    path::{Path, PathBuf},
};

use crate::{
    Error, Result,
    config::base_directory,
    file::digest,
    terminal::{add_line, traces_of_line, write_if_changed},
    trace::Trace,
    wallpaper::data_directory,
};

const MAIN_FILES: [&str; 2] = ["config.ghostty", "config"];
const OWN_FILE: &str = "ghostty.conf";
const PICTURE: &str = "ghostty-";

pub fn config_directory() -> Result<PathBuf> {
    Ok(base_directory("XDG_CONFIG_HOME", ".config")?.join("ghostty"))
}

pub fn check_installed() -> Result<()> {
    let is_in_path = env::var_os("PATH")
        .is_some_and(|path| env::split_paths(&path).any(|bin| bin.join("ghostty").is_file()));
    if is_in_path || config_directory()?.is_dir() {
        Ok(())
    } else {
        Err(Error::NoGhostty)
    }
}

pub fn init(directory: &Path, wallpaper: Option<&Path>) -> Result<()> {
    let own = own_file()?;
    if let Some(data) = own.parent() {
        fs::create_dir_all(data).map_err(|source| Error::access(data, source))?;
    }
    fs::create_dir_all(directory).map_err(|source| Error::access(directory, source))?;
    let line = format!("config-file = ?{}", own.display());
    let is_included = add_line(&main_file(directory), &line, |line| includes(line, &own))?;
    let is_new = !own.exists() && write_if_changed(&own, settings(None).as_bytes())?;
    let is_redrawn = wallpaper.map_or(Ok(false), draw)?;
    if is_included || is_new || is_redrawn {
        reload()?;
    }
    Ok(())
}

pub fn traces() -> Result<Vec<Trace>> {
    let (directory, own) = (config_directory()?, own_file()?);
    let mut traces = Vec::new();
    for name in MAIN_FILES {
        let file = directory.join(name);
        traces.extend(traces_of_line(&file, |line| includes(line, &own))?);
    }
    traces.extend(service::traces()?);
    Ok(traces)
}

pub fn is_set_up() -> Result<bool> {
    Ok(own_file()?.exists())
}

pub fn show(wallpaper: &Path) -> Result<()> {
    if !is_set_up()? {
        return Ok(());
    }
    let has_moved = motion::end()?;
    if draw(wallpaper)? || has_moved {
        reload()?;
    }
    Ok(())
}

pub fn clear() -> Result<()> {
    if !is_set_up()? {
        return Ok(());
    }
    let has_moved = motion::end()?;
    if write_if_changed(&own_file()?, settings(None).as_bytes())? || has_moved {
        reload()?;
    }
    Ok(())
}

pub fn end_motion() -> Result<()> {
    if is_set_up()? && motion::end()? {
        reload()?;
    }
    Ok(())
}

pub fn running() -> Result<Option<OwnedFd>> {
    if !is_set_up()? {
        return Ok(None);
    }
    process::first(&config_directory()?).map_err(Error::Ghostty)
}

pub fn processes() -> Result<HashSet<PathBuf>> {
    let open = process::all(&config_directory()?).map_err(Error::Ghostty)?;
    Ok(open.into_iter().map(|ghostty| ghostty.directory).collect())
}

fn own_file() -> Result<PathBuf> {
    Ok(data_directory()?.join(OWN_FILE))
}

fn main_file(directory: &Path) -> PathBuf {
    let [new, old] = MAIN_FILES.map(|name| directory.join(name));
    if new.exists() { new } else { old }
}

fn includes(line: &str, own: &Path) -> bool {
    line.split_once('=').is_some_and(|(key, value)| {
        let value = value.trim();
        let value = value.strip_prefix('?').unwrap_or(value).trim_matches('"');
        key.trim() == "config-file" && Path::new(value) == own
    })
}

fn draw(wallpaper: &Path) -> Result<bool> {
    if !wallpaper.exists() {
        return Ok(false);
    }
    let png = fs::read(wallpaper).map_err(|source| Error::access(wallpaper, source))?;
    let name = format!("{PICTURE}{:016x}.png", digest(&png));
    let directory = data_directory()?;
    let picture = directory.join(&name);
    write_if_changed(&picture, &png)?;
    let own = own_file()?;
    let previous = fs::read_to_string(&own).map_err(|source| Error::access(&own, source))?;
    let is_changed = write_if_changed(&own, settings(Some(&picture)).as_bytes())?;
    forget_pictures(&directory, |other| {
        other == name || previous.contains(other)
    })
    .map_err(|source| Error::access(&directory, source))?;
    Ok(is_changed)
}

fn reload() -> Result<()> {
    process::reload_all(&config_directory()?).map_err(Error::Ghostty)
}

fn forget_pictures(directory: &Path, is_needed: impl Fn(&str) -> bool) -> io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let name = entry.file_name();
        let is_forgotten = name.to_str().is_some_and(|name| {
            name.starts_with(PICTURE) && name.ends_with(".png") && !is_needed(name)
        });
        if is_forgotten {
            match fs::remove_file(entry.path()) {
                Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
    }
    Ok(())
}

fn settings(picture: Option<&Path>) -> String {
    let mut text = "# Written by cimate, which replaces this file.\n\
         # The settings of the wallpaper are in config.toml of cimate, not here.\n"
        .to_owned();
    if let Some(picture) = picture {
        let _ = write!(
            text,
            "background-image = ?{}\n\
             background-image-fit = cover\n\
             background-image-position = center\n\
             background-image-repeat = false\n\
             background-image-opacity = 1\n",
            picture.display()
        );
        text.extend(motion::include());
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_own_line_is_recognized_however_it_is_written() {
        let own = Path::new("/data/cimate/ghostty.conf");
        for line in [
            "config-file = ?/data/cimate/ghostty.conf",
            "  config-file=/data/cimate/ghostty.conf  ",
            "config-file = ?\"/data/cimate/ghostty.conf\"",
        ] {
            assert!(includes(line, own), "{line}");
        }
        for line in [
            "# config-file = ?/data/cimate/ghostty.conf",
            "config-file = ?/data/cimate/ghostty.conf.bak",
            "background-image = /data/cimate/ghostty.conf",
        ] {
            assert!(!includes(line, own), "{line}");
        }
    }
}
