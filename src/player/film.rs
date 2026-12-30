use std::{
    fs::{self, File},
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, BufReader, BufWriter, ErrorKind, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use crate::{Result, config::base_directory};

const LARGEST_FILM: u64 = 256 * 1024 * 1024;
const LARGEST_FRAME: u32 = 64 * 1024 * 1024;
const LAYOUT: u32 = 1;
const HEADER_BYTES: u64 = 16;
const TOO_LARGE: u64 = 0;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Identity(u64);

impl Identity {
    pub fn of(path: &Path, look: impl Hash) -> io::Result<Self> {
        let metadata = fs::metadata(path)?;
        let version = (LAYOUT, env!("CARGO_PKG_VERSION"));
        let content = (metadata.len(), metadata.modified()?);
        Ok(Self(digest((version, path, content, look))))
    }
}

pub struct Shelf {
    directory: PathBuf,
    limit: u64,
}

pub enum Found {
    Film(Film),
    TooLarge,
    Nothing,
}

impl Shelf {
    pub fn open() -> Result<Self> {
        Ok(Self {
            directory: base_directory("XDG_CACHE_HOME", ".cache")?.join("cimate"),
            limit: LARGEST_FILM,
        })
    }

    pub fn find(&self, identity: Identity) -> Found {
        Film::open(&self.finished(), identity).unwrap_or(Found::Nothing)
    }

    pub fn record(&self, identity: Identity) -> io::Result<Recorder> {
        fs::create_dir_all(&self.directory)?;
        let _ = fs::remove_file(self.finished());
        let mut recorder = Recorder {
            output: BufWriter::new(File::create(self.unfinished())?),
            finished: self.finished(),
            unfinished: self.unfinished(),
            limit: self.limit,
            identity,
            frames: 0,
            written: 0,
            pending: None,
        };
        recorder.output.write_all(&[0; HEADER_BYTES as usize])?;
        Ok(recorder)
    }

    pub fn discard_unfinished(&self) {
        let _ = fs::remove_file(self.unfinished());
    }

    fn finished(&self) -> PathBuf {
        self.directory.join("film")
    }

    fn unfinished(&self) -> PathBuf {
        self.directory.join("film.part")
    }
}

pub struct Recorder {
    output: BufWriter<File>,
    finished: PathBuf,
    unfinished: PathBuf,
    limit: u64,
    identity: Identity,
    frames: u64,
    written: u64,
    pending: Option<(Vec<u8>, Duration)>,
}

impl Recorder {
    pub fn identity(&self) -> Identity {
        self.identity
    }

    pub fn add(mut self, png: Vec<u8>, delay: Duration) -> Option<Self> {
        self.write_pending().ok()?;
        self.pending = Some((png, delay));
        if self.written <= self.limit {
            return Some(self);
        }
        let _ = self.give_up();
        None
    }

    pub fn prolong(&mut self, delay: Duration) {
        if let Some((_, shown)) = &mut self.pending {
            *shown += delay;
        }
    }

    pub fn finish(mut self) -> io::Result<Film> {
        self.write_pending()?;
        self.seal(self.frames)?;
        let mut film = Film {
            input: BufReader::new(File::open(&self.finished)?),
            frames: self.frames,
            played: 0,
        };
        film.rewind()?;
        Ok(film)
    }

    fn give_up(&mut self) -> io::Result<()> {
        self.output.flush()?;
        self.output.get_ref().set_len(HEADER_BYTES)?;
        self.seal(TOO_LARGE)
    }

    fn write_pending(&mut self) -> io::Result<()> {
        let Some((png, delay)) = self.pending.take() else {
            return Ok(());
        };
        let length = u32::try_from(png.len()).map_err(io::Error::other)?;
        let delay = u64::try_from(delay.as_nanos()).map_err(io::Error::other)?;
        self.output.write_all(&length.to_le_bytes())?;
        self.output.write_all(&delay.to_le_bytes())?;
        self.output
            .write_all(&digest((delay, &png)).to_le_bytes())?;
        self.output.write_all(&png)?;
        self.frames += 1;
        self.written += u64::from(length);
        Ok(())
    }

    fn seal(&mut self, frames: u64) -> io::Result<()> {
        self.output.seek(SeekFrom::Start(0))?;
        self.output.write_all(&frames.to_le_bytes())?;
        self.output
            .write_all(&digest((self.identity, frames)).to_le_bytes())?;
        self.output.flush()?;
        fs::rename(&self.unfinished, &self.finished)
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.unfinished);
    }
}

pub struct Film {
    input: BufReader<File>,
    frames: u64,
    played: u64,
}

impl Film {
    fn open(path: &Path, identity: Identity) -> io::Result<Found> {
        let mut input = BufReader::new(File::open(path)?);
        let frames = u64::from_le_bytes(read_bytes(&mut input)?);
        let seal = u64::from_le_bytes(read_bytes(&mut input)?);
        Ok(if seal != digest((identity, frames)) {
            Found::Nothing
        } else if frames == TOO_LARGE {
            Found::TooLarge
        } else {
            Found::Film(Self {
                input,
                frames,
                played: 0,
            })
        })
    }

    pub fn frames(&self) -> u64 {
        self.frames
    }

    pub fn rewind(&mut self) -> io::Result<()> {
        self.played = 0;
        self.input.seek(SeekFrom::Start(HEADER_BYTES)).map(drop)
    }

    pub fn next(&mut self, png: &mut Vec<u8>) -> io::Result<Option<Duration>> {
        if self.played == self.frames {
            return Ok(None);
        }
        let length = u32::from_le_bytes(read_bytes(&mut self.input)?);
        let delay = u64::from_le_bytes(read_bytes(&mut self.input)?);
        let expected = u64::from_le_bytes(read_bytes(&mut self.input)?);
        if length > LARGEST_FRAME {
            return Err(ErrorKind::InvalidData.into());
        }
        png.resize(length as usize, 0);
        self.input.read_exact(png)?;
        if digest((delay, &*png)) != expected {
            return Err(ErrorKind::InvalidData.into());
        }
        self.played += 1;
        Ok(Some(Duration::from_nanos(delay)))
    }
}

fn read_bytes<const COUNT: usize>(input: &mut impl Read) -> io::Result<[u8; COUNT]> {
    let mut bytes = [0; COUNT];
    input.read_exact(&mut bytes)?;
    Ok(bytes)
}

pub fn digest(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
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
}
