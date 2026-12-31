mod show;
mod uninstall;
mod wait;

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
    player,
    state::{Power, State},
    terminal::{
        Terminal, ghostty,
        kitty::{self, kitties::Kitties},
    },
    wallpaper::{self, Size, data_directory},
};
use show::{draw, name_own_terminal, present};
pub use uninstall::{Program, traces, uninstall};
pub use wait::wait;

pub struct Installed {
    pub settings: PathBuf,
    pub terminal: PathBuf,
    pub resumes: bool,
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
    let terminal = match asked {
        Some(terminal) => terminal,
        None => Terminal::current()?.unwrap_or(Terminal::Kitty),
    };
    if terminal == Terminal::Ghostty {
        ghostty::check_installed()?;
    }
    Ok(terminal)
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
    let program = env::current_exe().map_err(Error::Program)?;
    let resumes = match terminal {
        Terminal::Kitty => {
            kitty::init(&directory, &wallpaper, &program)?;
            true
        }
        Terminal::Ghostty => {
            let is_on = State::load()?.power == Power::On;
            ghostty::init(&directory, is_on.then_some(wallpaper.as_path()))?;
            ghostty::service::install(&program)?
        }
    };
    Ok(Installed {
        settings,
        terminal: directory,
        resumes,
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
    let drawn = draw(image_path, Config::load(&directories)?).map_err(name_own_terminal)?;
    let power = State::load()?.power;
    let remember = |power| {
        let image = Some(image.clone());
        State { image, power }.save()
    };
    remember(power)?;
    let is_shown = present(&drawn, &image).map_err(name_own_terminal);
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
            player::launch(&image, None, false, Some(&Kitties::own_address()?)).map(drop)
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
            player::launch(&image, None, false, kitty.as_deref()).map(drop)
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
        drawn => present(&drawn?, &image).map_err(name_own_terminal),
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
