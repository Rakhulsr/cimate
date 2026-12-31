use std::{
    fmt::Display,
    io::{self, IsTerminal},
    str::FromStr,
};

use cimate::config::setup::{Answers, Choice, Question, Questions};
use inquire::{Confirm, CustomUserError, InquireError, Select, Text, validator::Validation};

const HELP: &str = "up and down to move, enter to select, esc to cancel";

const CANCELLED: &str = "cancelled, nothing was changed";

pub fn can_ask() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal() && io::stderr().is_terminal()
}

pub fn ask(questions: Questions) -> anyhow::Result<Answers> {
    let theme = select("Theme", questions.theme)?.unwrap_or_default();
    let size = match select("Wallpaper size", questions.size)? {
        Some(size) => size,
        None => typed("Wallpaper size as WIDTHxHEIGHT")?,
    };
    let frame_rate = select("FPS of moving wallpapers", questions.frame_rate)?.unwrap_or_default();
    let brightness = match select("Brightness", questions.brightness)? {
        Some(brightness) => brightness,
        None => typed("Brightness in percent")?,
    };
    Ok(Answers {
        theme,
        size,
        frame_rate,
        brightness,
    })
}

pub fn confirm(question: &str) -> anyhow::Result<()> {
    let is_confirmed = answered(Confirm::new(question).with_default(false).prompt())?;
    anyhow::ensure!(is_confirmed, CANCELLED);
    Ok(())
}

fn select<T: Display>(message: &str, question: Question<T>) -> anyhow::Result<Option<T>> {
    let choice = answered(
        Select::new(message, question.choices)
            .with_starting_cursor(question.selected)
            .without_filtering()
            .with_help_message(HELP)
            .with_formatter(&|answer| match answer.value {
                Choice::Value { value, .. } => value.to_string(),
                Choice::Own => answer.value.to_string(),
            })
            .prompt(),
    )?;
    Ok(match choice {
        Choice::Value { value, .. } => Some(value),
        Choice::Own => None,
    })
}

fn typed<T>(message: &str) -> anyhow::Result<T>
where
    T: FromStr,
    T::Err: Display,
{
    let text = answered(
        Text::new(message)
            .with_validator(|text: &str| {
                Ok::<_, CustomUserError>(match text.parse::<T>() {
                    Ok(_) => Validation::Valid,
                    Err(error) => Validation::Invalid(error.to_string().into()),
                })
            })
            .prompt(),
    )?;
    text.parse()
        .map_err(|error: T::Err| anyhow::anyhow!("{error}"))
}

fn answered<T>(result: Result<T, InquireError>) -> anyhow::Result<T> {
    result.map_err(|error| match error {
        InquireError::OperationCanceled | InquireError::OperationInterrupted => {
            anyhow::anyhow!("{CANCELLED}")
        }
        error => error.into(),
    })
}
