use super::{INPUT_LIMIT, TOO_LONG, clean};
use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers};
use std::collections::VecDeque;
use unicode_segmentation::UnicodeSegmentation;

const COMMANDS: &[(&str, &str)] = &[
    ("/topics", "Search knowledge"),
    ("/kb", "Pin guidance by topic or path"),
    ("/status", "Check usage"),
    ("/soul", "View instructions"),
    ("/shadow", "Two independent answers · 2 calls"),
    ("/help", "All commands"),
    ("/clear", "Unpin guidance"),
    ("/reset", "Clear conversation and pin"),
    ("/exit", "Leave DAF"),
];

#[derive(Debug, PartialEq)]
pub enum Action {
    Quit,
    Edit,
    Submit(String),
    Notice(&'static str),
    Scroll(bool),
}

#[derive(Default)]
pub struct Editor {
    pub input: String,
    pub cursor: usize,
    pub choice: usize,
    history: VecDeque<String>,
    at: Option<usize>,
    draft: String,
}

impl Editor {
    pub fn matches(&self) -> Vec<(&'static str, &'static str)> {
        if !self.input.starts_with('/') || self.input.contains(char::is_whitespace) {
            return vec![];
        }
        COMMANDS
            .iter()
            .copied()
            .filter(|(name, _)| name.starts_with(&self.input))
            .collect()
    }

    pub fn restore(&mut self, input: String) {
        self.cursor = input.len();
        self.input = input;
        self.choice = 0;
    }

    fn insert(&mut self, text: &str) -> Action {
        if self.input.len() + text.len() > INPUT_LIMIT {
            return Action::Notice(TOO_LONG);
        }
        if self.cursor == self.input.len() {
            self.input.push_str(text);
            self.cursor = self.input.len();
            self.choice = 0;
            return Action::Edit;
        }
        self.input.insert_str(self.cursor, text);
        // Inserting a joiner can merge the new character with following text.
        self.cursor = self
            .input
            .grapheme_indices(true)
            .map(|(idx, _)| idx)
            .find(|&idx| idx >= self.cursor + text.len())
            .unwrap_or(self.input.len());
        self.choice = 0;
        Action::Edit
    }

    fn history(&mut self, older: bool) {
        let len = self.history.len();
        if len == 0 || (!older && self.at.is_none()) {
            return;
        }
        if self.at.is_none() {
            self.draft.clone_from(&self.input);
        }
        let idx = self.at.unwrap_or(len);
        let next = if older {
            idx.saturating_sub(1)
        } else {
            idx + 1
        };
        self.at = (next < len).then_some(next);
        let input = self
            .history
            .get(next)
            .cloned()
            .unwrap_or_else(|| std::mem::take(&mut self.draft));
        self.restore(input);
    }

    fn previous(&self) -> usize {
        self.input[..self.cursor]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(offset, _)| offset)
    }

    fn next(&self) -> usize {
        self.cursor
            + self.input[self.cursor..]
                .graphemes(true)
                .next()
                .map_or(0, str::len)
    }

    pub fn handle(&mut self, event: Event) -> Action {
        let key = match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => key,
            Event::Paste(text) => return self.insert(&clean(&text)),
            _ => return Action::Edit,
        };
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let menu = self.matches();
        match key.code {
            KeyCode::Char('d') if ctrl => return Action::Quit,
            KeyCode::Char('c') if ctrl && self.input.is_empty() => return Action::Quit,
            KeyCode::Char('c' | 'u') if ctrl => self.cancel(),
            KeyCode::Esc => self.cancel(),
            KeyCode::PageUp => return Action::Scroll(true),
            KeyCode::PageDown => return Action::Scroll(false),
            KeyCode::Up | KeyCode::Down if menu.len() > 1 => {
                let step = if key.code == KeyCode::Up {
                    menu.len() - 1
                } else {
                    1
                };
                self.choice = (self.choice + step) % menu.len();
            }
            KeyCode::Up | KeyCode::Down => self.history(key.code == KeyCode::Up),
            KeyCode::Left => self.cursor = self.previous(),
            KeyCode::Right => self.cursor = self.next(),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.input.len(),
            KeyCode::Backspace => {
                let prev = self.previous();
                self.input.drain(prev..self.cursor);
                self.cursor = prev;
                self.choice = 0;
            }
            KeyCode::Delete => {
                self.input.drain(self.cursor..self.next());
                self.choice = 0;
            }
            KeyCode::Char('j') if ctrl => return self.insert("\n"),
            KeyCode::Enter if !key.modifiers.is_empty() => return self.insert("\n"),
            KeyCode::Tab | KeyCode::Enter
                if menu.get(self.choice).is_some_and(|(name, _)| {
                    key.code == KeyCode::Tab
                        || *name != self.input
                        || matches!(*name, "/kb" | "/shadow")
                }) =>
            {
                // Completion never runs a command by itself.
                let command = menu[self.choice].0;
                let suffix = if matches!(command, "/kb" | "/topics" | "/shadow") {
                    " "
                } else {
                    ""
                };
                self.restore(format!("{command}{suffix}"));
            }
            KeyCode::Enter if !self.input.trim().is_empty() => {
                let input = std::mem::take(&mut self.input);
                self.cancel();
                if self.history.back() != Some(&input) {
                    if self.history.len() >= 40 {
                        self.history.pop_front();
                    }
                    self.history.push_back(input.clone());
                }
                return Action::Submit(input);
            }
            KeyCode::Char(c) if !ctrl && !c.is_control() => {
                return self.insert(&clean(&c.to_string()));
            }
            _ => {}
        }
        Action::Edit
    }

    fn cancel(&mut self) {
        self.draft.clear();
        self.at = None;
        self.restore(String::new());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyEvent;

    fn press(key: KeyCode) -> Event {
        Event::Key(KeyEvent::new(key, KeyModifiers::NONE))
    }

    #[test]
    fn history_keeps_an_unfinished_draft() {
        let mut e = Editor::default();
        e.restore("/status".into());
        assert_eq!(
            e.handle(press(KeyCode::Enter)),
            Action::Submit("/status".into())
        );
        e.restore("draft".into());
        e.handle(press(KeyCode::Up));
        assert_eq!(e.input, "/status");
        e.handle(press(KeyCode::Down));
        assert_eq!(e.input, "draft");
    }

    #[test]
    fn paste_stays_in_editor_and_backspace_respects_clusters() {
        let mut e = Editor::default();
        assert_eq!(
            e.handle(Event::Paste("🌷\r\nna\u{0308}👩‍💻".into())),
            Action::Edit
        );
        e.handle(press(KeyCode::Left));
        e.handle(press(KeyCode::Backspace));
        assert_eq!(e.input, "🌷\nn👩‍💻");
        assert_eq!(
            e.handle(Event::Paste("q".repeat(INPUT_LIMIT))),
            Action::Notice(TOO_LONG)
        );
        assert_eq!(e.input, "🌷\nn👩‍💻");
    }

    #[test]
    fn completion_requires_explicit_submission() {
        let mut e = Editor::default();
        e.restore("/".into());
        e.handle(press(KeyCode::Down));
        assert_eq!(e.handle(press(KeyCode::Enter)), Action::Edit);
        assert_eq!(e.input, "/kb ");
        e.restore("/res".into());
        assert_eq!(e.handle(press(KeyCode::Tab)), Action::Edit);
        assert_eq!(e.input, "/reset");
    }
}
