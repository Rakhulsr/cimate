use std::{
    ffi::OsStr,
    fs, io,
    os::{
        fd::{AsFd, BorrowedFd, OwnedFd},
        unix::{ffi::OsStrExt, fs::MetadataExt},
    },
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use rustix::{
    io::Errno,
    process::{Pid, PidfdFlags, Signal, getuid, pidfd_open, pidfd_send_signal},
};

const STARTING_TIME: Duration = Duration::from_secs(1);
const STARTING_INTERVAL: Duration = Duration::from_millis(10);

pub struct Ghostty {
    directory: PathBuf,
    handle: OwnedFd,
}

pub fn first(config: &Path) -> io::Result<Option<OwnedFd>> {
    let found = all(config)?.into_iter().next();
    Ok(found.map(|ghostty| ghostty.handle))
}

pub fn reload_all(config: &Path) -> io::Result<()> {
    let mut waiting = all(config)?;
    let start = Instant::now();
    loop {
        let mut starting = Vec::new();
        for ghostty in waiting {
            // SIGUSR2 ends a process that does not catch it, as Ghostty does while it starts.
            if ghostty.catches_reload() {
                ghostty.reload()?;
            } else {
                starting.push(ghostty);
            }
        }
        if starting.is_empty() || start.elapsed() > STARTING_TIME {
            return Ok(());
        }
        waiting = starting;
        thread::sleep(STARTING_INTERVAL);
    }
}

pub fn all(config: &Path) -> io::Result<Vec<Ghostty>> {
    let config = resolved(config);
    let found = fs::read_dir("/proc")?.flatten().filter_map(|entry| {
        let process = entry.file_name().to_str()?.parse().ok()?;
        Ghostty::open(process, entry.path(), &config)
    });
    Ok(found.collect())
}

impl Ghostty {
    fn open(process: i32, directory: PathBuf, config: &Path) -> Option<Self> {
        if !is_named_ghostty(&directory)
            || fs::metadata(&directory).ok()?.uid() != getuid().as_raw()
        {
            return None;
        }
        // Whatever is read after this describes the process of the handle, or the handle is dead.
        let handle = pidfd_open(Pid::from_raw(process)?, PidfdFlags::empty()).ok()?;
        let ghostty = Self { directory, handle };
        let is_wanted = ghostty.shows_windows()? && ghostty.reads(config)? && ghostty.is_alive()?;
        is_wanted.then_some(ghostty)
    }

    fn shows_windows(&self) -> Option<bool> {
        let arguments = fs::read(self.directory.join("cmdline")).ok()?;
        let is_action = arguments
            .split(|&byte| byte == 0)
            .skip(1)
            .take_while(|&argument| argument != b"-e")
            .any(|argument| argument.starts_with(b"+"));
        Some(!is_action)
    }

    fn reads(&self, config: &Path) -> Option<bool> {
        let environment = fs::read(self.directory.join("environ")).ok()?;
        Some(config_directory(&environment).is_some_and(|own| resolved(&own) == config))
    }

    fn is_alive(&self) -> Option<bool> {
        let state = self.status("State:")?;
        Some(!state.starts_with(['Z', 'X']))
    }

    pub fn handle(&self) -> BorrowedFd<'_> {
        self.handle.as_fd()
    }

    pub fn catches_reload(&self) -> bool {
        if !is_named_ghostty(&self.directory) {
            return false;
        }
        let caught = self
            .status("SigCgt:")
            .and_then(|mask| u64::from_str_radix(&mask, 16).ok());
        caught.is_some_and(|mask| mask >> (Signal::USR2.as_raw() - 1) & 1 == 1)
    }

    fn status(&self, name: &str) -> Option<String> {
        let status = fs::read_to_string(self.directory.join("status")).ok()?;
        let value = status.lines().find_map(|line| line.strip_prefix(name))?;
        Some(value.trim().to_owned())
    }

    pub fn reload(&self) -> io::Result<()> {
        match pidfd_send_signal(&self.handle, Signal::USR2) {
            Ok(()) | Err(Errno::SRCH) => Ok(()),
            Err(error) => Err(error.into()),
        }
    }
}

fn is_named_ghostty(directory: &Path) -> bool {
    fs::read(directory.join("comm")).is_ok_and(|name| name == b"ghostty\n")
}

fn config_directory(environment: &[u8]) -> Option<PathBuf> {
    let absolute = |name: &[u8]| {
        environment
            .split(|&byte| byte == 0)
            .find_map(|variable| variable.strip_prefix(name)?.strip_prefix(b"="))
            .map(|value| PathBuf::from(OsStr::from_bytes(value)))
            .filter(|path| path.is_absolute())
    };
    let base = absolute(b"XDG_CONFIG_HOME")
        .or_else(|| absolute(b"HOME").map(|home| home.join(".config")))?;
    Some(base.join("ghostty"))
}

fn resolved(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_of_a_running_ghostty_are_found_as_it_finds_them() {
        for (environment, expected) in [
            (&b"HOME=/h\0XDG_CONFIG_HOME=/c\0"[..], Some("/c/ghostty")),
            (b"XDG_CONFIG_HOME=\0HOME=/h\0", Some("/h/.config/ghostty")),
            (b"HOMEPAGE=/x\0HOME=/h", Some("/h/.config/ghostty")),
            (b"PATH=/bin\0", None),
        ] {
            assert_eq!(config_directory(environment), expected.map(PathBuf::from));
        }
    }
}
