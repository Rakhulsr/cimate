use std::{
    fs::{self, File},
    hash::Hash,
    io::{self, BufReader, BufWriter, ErrorKind, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use crate::{Result, config::base_directory, file::digest};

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

pub fn cache_directory() -> Result<PathBuf> {
    Ok(base_directory("XDG_CACHE_HOME", ".cache")?.join("cimate"))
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
            directory: cache_directory()?,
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

#[cfg(test)]
mod tests;
