use std::{
    fs::{self, File},
    path::{self, Path, PathBuf},
};

use rustix::{
    fs::{FlockOperation, flock},
    io::retry_on_intr,
};

use crate::{
    Error, Result,
    config::{
        self, Brightness, Change, Config, FrameRate,
        setup::{Answers, Questions},
        source::Directories,
    },
    decoder::{self, Source},
    player,
    state::State,
    terminal::kitty::{self, kitties::Kitties},
    wallpaper::{self, Size, data_directory},
};

pub struct Installed {
    pub settings: PathBuf,
    pub kitty: PathBuf,
}

pub fn questions() -> Result<Questions> {
    Questions::load(&Directories::find()?)
}

pub fn init(answers: Option<Answers>) -> Result<Installed> {
    let directories = Directories::find()?;
    let kitty = kitty::config_directory()?;
    let wallpaper = wallpaper::default_path()?;
    let _turn = wait_for_other_commands()?;
    config::migrate(&directories)?;
    let settings = Answers::save(answers, &directories)?;
    kitty::init(&kitty, &wallpaper)?;
    Ok(Installed { settings, kitty })
}

pub fn convert(image_path: &Path) -> Result<()> {
    let directories = Directories::find()?;
    if player::is_background_process() {
        return player::play(image_path, &Config::load(&directories)?);
    }
    let _turn = wait_for_other_commands()?;
    config::migrate(&directories)?;
    let image = path::absolute(image_path).map_err(|source| Error::access(image_path, source))?;
    let drawn = draw(image_path, &Config::load(&directories)?)?;
    let state = State {
        image: Some(image.clone()),
    };
    state.save()?;
    present(&drawn, &image)
}

pub struct Settings {
    pub brightness: Brightness,
    pub size: Size,
    pub frame_rate: FrameRate,
    pub image: Option<PathBuf>,
}

pub fn settings() -> Result<Settings> {
    let directories = Directories::find()?;
    config::migrate(&directories)?;
    let config = Config::load(&directories)?;
    Ok(Settings {
        brightness: config.theme.brightness(),
        size: config.size,
        frame_rate: config.frame_rate,
        image: State::load()?.image,
    })
}

pub fn set_brightness(brightness: Brightness) -> Result<()> {
    change(Change::Brightness(brightness))
}

pub fn set_size(size: Size) -> Result<()> {
    change(Change::Size(size))
}

pub fn set_frame_rate(frame_rate: FrameRate) -> Result<()> {
    change(Change::FrameRate(frame_rate))
}

fn change(change: Change) -> Result<()> {
    let directories = Directories::find()?;
    let _turn = wait_for_other_commands()?;
    config::migrate(&directories)?;
    change.save(&directories)?;
    match State::load()?.image {
        Some(image) => present(&draw(&image, &Config::load(&directories)?)?, &image),
        None => Ok(()),
    }
}

fn wait_for_other_commands() -> Result<File> {
    let directory = data_directory()?;
    let path = directory.join("command.lock");
    fs::create_dir_all(&directory)
        .and_then(|()| File::create(&path))
        .and_then(|lock| {
            retry_on_intr(|| flock(&lock, FlockOperation::LockExclusive))?;
            Ok(lock)
        })
        .map_err(|source| Error::access(&path, source))
}

struct Drawn {
    wallpaper: PathBuf,
    moves: bool,
}

fn draw(image_path: &Path, config: &Config) -> Result<Drawn> {
    let wallpaper = wallpaper::default_path()?;
    let moving = config.while_moving();
    let (picture, moves) = match decoder::open(image_path, &moving)? {
        Source::Still(picture) => {
            player::stop()?;
            (wallpaper::render(picture, config), false)
        }
        Source::Moving(mut frames) => {
            Kitties::own_address()?;
            let first = frames.next()?.ok_or_else(|| Error::NoFrames {
                path: image_path.to_owned(),
            })?;
            player::stop()?;
            (wallpaper::render(first.image, &moving), true)
        }
    };
    wallpaper::save(&picture, &wallpaper)?;
    Ok(Drawn { wallpaper, moves })
}

fn present(drawn: &Drawn, image_path: &Path) -> Result<()> {
    kitty::set_background(&drawn.wallpaper)?;
    if drawn.moves {
        player::launch(image_path)?;
    } else {
        let _ = kitty::share_background(&drawn.wallpaper);
    }
    Ok(())
}
