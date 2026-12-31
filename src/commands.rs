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
    state::{Power, State},
    terminal::{
        Terminal, ghostty,
        kitty::{self, kitties::Kitties},
    },
    wallpaper::{self, Size, data_directory},
};

pub struct Installed {
    pub settings: PathBuf,
    pub terminal: PathBuf,
}

pub fn questions(terminal: Terminal) -> Result<Option<Questions>> {
    let directories = Directories::find()?;
    let questions = Questions::load(&directories)?;
    let is_set_up = match terminal {
        Terminal::Kitty => kitty::is_set_up()?,
        Terminal::Ghostty => ghostty::is_set_up()?,
    };
    let has_settings = directories.config()?.is_some();
    Ok((is_set_up || !has_settings).then_some(questions))
}

pub fn choose_terminal(asked: Option<Terminal>) -> Result<Terminal> {
    match asked {
        Some(Terminal::Ghostty) => ghostty::check_installed().map(|()| Terminal::Ghostty),
        Some(Terminal::Kitty) => Ok(Terminal::Kitty),
        None if Terminal::current() == Some(Terminal::Ghostty) => Err(Error::InsideGhostty),
        None => Ok(Terminal::Kitty),
    }
}

pub fn init(terminal: Terminal, answers: Option<Answers>) -> Result<Installed> {
    let directories = Directories::find()?;
    let directory = match terminal {
        Terminal::Kitty => kitty::config_directory()?,
        Terminal::Ghostty => ghostty::config_directory()?,
    };
    let wallpaper = wallpaper::default_path()?;
    let _turn = wait_for_other_commands()?;
    config::migrate(&directories)?;
    let settings = Answers::save(answers, &directories)?;
    match terminal {
        Terminal::Kitty => {
            let program = env::current_exe().map_err(Error::Program)?;
            kitty::init(&directory, &wallpaper, &program)?;
        }
        Terminal::Ghostty => {
            let is_on = State::load()?.power == Power::On;
            ghostty::init(&directory, is_on.then_some(wallpaper.as_path()))?;
        }
    }
    Ok(Installed {
        settings,
        terminal: directory,
    })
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
    let power = State::load()?.power;
    let remember = |power| {
        let image = Some(image.clone());
        State { image, power }.save()
    };
    remember(power)?;
    let is_shown = present(&drawn, &image);
    if power == Power::On {
        return is_shown;
    }
    if is_shown.is_err() {
        player::stop()?;
        let _ = ghostty::clear();
        let _ = kitty::clear_background();
        return is_shown;
    }
    remember(Power::On)
}

pub fn resume() -> Result<()> {
    Kitties::wait_for_own()?;
    let _turn = wait_for_other_commands()?;
    let state = State::load()?;
    if state.power == Power::Off {
        return kitty::clear_background().map(drop);
    }
    match state.image {
        Some(image) if !player::is_running()? => {
            player::launch(&image, None, false, Some(&Kitties::own_address()?))
        }
        _ => Ok(()),
    }
}

pub fn off() -> Result<usize> {
    let _turn = wait_for_other_commands()?;
    let state = State {
        power: Power::Off,
        ..State::load()?
    };
    state.save()?;
    player::stop()?;
    let is_cleared = ghostty::clear();
    let refusals = kitty::clear_background()?;
    is_cleared.map(|()| refusals)
}

pub fn on() -> Result<()> {
    let _turn = wait_for_other_commands()?;
    let state = State::load()?;
    let wallpaper = wallpaper::default_path()?;
    if state.image.is_none() && !wallpaper.exists() {
        return Err(Error::NoWallpaper);
    }
    let state = State {
        power: Power::On,
        ..state
    };
    state.save()?;
    if player::is_running()? {
        return Ok(());
    }
    ghostty::show(&wallpaper)?;
    let kitty = kitty::restore_background(&wallpaper)?;
    match state.image {
        Some(image) if kitty.is_some() || ghostty::running()?.is_some() => {
            player::launch(&image, None, false, kitty.as_deref())
        }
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
    let State {
        image: Some(image),
        power: Power::On,
    } = State::load()?
    else {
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
    let needs_socket = !ghostty::is_set_up()? || kitty::is_inside_kitty_without_socket();
    if needs_socket && matches!(source, Source::Moving(_)) {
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
    if ghostty::is_set_up()? {
        return present_everywhere(drawn, image_path);
    }
    let is_shown = kitty::set_background(&drawn.wallpaper);
    if drawn.moves {
        is_shown?;
        let kitty = Kitties::own_address()?;
        return player::launch(image_path, Some(&drawn.config), true, Some(&kitty));
    }
    let _ = kitty::share_background(&drawn.wallpaper);
    if Kitties::can_reach_own()
        && let Ok(kitty) = Kitties::own_address()
    {
        let _ = player::launch(image_path, Some(&drawn.config), false, Some(&kitty));
    }
    is_shown
}

fn present_everywhere(drawn: &Drawn, image_path: &Path) -> Result<()> {
    ghostty::show(&drawn.wallpaper)?;
    let kitty = kitty::restore_background(&drawn.wallpaper).map_err(|error| match error {
        Error::FrameRefused { .. } => Error::KittyRefused {
            image: drawn.wallpaper.clone(),
        },
        error => error,
    })?;
    if kitty.is_none() && ghostty::running()?.is_none() {
        return Ok(());
    }
    let launched = player::launch(
        image_path,
        Some(&drawn.config),
        drawn.moves,
        kitty.as_deref(),
    );
    if drawn.moves { launched } else { Ok(()) }
}
