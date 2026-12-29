pub mod kitties;
mod socket;

use std::{
    env, fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    process::Command,
};

use crate::{Error, Result, config::base_directory};
use kitties::Kitties;

const OWN_FILE: &str = "cimate.conf";

pub fn config_directory() -> Result<PathBuf> {
    match env::var_os("KITTY_CONFIG_DIRECTORY") {
        Some(directory) => Ok(directory.into()),
        None => Ok(base_directory("XDG_CONFIG_HOME", ".config")?.join("kitty")),
    }
}

pub fn init(directory: &Path, wallpaper: &Path) -> Result<()> {
    fs::create_dir_all(directory).map_err(|source| Error::access(directory, source))?;

    let own = directory.join(OWN_FILE);
    let settings = settings(wallpaper);
    if fs::read(&own).ok().as_deref() != Some(settings.as_bytes()) {
        fs::write(&own, settings).map_err(|source| Error::access(&own, source))?;
    }
    include_own_file(directory)
}

pub fn share_background(image: &Path) -> Result<()> {
    let mut others = Kitties::others()?;
    let mut shown = None;
    while !others.is_empty() {
        let png = fs::read(image).map_err(|source| Error::access(image, source))?;
        if shown.as_ref() == Some(&png) {
            break;
        }
        others.show_and_keep(&png)?;
        shown = Some(png);
    }
    Ok(())
}

pub fn set_background(image: &Path) -> Result<()> {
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
    if status.success() {
        Ok(())
    } else {
        Err(Error::KittyRefused {
            image: image.to_owned(),
        })
    }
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
            fs::write(&backup, original).map_err(|source| Error::access(&backup, source))?;
        }
    }
    if content.last().is_some_and(|&byte| byte != b'\n') {
        content.push(b'\n');
    }
    content.extend_from_slice(format!("include {OWN_FILE}\n").as_bytes());
    fs::write(&main, content).map_err(|source| Error::access(&main, source))
}

fn settings(wallpaper: &Path) -> String {
    format!(
        "# Written by `cimate init`; running it again rewrites this file.\n\
         \n\
         # Programs inside Kitty may change the background image, and nothing else.\n\
         allow_remote_control password\n\
         remote_control_password \"\" set-background-image\n\
         \n\
         # A moving wallpaper reaches Kitty here, with the same permission.\n\
         listen_on unix:cimate\n\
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
