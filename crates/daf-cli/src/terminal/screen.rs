use super::editor::Editor;
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{DisableBracketedPaste, EnableBracketedPaste},
    execute, queue,
    style::{Color, Print, ResetColor, SetForegroundColor},
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::{
    collections::VecDeque,
    io::{self, Write},
    time::Duration,
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Accent,
    Answer,
    Warning,
    Plain,
}

#[derive(Default)]
pub struct Transcript {
    entries: VecDeque<(Tone, String)>,
    lines: Vec<(Tone, String)>,
    width: usize,
    offset: usize,
}

impl Transcript {
    pub fn push(&mut self, tone: Tone, message: &str) {
        self.entries.push_back((tone, message.to_owned()));
        while self.entries.len() > 64
            || (self.entries.len() > 1
                && self
                    .entries
                    .iter()
                    .map(|(_, text)| text.len())
                    .sum::<usize>()
                    > 256 * 1024)
        {
            self.entries.pop_front();
        }
        self.offset = 0;
        self.width = 0;
    }

    pub fn scroll(&mut self, up: bool, height: usize) {
        let page = height.saturating_sub(10).max(1);
        self.offset = if up {
            self.offset.saturating_add(page)
        } else {
            self.offset.saturating_sub(page)
        };
    }

    fn show(&mut self, width: usize, height: usize) -> &[(Tone, String)] {
        if self.width != width {
            self.lines.clear();
            for (tone, text) in &self.entries {
                let name = match tone {
                    Tone::Accent => "YOU",
                    Tone::Answer => "DAF",
                    _ => "NOTICE",
                };
                if !self.lines.is_empty() {
                    self.lines.push((Tone::Plain, String::new()));
                }
                self.lines.push((*tone, name.to_string()));
                for line in text.split('\n') {
                    if line.width() <= width {
                        self.lines.push((Tone::Plain, line.to_string()));
                    } else {
                        self.lines.extend(
                            wrap(line, width, None)
                                .0
                                .into_iter()
                                .map(|s| (Tone::Plain, s)),
                        );
                    }
                }
            }
            self.width = width;
        }
        self.offset = self.offset.min(self.lines.len().saturating_sub(height));
        let end = self.lines.len() - self.offset;
        &self.lines[end.saturating_sub(height)..end]
    }
}

/// Wrap at grapheme boundaries. Keep the editor cursor in terminal cells even
/// when a grapheme consists of multiple Unicode scalars or spans two columns.
fn wrap(text: &str, width: usize, cursor: Option<usize>) -> (Vec<String>, (usize, usize)) {
    let mut lines = vec![];
    let mut line = String::new();
    let mut col = 0;
    let mut position = (0, 0);
    let mut soft_break = None;
    for (idx, g) in text.grapheme_indices(true) {
        if col + g.width() > width && g != "\n" {
            // Keep prose readable while preserving indentation and long tokens.
            // The editor always wraps by cell so its cursor stays predictable.
            if let Some((byte, cell)) = soft_break.take().filter(|_| !g.trim().is_empty()) {
                let rest = line.split_off(byte);
                lines.push(std::mem::replace(&mut line, rest));
                col -= cell;
            } else {
                lines.push(std::mem::take(&mut line));
                col = 0;
            }
        }
        if cursor == Some(idx) {
            position = (lines.len(), col);
        }
        if g == "\n" {
            lines.push(std::mem::take(&mut line));
            col = 0;
            soft_break = None;
        } else {
            col += g.width();
            line.push_str(g);
            if cursor.is_none() && g.trim().is_empty() && col > width / 4 {
                soft_break = Some((line.len(), col));
            }
        }
    }
    if cursor == Some(text.len()) {
        if col == width {
            lines.push(std::mem::take(&mut line));
            col = 0;
        }
        position = (lines.len(), col);
    }
    lines.push(line);
    (lines, position)
}

fn clip(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_string();
    }
    let mut used = 0;
    let mut fitted = String::new();
    for g in text.graphemes(true) {
        used += g.width();
        if used >= width {
            break;
        }
        fitted.push_str(g);
    }
    fitted.push('…');
    fitted
}

#[derive(Default)]
struct Frame {
    rows: Vec<(Tone, String)>,
    cursor: Option<(u16, u16)>,
}

impl Frame {
    fn at(&mut self, y: usize, tone: Tone, text: impl Into<String>) {
        self.rows[y] = (tone, text.into());
    }

    fn layout(
        size: (u16, u16),
        transcript: &mut Transcript,
        editor: &Editor,
        label: &str,
        stats: &str,
        waiting: Option<Duration>,
    ) -> Self {
        let (w, h) = (size.0 as usize, size.1 as usize);
        let mut frame = Self {
            rows: vec![(Tone::Plain, String::new()); h],
            cursor: None,
        };
        if w < 24 || h < 7 {
            if h > 0 {
                frame.at(0, Tone::Warning, "Resize · ^D quit");
            }
            return frame;
        }
        let width = w - 5;
        frame.at(0, Tone::Accent, format!("DAF  /  {label}"));
        frame.at(1, Tone::Plain, stats);
        let (input, (row, col)) = wrap(&editor.input, width - 2, Some(editor.cursor));
        let shown = input.len().min((h / 4).clamp(1, 6));
        let start = input.len().saturating_sub(shown).min(row);
        let first = h - shown - 1;
        frame.at(first - 1, Tone::Accent, "─".repeat(width));
        let body = first - 3;
        if transcript.entries.is_empty() {
            let hints = [
                (
                    Tone::Answer,
                    if label == "offline" {
                        "Explore local knowledge"
                    } else {
                        "Ask a question or pin guidance"
                    },
                ),
                (Tone::Plain, "/topics sql      Search knowledge"),
                (Tone::Plain, "/kb botany       Pin a topic"),
                (Tone::Plain, "/kb src/main.rs  Pin by path"),
                (Tone::Plain, "/help            Commands"),
                (Tone::Plain, ""),
                (
                    Tone::Plain,
                    if label == "offline" {
                        "Set DAF_PROVIDER to connect an AI provider."
                    } else {
                        "Use /shadow for a second opinion (2 calls)."
                    },
                ),
            ];
            let top = 2 + body.saturating_sub(hints.len()) / 2;
            for (i, (tone, text)) in hints.iter().take(body).enumerate() {
                frame.at(top + i, *tone, *text);
            }
        } else {
            let lines = transcript.show(width, body);
            for (i, (tone, line)) in lines.iter().enumerate() {
                frame.at(2 + i, *tone, line);
            }
        }

        let menu = editor.matches();
        let mut footer = if transcript.offset != 0 {
            format!("↓ {} lines below   PgDn follow", transcript.offset)
        } else if w < 60 {
            "Enter send   / menu   ^D exit".to_string()
        } else if w >= 76 {
            "Enter send   ^J newline   / menu   ↑↓ history   PgUp scroll   ^D exit".to_string()
        } else {
            "Enter send   ^J newline   / menu   PgUp scroll   ^D exit".to_string()
        };
        if !menu.is_empty() {
            let n = menu.len().min(body);
            let begin = editor.choice.saturating_add(1).saturating_sub(n);
            for (i, (name, help)) in menu.iter().skip(begin).take(n).enumerate() {
                let selected = i + begin == editor.choice;
                let (tone, mark) = if selected {
                    (Tone::Answer, "›")
                } else {
                    (Tone::Plain, " ")
                };
                frame.at(first - 1 - n + i, tone, format!("{mark} {name:<9} {help}"));
            }
            footer = "↑↓ choose   Tab complete   Enter confirm   Esc clear".to_string();
        }
        for (i, text) in input.iter().skip(start).take(shown).enumerate() {
            let prefix = if start + i == 0 { "› " } else { "  " };
            frame.at(first + i, Tone::Accent, format!("{prefix}{text}"));
        }
        frame.cursor = Some(((4 + col) as u16, (first + row - start) as u16));
        if let Some(elapsed) = waiting {
            let spinner = ['◐', '◓', '◑', '◒'][(elapsed.as_millis() / 180 % 4) as usize];
            frame.at(
                h - 1,
                Tone::Answer,
                format!(
                    "{spinner} {}s   Esc cancel   Edit next draft while waiting",
                    elapsed.as_secs()
                ),
            );
        } else {
            frame.at(h - 1, Tone::Plain, footer);
        }
        frame
    }
}

pub struct Screen {
    out: io::Stdout,
    size: (u16, u16),
    color: bool,
    last: Frame,
}

impl Screen {
    pub fn enter() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        let mut screen = Self {
            out: io::stdout(),
            size: (0, 0),
            color: std::env::var_os("NO_COLOR").is_none(),
            last: Frame::default(),
        };
        execute!(screen.out, EnterAlternateScreen, EnableBracketedPaste, Hide)?;
        Ok(screen)
    }

    pub fn height(&self) -> usize {
        self.size.1 as usize
    }

    pub fn draw(
        &mut self,
        transcript: &mut Transcript,
        editor: &Editor,
        label: &str,
        stats: &str,
        waiting: Option<Duration>,
    ) -> io::Result<()> {
        let size = terminal::size()?;
        let frame = Frame::layout(size, transcript, editor, label, stats, waiting);
        if self.size != size {
            queue!(self.out, Clear(ClearType::All))?;
            self.last = Frame::default();
            self.size = size;
        }
        let mut changed = self.last.cursor != frame.cursor;
        let width = size.0.saturating_sub(3) as usize;
        for (i, row) in frame.rows.iter().enumerate() {
            if self.last.rows.get(i) == Some(row) || width == 0 {
                continue;
            }
            changed = true;
            queue!(
                self.out,
                Hide,
                MoveTo(2, i as u16),
                Clear(ClearType::CurrentLine)
            )?;
            if self.color {
                let color = match row.0 {
                    Tone::Accent => Color::Cyan,
                    Tone::Answer => Color::Green,
                    Tone::Warning => Color::Yellow,
                    Tone::Plain => Color::Reset,
                };
                queue!(self.out, SetForegroundColor(color))?;
            }
            queue!(self.out, Print(clip(&row.1, width)))?;
        }
        if changed {
            if self.color {
                queue!(self.out, ResetColor)?;
            }
            if let Some((x, y)) = frame.cursor {
                queue!(self.out, MoveTo(x, y), Show)?;
            } else {
                queue!(self.out, Hide)?;
            }
            self.out.flush()?;
        }
        self.last = frame;
        Ok(())
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = execute!(self.out, DisableBracketedPaste, Show, LeaveAlternateScreen);
        let _ = terminal::disable_raw_mode();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unicode_is_laid_out_in_cells() {
        let (lines, pos) = wrap("a桃🌷", 4, Some(4));
        assert_eq!(lines, ["a桃", "🌷"]);
        assert_eq!(pos, (1, 0));
        assert_eq!(clip("👩‍💻ab", 3), "👩‍💻…");
        assert_eq!(wrap("a\nb", 10, Some(3)).1, (1, 1));
    }

    #[test]
    fn transcript_wraps_words_and_long_tokens_without_losing_text() {
        let text = "Try 高山 now and supercalifragilistic";
        let (lines, _) = wrap(text, 10, None);
        assert_eq!(lines[0], "Try 高山 ");
        assert!(lines.iter().all(|line| line.width() <= 10));
        assert_eq!(lines.concat(), text);
    }

    #[test]
    fn scroll_survives_resize_and_new_messages_restore_follow() {
        let mut t = Transcript::default();
        t.push(Tone::Answer, "head\nmiddle\ntail");
        assert_eq!(t.show(40, 2)[1].1, "tail");
        t.scroll(true, 24);
        assert_eq!(t.show(24, 2)[1].1, "head");
        t.push(Tone::Answer, "new");
        assert_eq!(t.show(24, 2)[1].1, "new");
    }

    #[test]
    fn tiny_terminals_and_long_input_keep_cursor_visible() {
        let mut t = Transcript::default();
        let mut e = Editor::default();
        for text in ["/", "🍵\n".repeat(10).as_str(), &"x".repeat(420)] {
            e.restore(text.into());
            for (w, h) in [(0, 0), (6, 2), (24, 7), (35, 8), (96, 20)] {
                let f = Frame::layout((w, h), &mut t, &e, "offline", "stats", None);
                if let Some((x, y)) = f.cursor {
                    assert!(x < w && y < h);
                }
                assert_eq!(f.rows.len(), h as usize);
            }
        }
    }
}
