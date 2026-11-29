//! The chat commands. No Bevy here.
//!
//! To add a command, write a function like `help` and list it in `COMMANDS`.
//! It gets the open world and the words typed after the command name. Its text
//! is shown in the chat: `Ok` normally, `Err` in red.

use crate::game::Game;

pub struct Command {
    /// What is typed after the `/`.
    pub name: &'static str,
    pub usage: &'static str,
    pub help: &'static str,
    pub run: fn(&mut Game, &[&str]) -> Result<String, String>,
}

pub const COMMANDS: &[Command] = &[Command {
    name: "help",
    usage: "/help",
    help: "List the commands",
    run: help,
}];

fn help(_: &mut Game, _: &[&str]) -> Result<String, String> {
    let lines: Vec<String> = COMMANDS
        .iter()
        .map(|command| format!("{} - {}", command.usage, command.help))
        .collect();
    Ok(lines.join("\n"))
}

/// Runs a line typed without its leading `/`.
pub fn run(game: &mut Game, line: &str) -> Result<String, String> {
    let mut words = line.split_whitespace();
    let name = words.next().unwrap_or_default();
    let arguments: Vec<&str> = words.collect();
    let command = COMMANDS
        .iter()
        .find(|command| command.name.eq_ignore_ascii_case(name))
        .ok_or_else(|| format!("Unknown command: /{name}. Type /help."))?;
    (command.run)(game, &arguments)
}
