pub mod kitties;
mod socket;

use std::{
    env,
    ffi::OsStr,
    fs, io,
    os::unix::{ffi::OsStrExt, fs::PermissionsExt},
    path::{Path, PathBuf},
    process::Command,
};

use image::DynamicImage;

use crate::{
    Error, Result,
    config::base_directory,
    terminal::{Terminal, add_line, traces_of_line, write_if_changed},
    trace::Trace,
    wallpaper::{self, Encoding},
};
use kitties::Kitties;

const MAIN_FILE: &str = "kitty.conf";
const OWN_FILE: &str = "cimate.conf";
const RESUME: &str = "cimate.sh";
const BASE_DIRECTORIES: [&str; 3] = ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"];

pub fn config_directory() -> Result<PathBuf> {
    match env::var_os("KITTY_CONFIG_DIRECTORY") {
        Some(directory) => Ok(directory.into()),
        None => Ok(base_directory("XDG_CONFIG_HOME", ".config")?.join("kitty")),
    }
}

pub fn is_set_up() -> Result<bool> {
    Ok(config_directory()?.join(OWN_FILE).exists())
}

pub fn init(directory: &Path, wallpaper: &Path, program: &Path) -> Result<()> {
    fs::create_dir_all(directory).map_err(|source| Error::access(directory, source))?;

    let resume = directory.join(RESUME);
    write_if_changed(&resume, &resume_script(program))?;
    make_executable(&resume).map_err(|source| Error::access(&resume, source))?;
    write_if_changed(&directory.join(OWN_FILE), settings(wallpaper).as_bytes())?;
    add_line(
        &directory.join(MAIN_FILE),
        &format!("include {OWN_FILE}"),
        includes_own_file,
    )
    .map(drop)
}

pub fn traces() -> Result<Vec<Trace>> {
    let directory = config_directory()?;
    let mut traces = traces_of_line(&directory.join(MAIN_FILE), includes_own_file)?;
    traces.extend(
        [OWN_FILE, RESUME]
            .map(|name| directory.join(name))
            .into_iter()
            .filter_map(Trace::file),
    );
    Ok(traces)
}

fn includes_own_file(line: &str) -> bool {
    line.split_whitespace().eq(["include", OWN_FILE])
}

fn make_executable(path: &Path) -> io::Result<()> {
    let mut permissions = fs::metadata(path)?.permissions();
    if permissions.mode() & 0o100 == 0 {
        permissions.set_mode(permissions.mode() | 0o700);
        fs::set_permissions(path, permissions)?;
    }
    Ok(())
}

pub fn share_background(image: &Path) -> Result<()> {
    let mut others = Kitties::others()?;
    if others.is_empty() {
        return Ok(());
    }
    let png = fs::read(image).map_err(|source| Error::access(image, source))?;
    others.show_and_keep(&png)
}

pub fn restore_background(image: &Path) -> Result<Option<PathBuf>> {
    let mut kitties = Kitties::all()?;
    if image.exists() {
        if !kitties.is_empty() {
            let png = fs::read(image).map_err(|source| Error::access(image, source))?;
            kitties.show_and_keep(&png)?;
        }
        if is_inside_kitty_without_socket() {
            set_background(image)?;
        }
    }
    Ok(kitties.address())
}

pub fn clear_background() -> Result<usize> {
    let nothing = wallpaper::encode(&DynamicImage::new_rgba8(1, 1), Encoding::Small)?;
    let mut kitties = Kitties::all()?;
    if !kitties.is_empty() {
        for _ in 0..2 {
            kitties
                .show_and_keep(&nothing)
                .map_err(|error| match error {
                    Error::FrameRefused { .. } => Error::WallpaperKept,
                    error => error,
                })?;
        }
    }
    if is_inside_kitty_without_socket() {
        let path = wallpaper::data_directory()?.join("empty.png");
        write_if_changed(&path, &nothing)?;
        if !tell_kitten(path.as_os_str())? {
            return Err(Error::WallpaperKept);
        }
    }
    Ok(kitties.refusals())
}

pub fn is_inside_kitty_without_socket() -> bool {
    env::var_os("KITTY_WINDOW_ID").is_some()
        && !matches!(Terminal::current(), Ok(Some(Terminal::Ghostty)))
        && Kitties::own_address().is_err()
}

pub fn set_background(image: &Path) -> Result<()> {
    if tell_kitten(image.as_os_str())? {
        Ok(())
    } else {
        Err(Error::KittyRefused {
            image: image.to_owned(),
        })
    }
}

fn tell_kitten(image: &OsStr) -> Result<bool> {
    let status = Command::new("kitten")
        .args([
            "@",
            "set-background-image",
            "--all",
            "--configured",
            "--layout",
            "cscaled",
        ])
        .arg(image)
        .status()
        .map_err(Error::Kitten)?;
    Ok(status.success())
}

fn settings(wallpaper: &Path) -> String {
    format!(
        "# Written by `cimate init`; running it again rewrites this file.\n\
         # The settings of the wallpaper are in config.toml of cimate, not here.\n\
         \n\
         # Programs inside Kitty may change the background image, and nothing else.\n\
         allow_remote_control password\n\
         remote_control_password \"\" set-background-image\n\
         \n\
         # cimate reaches Kitty here, with the same permission.\n\
         listen_on unix:cimate\n\
         \n\
         # The last wallpaper comes back when Kitty is opened.\n\
         geninclude {RESUME}\n\
         \n\
         # Every new window shows the wallpaper.\n\
         background_image {}\n\
         \n\
         # The wallpaper covers the window and follows it smoothly while it is resized.\n\
         background_image_layout cscaled\n\
         background_image_linear yes\n\
         \n\
         # Kitty waits 0.1 seconds by default, leaving part of the window black meanwhile.\n\
         resize_debounce_time 0\n\
         \n\
         # Dimming is set with `cimate config brightness`.\n\
         background_tint 0.0\n",
        wallpaper.display()
    )
}

fn resume_script(program: &Path) -> Vec<u8> {
    let command: Vec<Vec<u8>> = BASE_DIRECTORIES
        .iter()
        .filter_map(|name| {
            let value = env::var_os(name).filter(|value| Path::new(value).is_absolute())?;
            Some([name.as_bytes(), b"=", &quoted(&value)].concat())
        })
        .chain([quoted(program.as_os_str())])
        .collect();
    let script: Vec<&[u8]> = include_str!("kitty/resume.sh")
        .split("COMMAND")
        .map(str::as_bytes)
        .collect();
    script.join(command.join(&b' ').as_slice())
}

fn quoted(text: &OsStr) -> Vec<u8> {
    let parts: Vec<&[u8]> = text.as_bytes().split(|&byte| byte == b'\'').collect();
    [b"'", parts.join(&b"'\\''"[..]).as_slice(), b"'"].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_path_is_one_word_for_the_shell() {
        let path = OsStr::from_bytes(b"/a 'b' \"$HOME\"/\\c\n`d`/\xff/COMMAND");
        let command = [b"printf %s ", quoted(path).as_slice()].concat();
        let output = Command::new("/bin/sh")
            .arg("-c")
            .arg(OsStr::from_bytes(&command))
            .output()
            .unwrap();
        assert_eq!(output.stdout, path.as_bytes());
    }
}
