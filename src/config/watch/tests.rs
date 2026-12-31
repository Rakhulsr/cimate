use std::{
    fs::File,
    os::{fd::AsRawFd, unix::fs::symlink},
    thread,
};

use super::*;

fn watch(folders: &[&Path]) -> Watch {
    Watch::new(folders.iter().map(|folder| folder.join("config.toml"))).unwrap()
}

fn has_news(watch: &Watch) -> bool {
    let mut events = [PollFd::new(&watch.events, PollFlags::IN)];
    poll(&mut events, Some(&Timespec::default())).unwrap() > 0
}

fn renames_seen(watch: &Watch) -> usize {
    let mut buffer = [MaybeUninit::uninit(); 4096];
    let mut news = inotify::Reader::new(&watch.events, &mut buffer);
    let mut seen = 0;
    while let Ok(event) = news.next() {
        seen += usize::from(event.events().contains(ReadFlags::MOVED_TO));
    }
    seen
}

#[test]
fn a_save_during_another_look_at_the_folders_is_not_lost() {
    const RENAMES: usize = 8000;
    let root = tempfile::tempdir().unwrap();
    let names = [root.path().join("one"), root.path().join("two")];
    fs::write(&names[0], "").unwrap();
    let mut watch = watch(&[root.path()]);
    for _ in 0..20 {
        thread::scope(|scope| {
            let saving = scope.spawn(|| {
                for turn in 0..RENAMES {
                    fs::rename(&names[turn % 2], &names[(turn + 1) % 2]).unwrap();
                }
            });
            while !saving.is_finished() {
                watch.look().unwrap();
            }
        });
        assert_eq!(renames_seen(&watch), RENAMES);
    }
}

#[test]
fn writing_in_place_and_renaming_over_the_file_are_saves() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("config.toml");
    let mut watch = watch(&[root.path()]);
    for content in ["first", "second"] {
        fs::write(&path, content).unwrap();
    }
    assert!(watch.has_save().unwrap());
    assert!(!watch.has_save().unwrap());

    let other = root.path().join("config.toml.new");
    fs::write(&other, "third").unwrap();
    assert!(!watch.has_save().unwrap());
    fs::rename(&other, &path).unwrap();
    assert!(watch.has_save().unwrap());
}

#[test]
fn a_file_that_is_removed_or_not_yet_written_is_not_a_save() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("config.toml");
    let mut watch = watch(&[root.path()]);
    let file = File::create(&path).unwrap();
    assert!(!watch.has_save().unwrap());
    drop(file);
    assert!(watch.has_save().unwrap());
    fs::remove_file(&path).unwrap();
    fs::write(root.path().join("unrelated"), "text").unwrap();
    assert!(!watch.has_save().unwrap());
}

#[test]
fn links_are_followed_into_other_folders() {
    let root = tempfile::tempdir().unwrap();
    let [settings, files] = ["settings", "files"].map(|name| root.path().join(name));
    fs::create_dir(&settings).unwrap();
    fs::create_dir(&files).unwrap();
    fs::write(files.join("first"), "one").unwrap();
    let mut watch = watch(&[&settings]);

    symlink("../files/first", settings.join("config.toml")).unwrap();
    assert!(watch.has_save().unwrap());
    fs::write(files.join("first"), "two").unwrap();
    assert!(watch.has_save().unwrap());
    fs::write(files.join("second"), "unrelated").unwrap();
    assert!(!watch.has_save().unwrap());
}

#[test]
fn a_missing_folder_is_not_created_but_noticed_when_it_appears() {
    let root = tempfile::tempdir().unwrap();
    let missing = root.path().join("not/yet");
    let mut watch = watch(&[&missing]);
    assert!(!root.path().join("not").exists());
    fs::create_dir(root.path().join("not")).unwrap();
    assert!(has_news(&watch));
    assert!(!watch.has_save().unwrap());
    fs::create_dir(&missing).unwrap();
    assert!(has_news(&watch));
    assert!(!watch.has_save().unwrap());
    for content in ["first", "second"] {
        fs::write(missing.join("config.toml"), content).unwrap();
        assert!(has_news(&watch));
        assert!(watch.has_save().unwrap());
    }
}

#[test]
fn a_config_written_before_its_new_folder_is_watched_is_a_save() {
    let root = tempfile::tempdir().unwrap();
    let missing = root.path().join("not/yet");
    let mut watch = watch(&[&missing]);
    fs::create_dir_all(&missing).unwrap();
    fs::write(missing.join("config.toml"), "text").unwrap();
    assert!(has_news(&watch));
    assert!(watch.has_save().unwrap());
    assert!(!watch.has_save().unwrap());
}

#[test]
fn a_folder_that_is_replaced_is_watched_again() {
    let root = tempfile::tempdir().unwrap();
    let [settings, new, old] = ["settings", "new", "old"].map(|name| root.path().join(name));
    for folder in [&settings, &new] {
        fs::create_dir(folder).unwrap();
        fs::write(folder.join("config.toml"), "text").unwrap();
    }
    let mut watch = watch(&[&settings]);

    fs::rename(&settings, &old).unwrap();
    fs::rename(&new, &settings).unwrap();
    assert!(has_news(&watch));
    assert!(watch.has_save().unwrap());

    fs::remove_dir_all(&settings).unwrap();
    assert!(!watch.has_save().unwrap());
    fs::create_dir(&settings).unwrap();
    fs::write(settings.join("config.toml"), "text").unwrap();
    assert!(has_news(&watch));
    assert!(watch.has_save().unwrap());
    fs::write(settings.join("config.toml"), "more").unwrap();
    assert!(has_news(&watch));
    assert!(watch.has_save().unwrap());
}

#[test]
fn a_file_in_place_of_the_folder_is_no_error() {
    let root = tempfile::tempdir().unwrap();
    let blocked = root.path().join("blocked");
    fs::write(&blocked, "").unwrap();
    assert!(!watch(&[&blocked]).has_save().unwrap());
}

#[test]
fn a_folder_that_was_moved_away_is_not_watched_any_more() {
    let root = tempfile::tempdir().unwrap();
    let settings = root.path().join("settings");
    fs::create_dir(&settings).unwrap();
    let mut watch = watch(&[&settings]);
    for round in 0..5 {
        fs::rename(&settings, root.path().join(round.to_string())).unwrap();
        fs::create_dir(&settings).unwrap();
        assert!(!watch.has_save().unwrap());
    }
    let info = format!("/proc/self/fdinfo/{}", watch.events.as_raw_fd());
    let watches = fs::read_to_string(info)
        .unwrap()
        .matches("inotify wd")
        .count();
    assert_eq!(watches, 1);
    fs::write(settings.join("config.toml"), "text").unwrap();
    assert!(watch.has_save().unwrap());
}
