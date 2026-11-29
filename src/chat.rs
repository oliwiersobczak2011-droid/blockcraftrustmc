//! The chat: its messages and the line being typed. No Bevy here.

use crate::{commands, game::Game};

/// Longest line that can be typed.
pub const MAX_INPUT: usize = 100;
/// Messages kept.
const KEPT: usize = 100;
/// Messages shown while the chat is open, and while it is closed.
const SHOWN_OPEN: usize = 14;
const SHOWN_CLOSED: usize = 8;
/// Seconds a message stays on screen while the chat is closed.
const FADE: f32 = 8.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Said by the player.
    Said,
    /// The answer of a command.
    Reply,
    Error,
}

pub struct Line {
    pub text: String,
    pub kind: Kind,
    age: f32,
}

#[derive(Default)]
pub struct Chat {
    lines: Vec<Line>,
    pub input: String,
    /// Lines entered before, oldest first.
    history: Vec<String>,
    /// Which old line is shown; the length of `history` means none.
    recalled: usize,
    /// Grows with every change, so the screen knows when to redraw.
    pub revision: u64,
}

impl Chat {
    /// Starts a new line, usually empty or `/`.
    pub fn open(&mut self, start: &str) {
        self.input = start.into();
        self.recalled = self.history.len();
        self.revision += 1;
    }

    /// Adds typed characters. Only those the font can draw are kept.
    pub fn type_text(&mut self, text: &str) {
        for c in text.chars().filter(|c| c.is_ascii_graphic() || *c == ' ') {
            if self.input.len() < MAX_INPUT {
                self.input.push(c);
            }
        }
        self.revision += 1;
    }

    pub fn backspace(&mut self) {
        self.input.pop();
        self.revision += 1;
    }

    /// Brings back an earlier line (up arrow).
    pub fn older(&mut self) {
        if self.recalled > 0 {
            self.recalled -= 1;
            self.input = self.history[self.recalled].clone();
            self.revision += 1;
        }
    }

    /// Goes forward again (down arrow).
    pub fn newer(&mut self) {
        if self.recalled < self.history.len() {
            self.recalled += 1;
            self.input = self.history.get(self.recalled).cloned().unwrap_or_default();
            self.revision += 1;
        }
    }

    /// Adds a message, one line for each line of text.
    pub fn show(&mut self, text: &str, kind: Kind) {
        for part in text.lines() {
            self.lines.push(Line {
                text: part.into(),
                kind,
                age: 0.0,
            });
        }
        let extra = self.lines.len().saturating_sub(KEPT);
        self.lines.drain(..extra);
        self.revision += 1;
    }

    /// Enter: runs a command or says the line.
    pub fn submit(&mut self, game: &mut Game) {
        let line = std::mem::take(&mut self.input).trim().to_string();
        self.revision += 1;
        if line.is_empty() {
            return;
        }
        if self.history.last() != Some(&line) {
            self.history.push(line.clone());
        }
        match line.strip_prefix('/') {
            Some(command) => match commands::run(game, command) {
                Ok(reply) => self.show(&reply, Kind::Reply),
                Err(error) => self.show(&error, Kind::Error),
            },
            None => self.show(&format!("<You> {line}"), Kind::Said),
        }
    }

    pub fn tick(&mut self, dt: f32) {
        for line in &mut self.lines {
            line.age += dt;
        }
    }

    /// The messages on screen right now, oldest first.
    pub fn visible(&self, open: bool) -> &[Line] {
        let limit = if open { SHOWN_OPEN } else { SHOWN_CLOSED };
        let mut start = self.lines.len().saturating_sub(limit);
        if !open {
            // Messages get older from the end to the start of the list.
            while start < self.lines.len() && self.lines[start].age >= FADE {
                start += 1;
            }
        }
        &self.lines[start..]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{Mode, World};

    fn game() -> Game {
        Game::from_world(1, Mode::Creative, World::empty())
    }

    fn enter(chat: &mut Chat, game: &mut Game, text: &str) {
        chat.open("");
        chat.type_text(text);
        chat.submit(game);
    }

    fn texts(chat: &Chat, open: bool) -> Vec<(String, Kind)> {
        chat.visible(open)
            .iter()
            .map(|line| (line.text.clone(), line.kind))
            .collect()
    }

    #[test]
    fn lines_are_said_and_commands_run() {
        let (mut chat, mut game) = (Chat::default(), game());
        enter(&mut chat, &mut game, "  hello  ");
        enter(&mut chat, &mut game, "/help");
        enter(&mut chat, &mut game, "/fly now");
        enter(&mut chat, &mut game, "   ");
        let shown = texts(&chat, true);
        assert_eq!(shown[0], ("<You> hello".into(), Kind::Said));
        assert_eq!(shown[1], ("/help - List the commands".into(), Kind::Reply));
        assert_eq!(shown[2].1, Kind::Error);
        assert!(shown[2].0.contains("/fly"));
        assert_eq!(shown.len(), 3);
        for command in commands::COMMANDS {
            assert!(command.usage.starts_with(&format!("/{}", command.name)));
        }
    }

    #[test]
    fn arrows_bring_back_old_lines_and_typing_is_limited() {
        let (mut chat, mut game) = (Chat::default(), game());
        enter(&mut chat, &mut game, "one");
        enter(&mut chat, &mut game, "two");
        chat.open("");
        chat.older();
        assert_eq!(chat.input, "two");
        chat.older();
        chat.older();
        assert_eq!(chat.input, "one");
        chat.newer();
        chat.newer();
        assert_eq!(chat.input, "");
        chat.type_text("a\u{17c}\tb\n");
        assert_eq!(chat.input, "ab");
        chat.type_text(&"x".repeat(500));
        assert_eq!(chat.input.len(), MAX_INPUT);
        chat.backspace();
        assert_eq!(chat.input.len(), MAX_INPUT - 1);
    }

    #[test]
    fn old_messages_hide_until_the_chat_opens() {
        let (mut chat, mut game) = (Chat::default(), game());
        enter(&mut chat, &mut game, "old");
        chat.tick(FADE);
        enter(&mut chat, &mut game, "new");
        assert_eq!(texts(&chat, false).len(), 1);
        assert_eq!(texts(&chat, true).len(), 2);
        for i in 0..200 {
            chat.show(&i.to_string(), Kind::Reply);
        }
        assert_eq!(chat.visible(true).len(), SHOWN_OPEN);
        assert_eq!(chat.visible(false).len(), SHOWN_CLOSED);
        assert_eq!(chat.lines.len(), KEPT);
    }
}
