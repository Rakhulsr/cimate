pub mod kitties;
mod socket;

use std::{
    env,
    ffi::OsStr,
    fs,
    io::{self, ErrorKind},
    os::unix::{ffi::OsStrExt, fs::PermissionsExt},
    path::{Path, PathBuf},
    process::Command,
};

use image::DynamicImage;

use crate::{
    Error, Result,
    config::base_directory,
    file,
    wallpaper::{self, Encoding},
};
use kitties::Kitties;

const OWN_FILE: &str = "cimate.conf";
const RESUME: &str = "cimate.sh";
const BASE_DIRECTORIES: [&str; 3] = ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"];

pub fn config_directory() -> Result<PathBuf> {
    match env::var_os("KITTY_CONFIG_DIRECTORY") {
        Some(directory) => Ok(directory.into()),
        None => Ok(base_directory("XDG_CONFIG_HOME", ".config")?.join("kitty")),
    }
}

pub fn init(directory: &Path, wallpaper: &Path, program: &Path) -> Result<()> {
    fs::create_dir_all(directory).map_err(|source| Error::access(directory, source))?;

    // Kitty reloads when its settings change, so the program they name has to be ready first.
    let resume = directory.join(RESUME);
    write_if_changed(&resume, &resume_script(program))?;
    make_executable(&resume).map_err(|source| Error::access(&resume, source))?;
    write_if_changed(&directory.join(OWN_FILE), settings(wallpaper).as_bytes())?;
    include_own_file(directory)
}

fn write_if_changed(path: &Path, content: &[u8]) -> Result<()> {
    if fs::read(path).ok().as_deref() == Some(content) {
        return Ok(());
    }
    file::write(path, content).map_err(|source| Error::access(path, source))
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
    // Kitty does not redraw a window when its image is removed, only when it gets another one.
    let nothing = wallpaper::encode(&DynamicImage::new_rgba8(1, 1), Encoding::Small)?;
    let mut kitties = Kitties::all()?;
    if !kitties.is_empty() {
        // The last frame of a player that was just ended can still be on its way to Kitty. The answer
        // to the first image gives it time to arrive, the second replaces it.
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

fn is_inside_kitty_without_socket() -> bool {
    env::var_os("KITTY_WINDOW_ID").is_some() && Kitties::own_address().is_err()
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

fn include_own_file(directory: &Path) -> Result<()> {
    let main = directory.join("kitty.conf");
    let existing = match fs::read(&main) {
        Ok(content) => Some(content),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(source) => return Err(Error::access(&main, source)),
    };
    let mut content = existing.clone().unwrap_or_default();
    let included = String::from_utf8_lossy(&content)
        .lines()
        .any(|line| line.split_whitespace().eq(["include", OWN_FILE]));
    if included {
        return Ok(());
    }
    if let Some(original) = existing {
        let backup = directory.join("kitty.conf.cimate-bak");
        if !backup.exists() {
            file::write(&backup, original).map_err(|source| Error::access(&backup, source))?;
        }
    }
    if content.last().is_some_and(|&byte| byte != b'\n') {
        content.push(b'\n');
    }
    content.extend_from_slice(format!("include {OWN_FILE}\n").as_bytes());
    file::write(&main, content).map_err(|source| Error::access(&main, source))
}

fn settings(wallpaper: &Path) -> String {
    format!(
        "# Written by `cimate init`; running it again rewrites this file.\n\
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
    // Kitty started from a menu does not know the variables set in the startup file of a shell.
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
