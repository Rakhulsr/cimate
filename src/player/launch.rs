use std::{
    env,
    ffi::OsString,
    fs::{self, File},
    io::Read,
    path::Path,
    process::{Child, Command, Stdio},
};

use crate::{Error, Result, config::Config, file::digest, wallpaper::data_directory};

pub(super) const BACKGROUND_PROCESS: &str = "CIMATE_PLAYER";
pub(super) const MOVING: &str = "moving";
const STILL: &str = "still";
pub(super) const DRAWN_WITH: &str = "CIMATE_DRAWN_WITH";

pub fn is_background_process() -> bool {
    env::var_os(BACKGROUND_PROCESS).is_some()
}

pub fn launch(
    image_path: &Path,
    drawn_with: Option<&Config>,
    moves: bool,
    kitty: Option<&Path>,
) -> Result<Child> {
    let address = kitty.map(|kitty| {
        let mut address = OsString::from("unix:");
        address.push(kitty);
        address
    });
    let log_path = data_directory()?.join("player.log");
    let log_error = |source| Error::access(&log_path, source);
    let log = File::create(&log_path).map_err(log_error)?;
    let mut player = env::current_exe()
        .and_then(|program| {
            Command::new(program)
                .arg("convert")
                .arg(image_path)
                .env(BACKGROUND_PROCESS, if moves { MOVING } else { STILL })
                .env(
                    DRAWN_WITH,
                    drawn_with.map_or_else(String::new, |config| digest(config).to_string()),
                )
                .env("KITTY_LISTEN_ON", address.unwrap_or_default())
                .current_dir("/")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(log)
                .spawn()
        })
        .map_err(Error::Launch)?;
    let mut announcement = Vec::new();
    if let Some(output) = player.stdout.take() {
        output
            .take(1)
            .read_to_end(&mut announcement)
            .map_err(Error::Launch)?;
    }
    if announcement.is_empty() {
        player.wait().map_err(Error::Launch)?;
        let reason = fs::read_to_string(&log_path).map_err(log_error)?;
        return Err(Error::Player {
            reason: reason.trim().to_owned(),
        });
    }
    Ok(player)
}
