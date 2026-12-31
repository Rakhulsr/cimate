use std::{
    fs::{self, File, Metadata, OpenOptions},
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, ErrorKind, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt, fchown},
    path::{Path, PathBuf},
    process,
};

use rustix::io::Errno;

const LONGEST_LINK_CHAIN: usize = 40;

pub fn digest(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

pub fn write(path: &Path, content: impl AsRef<[u8]>) -> io::Result<()> {
    replace(path, |file| {
        file.write_all(content.as_ref())?;
        file.sync_all()
    })
}

pub fn replace<E: From<io::Error>>(
    path: &Path,
    write: impl FnOnce(&mut File) -> Result<(), E>,
) -> Result<(), E> {
    let destination = destination(path)?;
    // Renaming would replace a read-only file, opening it for writing refuses it.
    let existing = match OpenOptions::new().write(true).open(&destination) {
        Ok(file) => Some(file.metadata()?),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    let partial = destination.with_extension(format!("{}.part", process::id()));
    match fs::remove_file(&partial) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    let replaced = create(&partial, existing.as_ref(), write)
        .and_then(|()| Ok(fs::rename(&partial, &destination)?));
    if replaced.is_err() {
        let _ = fs::remove_file(&partial);
    }
    replaced
}

fn destination(path: &Path) -> io::Result<PathBuf> {
    let mut path = path.to_owned();
    for _ in 0..=LONGEST_LINK_CHAIN {
        match fs::read_link(&path) {
            Ok(target) => {
                path = match path.parent() {
                    Some(parent) => parent.join(target),
                    None => target,
                };
            }
            Err(error) if matches!(error.kind(), ErrorKind::InvalidInput | ErrorKind::NotFound) => {
                return Ok(path);
            }
            Err(error) => return Err(error),
        }
    }
    Err(Errno::LOOP.into())
}

fn create<E: From<io::Error>>(
    partial: &Path,
    existing: Option<&Metadata>,
    write: impl FnOnce(&mut File) -> Result<(), E>,
) -> Result<(), E> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    if let Some(existing) = existing {
        // The group may still differ here, so others get access only after `take_over`.
        options.mode(existing.mode() & 0o700);
    }
    let mut file = options.open(partial)?;
    if let Some(existing) = existing {
        take_over(&file, existing)?;
    }
    write(&mut file)
}

fn take_over(file: &File, existing: &Metadata) -> io::Result<()> {
    let created = file.metadata()?;
    let owner = (created.uid() != existing.uid()).then_some(existing.uid());
    let group = (created.gid() != existing.gid()).then_some(existing.gid());
    if owner.is_some() || group.is_some() {
        fchown(file, owner, group)?;
    }
    // Changing the owner may clear mode bits, so the permissions come last.
    file.set_permissions(existing.permissions())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;

    fn names(directory: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(directory)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_new_and_an_existing_file_get_the_content_and_nothing_else_stays() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("kitty.conf.cimate-bak");
        for content in ["first", "second"] {
            write(&path, content).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), content);
        }
        assert_eq!(names(root.path()), ["kitty.conf.cimate-bak"]);
    }

    #[test]
    fn a_failed_write_keeps_the_old_content() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("state");
        fs::write(&path, "old").unwrap();
        let result = replace(&path, |file| -> io::Result<()> {
            file.write_all(b"half")?;
            Err(io::Error::other("full"))
        });
        assert!(result.is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "old");
        assert_eq!(names(root.path()), ["state"]);
    }

    #[test]
    fn links_stay_and_the_file_they_lead_to_changes() {
        let root = tempfile::tempdir().unwrap();
        let [links, files] = ["links", "files"].map(|name| root.path().join(name));
        fs::create_dir(&links).unwrap();
        fs::create_dir(&files).unwrap();
        symlink("second", links.join("first")).unwrap();
        symlink("../files/target", links.join("second")).unwrap();
        for content in ["created", "replaced"] {
            write(&links.join("first"), content).unwrap();
            assert_eq!(fs::read_to_string(files.join("target")).unwrap(), content);
            for link in ["first", "second"] {
                assert!(fs::symlink_metadata(links.join(link)).unwrap().is_symlink());
            }
        }
        assert_eq!(names(&files), ["target"]);
        assert_eq!(names(&links), ["first", "second"]);
    }

    #[test]
    fn links_that_lead_in_a_circle_are_an_error() {
        let root = tempfile::tempdir().unwrap();
        let [one, other] = ["one", "other"].map(|name| root.path().join(name));
        symlink(&other, &one).unwrap();
        symlink(&one, &other).unwrap();
        assert!(write(&one, "text").is_err());
        assert_eq!(names(root.path()), ["one", "other"]);
    }

    #[test]
    fn permissions_stay_as_they_were() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("config.toml");
        for mode in [0o600, 0o640, 0o664] {
            fs::write(&path, "old").unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
            write(&path, "new").unwrap();
            assert_eq!(fs::metadata(&path).unwrap().mode() & 0o7777, mode);
            fs::remove_file(&path).unwrap();
        }
    }
}
