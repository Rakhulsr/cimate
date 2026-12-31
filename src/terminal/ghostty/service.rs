use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::{
    Result,
    config::{BASE_DIRECTORIES, base_directory},
    terminal::write_if_changed,
    trace::Trace,
};

const NAME: &str = "cimate.service";

pub fn install(program: &Path) -> Result<bool> {
    let directory = directory()?;
    let unit = directory.join(NAME);
    let Some(text) = text(program) else {
        return Ok(false);
    };
    if !tell_systemd(&["daemon-reload"]) {
        return Ok(fs::read(&unit).is_ok_and(|installed| installed == text.as_bytes()));
    }
    let is_installed = fs::create_dir_all(&directory).is_ok()
        && write_if_changed(&unit, text.as_bytes()).is_ok()
        && tell_systemd(&["daemon-reload"])
        && tell_systemd(&["enable", NAME])
        && tell_systemd(&["restart", NAME]);
    if !is_installed {
        remove()?;
    }
    Ok(is_installed)
}

pub fn remove() -> Result<()> {
    if let Some(trace) = traces()? {
        tell_systemd(&["disable", "--now", NAME]);
        trace.remove()?;
        tell_systemd(&["daemon-reload"]);
    }
    Ok(())
}

pub fn traces() -> Result<Option<Trace>> {
    Ok(Trace::file(directory()?.join(NAME)))
}

fn directory() -> Result<PathBuf> {
    Ok(base_directory("XDG_CONFIG_HOME", ".config")?.join("systemd/user"))
}

fn tell_systemd(arguments: &[&str]) -> bool {
    Command::new("systemctl")
        .arg("--user")
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn text(program: &Path) -> Option<String> {
    let mut environment = String::new();
    for name in BASE_DIRECTORIES {
        if let Some(value) = env::var_os(name).filter(|value| Path::new(value).is_absolute()) {
            let variable = quoted(&format!("{name}={}", value.to_str()?));
            environment.push_str(&format!("Environment={variable}\n"));
        }
    }
    Some(format!(
        "# Written by `cimate init ghostty`; running it again rewrites this file.\n\
         \n\
         [Unit]\n\
         Description=Show the wallpaper of cimate when Ghostty is opened\n\
         \n\
         [Service]\n\
         {environment}\
         ExecStart={} wait\n\
         KillMode=process\n\
         Restart=on-failure\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n",
        quoted(program.to_str()?)
    ))
}

fn quoted(text: &str) -> String {
    let text = text
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('%', "%%")
        .replace('\n', "\\n");
    format!("\"{text}\"")
}
