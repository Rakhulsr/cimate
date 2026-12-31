use std::{
    env,
    ffi::{OsStr, OsString},
    fs,
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::{FileTypeExt, MetadataExt},
    },
    path::{Path, PathBuf},
};

use rustix::process::getuid;

const ANY_KITTY: &str = "cimate-0";

pub(super) fn is_own_socket(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| {
        metadata.file_type().is_socket() && metadata.uid() == getuid().as_raw()
    })
}

pub(super) fn without_process_id(name: &OsStr) -> &[u8] {
    let name = name.as_bytes();
    let digits = name
        .iter()
        .rev()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    let (stem, _) = name.split_at(name.len() - digits);
    if digits > 0 && stem.ends_with(b"-") {
        stem
    } else {
        name
    }
}

pub(super) fn any_address() -> PathBuf {
    env::temp_dir().join(ANY_KITTY)
}

pub(super) fn parse_address(text: OsString) -> Option<PathBuf> {
    let path = text.as_bytes().strip_prefix(b"unix:")?;
    let path = PathBuf::from(OsString::from_vec(path.to_vec()));
    (path.is_absolute() && path.file_name().is_some()).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_socket_files_are_understood() {
        let parse = |text: &str| parse_address(text.into());
        assert_eq!(
            parse("unix:/tmp/cimate-1"),
            Some(PathBuf::from("/tmp/cimate-1"))
        );
        for text in [
            "",
            "tcp:localhost:1",
            "/tmp/cimate",
            "unix:@cimate-1",
            "unix:/",
        ] {
            assert!(parse(text).is_none(), "{text:?}");
        }
    }

    #[test]
    fn every_kitty_with_the_same_setting_is_recognized() {
        let stem = |name: &'static str| without_process_id(OsStr::new(name));
        assert_eq!(stem("cimate-1"), stem("cimate-250476"));
        for other in ["cimate", "cimate-x", "cimate-1.lock", "mate-1", "1"] {
            assert_ne!(stem("cimate-1"), stem(other), "{other}");
        }
        assert_eq!(stem("mykitty"), b"mykitty");
        assert_eq!(stem("kitty2"), b"kitty2");
    }
}
