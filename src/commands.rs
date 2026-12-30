use std::{
    env,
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
    let program = env::current_exe().map_err(Error::Program)?;
    kitty::init(&kitty, &wallpaper, &program)?;
    Ok(Installed { settings, kitty })
}

pub fn convert(image_path: &Path) -> Result<()> {
    let directories = Directories::find()?;
    if player::is_background_process() {
        return player::play(image_path, &directories);
    }
    let _turn = wait_for_other_commands()?;
    config::migrate(&directories)?;
    let image = path::absolute(image_path).map_err(|source| Error::access(image_path, source))?;
    let drawn = draw(image_path, Config::load(&directories)?)?;
    let state = State {
        image: Some(image.clone()),
    };
    state.save()?;
    present(&drawn, &image)
}

pub fn resume() -> Result<()> {
    Kitties::wait_for_own()?;
    let _turn = wait_for_other_commands()?;
    match State::load()?.image {
        Some(image) if !player::is_running()? => player::launch(&image, None, false),
        _ => Ok(()),
    }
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
    let Some(image) = State::load()?.image else {
        return Ok(());
    };
    let config = Config::load(&directories)?;
    if !Kitties::can_reach_own() && player::is_running()? {
        return Ok(());
    }
    match draw(&image, config) {
        Err(Error::NoKittySocket) => Ok(()),
        drawn => present(&drawn?, &image),
    }
}

pub(crate) fn wait_for_other_commands() -> Result<File> {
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
    config: Config,
    moves: bool,
}

fn draw(image_path: &Path, config: Config) -> Result<Drawn> {
    let wallpaper = wallpaper::default_path()?;
    let source = decoder::open(image_path, &config.while_moving())?;
    if matches!(source, Source::Moving(_)) {
        Kitties::own_address()?;
    }
    let (picture, moves) = wallpaper::compose(source, image_path, &config)?;
    player::stop()?;
    wallpaper::save(&picture, &wallpaper)?;
    Ok(Drawn {
        wallpaper,
        config,
        moves,
    })
}

fn present(drawn: &Drawn, image_path: &Path) -> Result<()> {
    let is_shown = kitty::set_background(&drawn.wallpaper);
    if drawn.moves {
        is_shown?;
        return player::launch(image_path, Some(&drawn.config), true);
    }
    let _ = kitty::share_background(&drawn.wallpaper);
    if Kitties::can_reach_own() {
        let _ = player::launch(image_path, Some(&drawn.config), false);
    }
    is_shown
}
