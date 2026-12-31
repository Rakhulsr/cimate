use super::*;

const DELAY: Duration = Duration::from_millis(100);
const SOURCE: Identity = Identity(7);

fn shelf(directory: &tempfile::TempDir) -> Shelf {
    Shelf {
        directory: directory.path().join("cache"),
        limit: 1000,
    }
}

fn record(shelf: &Shelf) -> Film {
    let mut recorder = shelf.record(SOURCE).unwrap();
    recorder = recorder.add(vec![1; 300], DELAY).unwrap();
    recorder.prolong(DELAY);
    recorder = recorder.add(vec![2; 200], DELAY).unwrap();
    recorder.finish().unwrap()
}

fn assert_plays(film: &mut Film) {
    let mut png = Vec::new();
    for _ in 0..3 {
        assert_eq!(film.next(&mut png).unwrap(), Some(2 * DELAY));
        assert_eq!(png, [1; 300]);
        assert_eq!(film.next(&mut png).unwrap(), Some(DELAY));
        assert_eq!(png, [2; 200]);
        assert_eq!(film.next(&mut png).unwrap(), None);
        film.rewind().unwrap();
    }
}

fn plays_whole(shelf: &Shelf) -> bool {
    let Found::Film(mut film) = shelf.find(SOURCE) else {
        return false;
    };
    let mut png = Vec::new();
    loop {
        match film.next(&mut png) {
            Ok(Some(_)) => {}
            Ok(None) => return true,
            Err(_) => return false,
        }
    }
}

#[test]
fn a_film_plays_back_what_was_recorded_in_every_round() {
    let directory = tempfile::tempdir().unwrap();
    let shelf = shelf(&directory);
    assert_plays(&mut record(&shelf));
    let Found::Film(mut film) = shelf.find(SOURCE) else {
        panic!("the film is not found");
    };
    assert_plays(&mut film);
    assert!(matches!(shelf.find(Identity(8)), Found::Nothing));
}

#[test]
fn any_damage_is_noticed() {
    let directory = tempfile::tempdir().unwrap();
    let shelf = shelf(&directory);
    record(&shelf);
    assert!(plays_whole(&shelf));
    let whole = fs::read(shelf.finished()).unwrap();
    for length in 0..whole.len() {
        fs::write(shelf.finished(), &whole[..length]).unwrap();
        assert!(!plays_whole(&shelf), "cut at {length}");
    }
    for index in 0..whole.len() {
        let mut damaged = whole.clone();
        damaged[index] ^= 0x55;
        fs::write(shelf.finished(), damaged).unwrap();
        assert!(!plays_whole(&shelf), "changed at {index}");
    }
}

#[test]
fn a_film_over_the_limit_is_remembered_without_its_frames() {
    let directory = tempfile::tempdir().unwrap();
    let shelf = shelf(&directory);
    let mut recorder = shelf.record(SOURCE).ok();
    let mut added = 0;
    while let Some(recording) = recorder {
        recorder = recording.add(vec![3; 400], DELAY);
        added += 1;
    }
    assert_eq!(added, 4);
    assert!(matches!(shelf.find(SOURCE), Found::TooLarge));
    assert!(matches!(shelf.find(Identity(8)), Found::Nothing));
    assert_eq!(fs::metadata(shelf.finished()).unwrap().len(), HEADER_BYTES);
    assert!(!shelf.unfinished().exists());
}

#[test]
fn an_abandoned_recording_leaves_no_file() {
    let directory = tempfile::tempdir().unwrap();
    let shelf = shelf(&directory);
    let recorder = shelf.record(SOURCE).unwrap();
    drop(recorder.add(vec![3; 400], DELAY));
    assert_eq!(fs::read_dir(shelf.directory).unwrap().count(), 0);
}

#[test]
fn a_changed_source_or_look_has_another_identity() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("video");
    fs::write(&path, b"one").unwrap();
    let first = Identity::of(&path, (10, 15)).unwrap();
    assert_eq!(Identity::of(&path, (10, 15)).unwrap(), first);
    assert_ne!(Identity::of(&path, (10, 40)).unwrap(), first);
    fs::write(&path, b"three").unwrap();
    assert_ne!(Identity::of(&path, (10, 15)).unwrap(), first);
}
