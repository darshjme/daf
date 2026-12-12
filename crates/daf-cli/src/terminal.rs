//! The line interface is also the script and screen-reader interface. Full
//! screen mode only takes over a real terminal. Both use the same session.
mod editor;
mod screen;

use crate::session::Session;
use anyhow::{Result, ensure};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use editor::{Action, Editor};
use screen::{Screen, Tone, Transcript};
use std::{
    io::{self, BufRead, IsTerminal, Read, Write},
    time::{Duration, Instant},
};

const INPUT_LIMIT: usize = 16 * 1024;
const TOO_LONG: &str = "Prompt exceeds 16 KiB. Shorten it and try again.";

pub async fn run(mut session: Session, tui: bool) -> Result<()> {
    let interactive = io::stdin().is_terminal() && io::stdout().is_terminal();
    if tui && interactive && std::env::var("TERM").as_deref() != Ok("dumb") {
        fullscreen(&mut session).await
    } else {
        lines(&mut session, interactive).await
    }
}

fn exit(input: &str) -> bool {
    matches!(input.trim(), "/quit" | "/exit")
}

/// Treat all displayed text as data, including errors, pasted controls, and
/// provider output. Only the renderer can issue terminal commands.
fn clean(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .filter_map(|c| match c {
            '\r' => Some('\n'),
            '\t' => Some(' '),
            '\n' => Some(c),
            '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => None,
            c if c.is_control() => None,
            c => Some(c),
        })
        .collect()
}

async fn lines(session: &mut Session, interactive: bool) -> Result<()> {
    if interactive {
        println!(
            "DAF  ·  {}  ·  /topics to explore  ·  /help  ·  /exit",
            clean(&session.label())
        );
    }
    loop {
        if interactive {
            print!("daf › ");
            io::stdout().flush()?;
        }
        let mut line = String::new();
        if io::stdin()
            .lock()
            .take(INPUT_LIMIT as u64 + 2)
            .read_line(&mut line)?
            == 0
        {
            break;
        }
        if line.trim_end_matches(['\r', '\n']).len() > INPUT_LIMIT {
            ensure!(interactive, TOO_LONG);
            if !line.ends_with('\n') {
                io::stdin().lock().skip_until(b'\n')?;
            }
            eprintln!("{TOO_LONG}");
            continue;
        }
        if exit(&line) {
            break;
        }
        if line.trim().is_empty() {
            continue;
        }
        let result = session.submit(line.trim_end_matches(['\r', '\n'])).await;
        match result {
            Ok(answer) => writeln!(io::stdout(), "{}", clean(&answer))?,
            Err(error) if interactive => eprintln!("{}", clean(&error.to_string())),
            Err(error) => anyhow::bail!("{}", clean(&error.to_string())),
        }
    }
    Ok(())
}

// The input reader stays on one thread. Polling while a request is in flight
// leaves the provider future free to advance and never starts another request.
async fn fullscreen(session: &mut Session) -> Result<()> {
    let mut screen = Screen::enter()?;
    let mut editor = Editor::default();
    let mut transcript = Transcript::default();
    let label = clean(&session.label());
    let mut stats = clean(&session.stats());
    loop {
        screen.draw(&mut transcript, &editor, &label, &stats, None)?;
        match editor.handle(event::read()?) {
            Action::Quit => break,
            Action::Edit => {}
            Action::Scroll(direction) => transcript.scroll(direction, screen.height()),
            Action::Notice(message) => transcript.push(Tone::Warning, message),
            Action::Submit(input) => {
                if exit(&input) {
                    break;
                }
                transcript.push(Tone::Accent, &input);
                let start = Instant::now();
                let result = {
                    let mut request = std::pin::pin!(session.submit(&input));
                    'pending: loop {
                        screen.draw(
                            &mut transcript,
                            &editor,
                            &label,
                            &stats,
                            Some(start.elapsed()),
                        )?;
                        tokio::select! {
                            result = &mut request => break Some(result),
                            _ = tokio::time::sleep(Duration::from_millis(50)) => {
                                while event::poll(Duration::ZERO)? {
                                    let ev=event::read()?;
                                    if let Event::Key(key) = ev {
                                        if key.kind == KeyEventKind::Release { continue; }
                                        if key.code == KeyCode::Esc || (key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL)) {
                                            break 'pending None;
                                        }
                                        // Allow preparing the next draft. Never send it automatically.
                                        if key.code == KeyCode::Enter && key.modifiers.is_empty() {continue;}
                                    }
                                    match editor.handle(ev) {
                                        Action::Quit => return Ok(()),
                                        Action::Scroll(up) => transcript.scroll(up,screen.height()),
                                        Action::Notice(message) => transcript.push(Tone::Warning, message),
                                        _ => {}
                                    }
                                }
                            }
                        }
                    }
                };
                match result {
                    Some(Ok(reply)) => {
                        if input.split_whitespace().next() == Some("/reset") {
                            transcript = Transcript::default();
                            editor = Editor::default();
                        }
                        transcript.push(Tone::Answer, &clean(&reply));
                    }
                    Some(Err(err)) => transcript.push(Tone::Warning, &clean(&err.to_string())),
                    None => {
                        session.cancelled();
                        if editor.input.is_empty() {
                            editor.restore(input);
                        }
                        transcript.push(
                            Tone::Warning,
                            "Stopped waiting. The provider may still charge for this request.",
                        );
                    }
                }
            }
        }
        stats = clean(&session.stats());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn controls_cannot_reach_the_terminal() {
        assert_eq!(clean("\x1b[2Jx\x07\u{9b}\r\ny\u{202e}"), "[2Jx\ny");
        assert_eq!(clean("桃\t🌸\rhi"), "桃 🌸\nhi");
    }

    #[test]
    fn quit_is_a_whole_command() {
        assert!(exit(" /quit\n"));
        assert!(exit("/exit"));
        assert!(!exit("/exit later"));
    }
}
