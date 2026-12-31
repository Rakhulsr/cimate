use std::{collections::HashSet, process::Child};

use super::wait_for_other_commands;
use crate::{
    Error, Result, player,
    state::{Power, State},
    terminal::ghostty::{self, openings::Openings},
};

pub fn wait() -> Result<()> {
    let mut served = HashSet::new();
    let mut child: Option<Child> = None;
    while ghostty::is_set_up()? {
        let openings = Openings::watch()?;
        let turn = wait_for_other_commands()?;
        if let Some(player) = player::running()? {
            drop(turn);
            player.wait_for_end()?;
            if let Some(child) = &mut child {
                let _ = child.try_wait();
            }
            continue;
        }
        let open = ghostty::processes()?;
        let is_opened = !open.is_subset(&served);
        served = open;
        if is_opened {
            match start_player() {
                Ok(None) => {}
                Ok(started) => {
                    child = started;
                    continue;
                }
                Err(error @ Error::Launch(_)) => return Err(error),
                Err(error) => player::report(&error),
            }
        }
        drop(turn);
        openings.wait_for_next().map_err(Error::Ghostty)?;
    }
    Ok(())
}

fn start_player() -> Result<Option<Child>> {
    match State::load()? {
        State {
            image: Some(image),
            power: Power::On,
        } => player::launch(&image, None, false, None).map(Some),
        _ => Ok(None),
    }
}
